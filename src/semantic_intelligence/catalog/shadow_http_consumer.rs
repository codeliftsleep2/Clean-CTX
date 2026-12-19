use super::{
    AdmittedBinding, CatalogClaimReceipt, Evidence, Method, Output, Shadow, SourceSpan,
    reader,
};
use crate::{
    angular_meta::rx::RequestFact,
    ir::invocation_evidence::{
        ArgumentQualifier, InvocationEvidenceView, InvocationOccurrence, PositionalArguments,
    },
    semantic_intelligence::typescript::written_string,
};
use std::{borrow::Cow, collections::HashMap, path::Path, sync::Arc};

pub(crate) struct Observer<'a> {
    shadow: Arc<Shadow>,
    pub(super) invocations: HashMap<(usize, usize), Option<&'a InvocationOccurrence>>,
    source_id: &'a str,
    source_hash: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct ProjectedRequest<'a> {
    pub(super) method: Option<Method>,
    pub(super) path: Option<(&'a str, SourceSpan)>,
    pub(super) method_span: Option<SourceSpan>,
}

#[derive(Default)]
pub(super) struct ProjectionWork {
    pub(super) selections: usize,
    pub(super) decodes: usize,
}

fn dispatch_key(fact: &RequestFact) -> String {
    format!("{}.{}", fact.client_type.name, fact.member)
}

#[cfg(feature = "csharp")]
pub(super) fn find_bound_dispatch<'a, T>(
    shadow: &'a Shadow,
    fact: &RequestFact,
    select: impl FnMut(&'a AdmittedBinding) -> Option<T>,
) -> Option<T> {
    let bindings = shadow.http_bindings.0.get(&fact.invocation)?;
    let dispatch = dispatch_key(fact);
    shadow
        .active
        .plan
        .http_slots("@angular/common", &dispatch)
        .filter_map(|(_, output)| {
            let Output::HttpConsumerToEndpoint(descriptor) = output else {
                return None;
            };
            bindings.get(&descriptor.domain_revision)
        })
        .find_map(select)
}

impl<'a> Observer<'a> {
    pub(crate) fn pin(owner: &Path, view: &'a InvocationEvidenceView<'_>) -> Option<Self> {
        let shadow = reader()?.pin(owner.to_str()?)?;
        Self::with_shadow(shadow, view, |_| true)
    }

    pub(super) fn with_shadow(
        shadow: Arc<Shadow>,
        view: &'a InvocationEvidenceView<'_>,
        demanded: impl Fn((usize, usize)) -> bool,
    ) -> Option<Self> {
        if !shadow.active.plan.has_http_slots() || !shadow.scope.admits(view.source_id()) {
            return None;
        }
        let mut invocations = HashMap::new();
        for invocation in view.occurrences() {
            let span = (invocation.span().start_byte(), invocation.span().end_byte());
            if !demanded(span) {
                continue;
            }
            invocations
                .entry(span)
                .and_modify(|slot| *slot = None)
                .or_insert(Some(invocation));
        }
        Some(Self {
            shadow,
            invocations,
            source_id: view.source_id(),
            source_hash: view.source_hash(),
        })
    }

    pub(crate) fn observe(&self, fact: &RequestFact, source: &str) {
        #[cfg(feature = "csharp")]
        if self.shadow.http_bindings.0.contains_key(&fact.invocation) {
            // The artifact composition boundary projects these demands once.
            return;
        }
        let work = self.project(fact, source, false, || true, |_, _, _| {});
        tracing::trace!(
            target: "clean_ctx::semantic_http",
            invocation_start = fact.invocation.start,
            literal_selections = work.selections,
            literal_decodes = work.decodes,
            "HTTP consumer preview work"
        );
    }

    pub(super) fn project(
        &self,
        fact: &RequestFact,
        source: &str,
        require_binding: bool,
        current: impl FnOnce() -> bool,
        mut selected: impl FnMut(&AdmittedBinding, &CatalogClaimReceipt, ProjectedRequest<'_>),
    ) -> ProjectionWork {
        if fact.invocation.source_hash != self.source_hash
            || !fact
                .invocation
                .source
                .to_str()
                .is_some_and(|owner| owner == self.source_id && self.shadow.scope.admits(owner))
        {
            return ProjectionWork::default();
        }
        let Some(Some(invocation)) = self
            .invocations
            .get(&(fact.invocation.start, fact.invocation.end))
        else {
            return ProjectionWork::default();
        };
        let plan = &self.shadow.active.plan;
        let dispatch = dispatch_key(fact);
        let mut literals = HashMap::<usize, Option<SelectedLiteral<'_>>>::new();
        let mut positions = PositionalArguments::new(invocation.arguments(), |argument| {
            argument.qualifier() == &ArgumentQualifier::Spread
        });
        let mut current = Some(current);
        let mut decodes = 0;
        for (slot, output) in plan.http_slots("@angular/common", &dispatch) {
            let Output::HttpConsumerToEndpoint(descriptor) = output else {
                continue;
            };
            let binding = self
                .shadow
                .http_bindings
                .get(&fact.invocation, descriptor.domain_revision);
            if require_binding && binding.is_none() {
                continue;
            }
            let resolved =
                match plan.resolve(
                    "@angular/common",
                    &dispatch,
                    slot,
                    output,
                    |atom| atom.reference_applicability(Evidence::Proved, &fact.framework_version),
                ) {
                    Ok(resolved) => resolved,
                    Err(reason) => {
                        tracing::trace!(
                            target: "clean_ctx::semantic_http",
                            catalog_epoch = self.shadow.active.epoch,
                            domain_revision = descriptor.domain_revision,
                            descriptor = slot,
                            invocation_start = fact.invocation.start,
                            ?reason,
                            "HTTP consumer recipe shadow refused"
                        );
                        continue;
                    }
                };
            let resolved_revision = resolved.primary.origin.descriptor_revision;
            let profile_revision = resolved.primary.origin.revision;
            let Some(recipe) = plan.http_recipe(&resolved.primary.claim) else {
                continue;
            };
            if let Some(check) = current.take()
                && !check()
            {
                return ProjectionWork::default();
            }
            let mut qualify = |literals: &mut HashMap<usize, _>, index| {
                // One native positional selection and decode per demanded slot.
                literals.entry(index).or_insert_with(|| {
                    let argument = positions.get(index)?;
                    let span = argument.span();
                    // The retained native path can supply the same decoded
                    // literal only after the new recipe proves this exact slot.
                    let literal = if let Some(path) = &fact.path
                        && fact.path_span == Some(span)
                    {
                        Cow::Borrowed(path.as_str())
                    } else {
                        decodes += 1;
                        Cow::Owned(written_string(source, span)?)
                    };
                    Some(SelectedLiteral {
                        literal,
                        span,
                        method: None,
                    })
                });
            };
            let mut method_span = None;
            let method = recipe.project_method(|index| {
                qualify(&mut literals, index);
                let selection = literals.get_mut(&index)?.as_mut()?;
                let method = (*selection.method.get_or_insert_with(|| {
                    Method::from_token(selection.literal.as_ref())
                }))?;
                method_span = Some(selection.span);
                Some(method)
            });
            qualify(&mut literals, recipe.path_argument);
            let path = literals[&recipe.path_argument]
                .as_ref()
                .map(|selection| (selection.literal.as_ref(), selection.span));
            let projected = ProjectedRequest {
                method,
                path,
                method_span,
            };
            if let Some(binding) = binding {
                let receipt = CatalogClaimReceipt::capture(
                    "@angular/common",
                    &dispatch,
                    slot,
                    output,
                    &resolved,
                );
                selected(binding, &receipt, projected);
            }
            tracing::trace!(
                target: "clean_ctx::semantic_http",
                catalog_epoch = self.shadow.active.epoch,
                domain_revision = descriptor.domain_revision,
                descriptor = slot,
                invocation_start = fact.invocation.start,
                package_revision = %fact.package_manifest_hash,
                descriptor_revision = resolved_revision,
                profile_revision,
                configured_destination = binding.is_some(),
                configured_action = ?binding.map(|admitted| admitted.binding.destination.start),
                binding_revision = ?binding.map(|admitted| admitted.revision.as_str()),
                origins = resolved.equivalent_origins.len() + 1,
                method_agreed = projected.method == fact.method,
                method_argument = ?projected.method_span,
                path_agreed = projected.path.map(|(literal, _)| literal) == fact.path.as_ref().map(|path| path.as_str()),
                "HTTP consumer recipe shadow comparison"
            );
        }
        ProjectionWork {
            selections: literals.len(),
            decodes,
        }
    }
}

struct SelectedLiteral<'a> {
    literal: Cow<'a, str>,
    span: SourceSpan,
    method: Option<Option<Method>>,
}
