use super::{Shadow, reload};
#[cfg(feature = "csharp")]
use crate::ir::csharp_resolution::{
    attribute_references::{AttributeReference, AttributeReferences},
    evaluated_references::{EvaluatedReferences, ReferenceOwner},
};
use crate::{
    angular_meta::rx::RequestFact,
    ir::invocation_evidence::{
        ArgumentQualifier, InvocationEvidenceView, InvocationOccurrence, SourceSpan,
        exact_positional_argument,
    },
    layers::meta::{
        canonical_endpoint::{CanonicalDeclaration, InvocationOccurrence as CanonicalInvocation},
        http::Method,
    },
    semantic_intelligence::{
        catalog::{Atom, Output, receipt::CatalogClaimReceipt},
        recognition::Evidence,
        typescript::written_string,
    },
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

#[cfg(feature = "csharp")]
#[path = "shadow_http_deployment.rs"]
mod deployment;

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Binding {
    consumer: CanonicalInvocation,
    destination: CanonicalDeclaration,
    project: PathBuf,
    service: String,
    domain_revision: u64,
}

#[cfg(feature = "csharp")]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReferenceEnrollment {
    path: PathBuf,
    sha256: [u8; 32],
    symbols: Option<PinnedSymbolLog>,
    deployment: Option<PinnedSymbolLog>,
    compiled_image: Option<PinnedSymbolLog>,
    #[serde(default)]
    build_inputs: Vec<crate::layers::meta::semantic::SemanticDependency>,
}

#[cfg(feature = "csharp")]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PinnedSymbolLog {
    path: PathBuf,
    sha256: [u8; 32],
}

#[cfg(feature = "csharp")]
pub(super) struct ReferenceEvidence {
    evaluated: EvaluatedReferences,
    symbols: Option<AttributeReferences>,
    deployment: Option<deployment::Deployment>,
    inputs: Vec<crate::layers::meta::semantic::SemanticDependency>,
    runtime_inputs: Vec<crate::layers::meta::semantic::SemanticDependency>,
}

#[cfg(feature = "csharp")]
struct CapturedReference<'a> {
    target: &'a str,
    ownership: &'a ReferenceOwner,
    attribute: &'a AttributeReference,
    action_operation: Option<(&'a str, &'a str)>,
}

#[cfg(feature = "csharp")]
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DeploymentProof {
    registration: deployment::ObservedRegistration,
    endpoint_claims: Vec<CatalogClaimReceipt>,
    authority_inputs: Vec<crate::layers::meta::semantic::SemanticDependency>,
    attribute: AttributeReference,
    reference_owner: ReferenceOwner,
    image_path: PathBuf,
}

#[cfg(feature = "csharp")]
impl DeploymentProof {
    fn reproved_by(&self, current: &Self) -> bool {
        self.registration == current.registration
            && self.authority_inputs == current.authority_inputs
            && self.attribute == current.attribute
            && self.reference_owner == current.reference_owner
            && self.image_path == current.image_path
            && !self.endpoint_claims.is_empty()
            && self.endpoint_claims.iter().all(|claim| {
                current
                    .endpoint_claims
                    .iter()
                    .any(|current| claim.reproved_by(current))
            })
    }
}

#[cfg(feature = "csharp")]
impl CapturedReference<'_> {
    fn prove(&self, package: &str, atom: &Atom) -> Evidence {
        let (identity, version) = match self.ownership {
            ReferenceOwner::Package {
                id,
                resolved_version,
            } => (id, resolved_version),
            ReferenceOwner::FrameworkPack {
                framework,
                pack_version,
                ..
            } => (framework, pack_version),
        };
        match atom {
            Atom::PackageExport if identity.eq_ignore_ascii_case(package) => Evidence::Proved,
            Atom::ExactVersion(expected) if version == expected => Evidence::Proved,
            Atom::PackageExport | Atom::ExactVersion(_) => Evidence::Disproved,
            Atom::WrittenBoolean { .. } => Evidence::Unknown,
        }
    }
}

#[cfg(feature = "csharp")]
impl ReferenceEvidence {
    fn complete_partition_witnesses<'a>(
        &'a self,
        binding: &Binding,
        project: crate::ir::csharp_resolution::evaluated_references::ProjectSources<'_>,
        verified: &mut HashMap<&'a str, Option<String>>,
        checked: &mut Option<bool>,
    ) -> Option<Vec<crate::layers::meta::semantic::SemanticDependency>> {
        use crate::layers::meta::semantic::SemanticDependency;
        if !self.inputs.iter().any(|input| {
            input.source_hash.is_some()
                && crate::dictionary::path::canonical_identity_key(&input.file_path)
                    == project.project.to_string_lossy()
        }) {
            return None;
        }
        let symbols = self.symbols.as_ref()?;
        let identity = symbols.compilation_identity()?;
        let deployment = self.deployment.as_ref()?;
        let path = self.evaluated.compilation_output()?.to_str()?;
        let hash = verified
            .entry(path)
            .or_insert_with(|| SemanticDependency::read_hash(path))
            .clone()?;
        if !deployment.complete_for_image(&binding.service, identity, &hash)
            || !self.runtime_current(verified)
            || !symbols.compilation_current(
                identity,
                project.sources,
                &self.inputs,
                verified,
                checked,
            )
        {
            return None;
        }
        Some(
            self.inputs
                .iter()
                .cloned()
                .chain(self.runtime_inputs.iter().cloned())
                .chain(symbols.compilation_dependencies())
                .chain([SemanticDependency {
                    file_path: path.to_owned(),
                    source_hash: Some(hash),
                }])
                .collect(),
        )
    }

    fn deployment_matches<'a>(
        &'a self,
        plan: &super::super::Plan<String>,
        binding: &Binding,
        fact: &crate::dotnet_meta::semantic::aspnet_http::EndpointFact<'_>,
        request: (Method, &[&str]),
        verified: &mut HashMap<&'a str, Option<String>>,
        checked: &mut Option<bool>,
    ) -> Option<DeploymentProof> {
        if fact.action != binding.destination {
            return None;
        }
        let (Some(deployment), Some(output), Some(owner)) = (
            &self.deployment,
            self.evaluated.compilation_output(),
            fact.action.source.to_str(),
        ) else {
            return None;
        };
        let mut slots = plan
            .http_endpoint_slots(fact.attribute_identity)
            .filter(|(_, _, output)| {
                *output
                    == (Output::HttpEndpoint {
                        domain_revision: binding.domain_revision,
                    })
            })
            .peekable();
        slots.peek()?;
        let project = self.evaluated.project_sources(&binding.project, owner)?;
        let bound = self.bind(owner, fact, verified)?;
        let endpoint_receipts: Vec<_> = slots
            .filter_map(|(package, slot, output)| {
                let resolved = plan
                    .resolve(package, fact.attribute_identity, slot, output, |atom| {
                        bound.prove(package, atom)
                    })
                    .ok()?;
                (plan.http_endpoint_method(&resolved.primary.claim) == Some(fact.method)).then(
                    || {
                        CatalogClaimReceipt::capture(
                            package,
                            fact.attribute_identity,
                            slot,
                            output,
                            &resolved,
                        )
                    },
                )
            })
            .collect();
        if endpoint_receipts.is_empty() {
            return None;
        }
        let (Some((operation, identity)), Some(path)) = (bound.action_operation, output.to_str())
        else {
            return None;
        };
        let symbols = self.symbols.as_ref()?;
        if !self.runtime_current(verified)
            || !symbols.compilation_current(
                identity,
                project.sources,
                &self.inputs,
                verified,
                checked,
            )
        {
            return None;
        }
        verified
            .entry(path)
            .or_insert_with(|| crate::layers::meta::semantic::SemanticDependency::read_hash(path))
            .as_deref()
            .and_then(|hash| {
                let (method, request_path) = request;
                let matched = deployment.proves_operation(
                    &binding.service,
                    operation,
                    identity,
                    hash,
                    method,
                    &fact.shape(),
                );
                let registration = matched
                    .then(|| deployment.unique_registration(operation, method, request_path))
                    .flatten();
                if matched {
                    tracing::trace!(
                        target: "clean_ctx::semantic_http",
                        service = binding.service.as_str(),
                        registration_inventory_complete = deployment.covers_registrations(),
                        registration = ?registration,
                        endpoint_receipts = ?endpoint_receipts,
                        "HTTP deployment operation evidence"
                    );
                }
                Some(DeploymentProof {
                    registration: registration?.to_observed(),
                    endpoint_claims: endpoint_receipts,
                    authority_inputs: self
                        .inputs
                        .iter()
                        .cloned()
                        .chain(self.runtime_inputs.iter().cloned())
                        .chain(symbols.compilation_dependencies())
                        .collect(),
                    attribute: bound.attribute.clone(),
                    reference_owner: bound.ownership.clone(),
                    image_path: output.into(),
                })
            })
    }

    fn bind<'a>(
        &'a self,
        owner: &str,
        fact: &crate::dotnet_meta::semantic::aspnet_http::EndpointFact<'_>,
        verified: &mut HashMap<&'a str, Option<String>>,
    ) -> Option<CapturedReference<'a>> {
        if fact.action.source.to_str() != Some(owner) {
            return None;
        }
        let native = self.symbols.as_ref()?.bind_evaluated_reference(
            &self.evaluated,
            owner,
            &fact.action.source_hash,
            fact.attribute,
            fact.attribute_identity,
            verified,
        )?;
        Some(CapturedReference {
            target: native.target_framework,
            ownership: native.reference_owner,
            attribute: native.occurrence,
            action_operation: native
                .occurrence
                .action_operation(fact.action.start, fact.action.end),
        })
    }
}

#[cfg(feature = "csharp")]
#[path = "shadow_http_enrollment.rs"]
mod enrollment;
#[cfg(feature = "csharp")]
pub(super) use enrollment::load_references;

struct AdmittedBinding {
    binding: Binding,
    revision: String,
}

#[derive(Default)]
pub(super) struct Bindings(HashMap<CanonicalInvocation, HashMap<u64, AdmittedBinding>>);

impl Bindings {
    pub(super) fn admit(
        definitions: Vec<Binding>,
        scope: &crate::workspace::scope::WorkspaceScope,
    ) -> Option<Self> {
        let allowed = |path: &Path| {
            path.is_absolute() && path.to_str().is_some_and(|path| scope.admits(path))
        };
        let mut indexed = HashMap::<_, HashMap<_, _>>::new();
        for binding in definitions {
            if binding.domain_revision == 0
                || binding.service.trim().is_empty()
                || !allowed(&binding.project)
                || !allowed(&binding.consumer.source)
                || !allowed(&binding.destination.source)
                || (!binding
                    .project
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("csproj"))
                    && !binding.destination.source.starts_with(&binding.project))
                || binding.consumer.source_hash.is_empty()
                || binding.destination.source_hash.is_empty()
                || binding.consumer.start >= binding.consumer.end
                || binding.destination.start >= binding.destination.end
            {
                return None;
            }
            let revision = crate::cache::content_hash(&serde_json::to_vec(&binding).ok()?);
            let consumer = binding.consumer.clone();
            let domain_revision = binding.domain_revision;
            if indexed
                .entry(consumer)
                .or_default()
                .insert(domain_revision, AdmittedBinding { binding, revision })
                .is_some()
            {
                return None;
            }
        }
        Some(Self(indexed))
    }

    fn get(
        &self,
        invocation: &CanonicalInvocation,
        domain_revision: u64,
    ) -> Option<&AdmittedBinding> {
        self.0.get(invocation)?.get(&domain_revision)
    }
}

#[cfg(test)]
#[path = "../../tests/semantic_intelligence/http_shadow_bindings.rs"]
mod tests;

pub(crate) struct Observer<'a> {
    shadow: Arc<Shadow>,
    invocations: HashMap<(usize, usize), Option<&'a InvocationOccurrence>>,
    source_id: &'a str,
    source_hash: &'a str,
}

#[derive(Clone, Copy)]
struct ProjectedRequest<'a> {
    method: Option<Method>,
    path: Option<(&'a str, SourceSpan)>,
    method_span: Option<SourceSpan>,
}

#[cfg(feature = "csharp")]
#[path = "shadow_http_endpoint.rs"]
mod endpoint;
#[cfg(feature = "csharp")]
pub(crate) use endpoint::observe_endpoints;

impl<'a> Observer<'a> {
    pub(crate) fn pin(owner: &Path, view: &'a InvocationEvidenceView<'_>) -> Option<Self> {
        let shadow = reader()?.pin(owner.to_str()?)?;
        Self::with_shadow(shadow, view)
    }

    fn with_shadow(shadow: Arc<Shadow>, view: &'a InvocationEvidenceView<'_>) -> Option<Self> {
        if !shadow.active.plan.has_http_slots() || !shadow.scope.admits(view.source_id()) {
            return None;
        }
        let mut invocations = HashMap::new();
        for invocation in view.occurrences() {
            let span = invocation.span();
            invocations
                .entry((span.start_byte(), span.end_byte()))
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
        self.project(fact, source, |_, _, _| {});
    }

    fn project(
        &self,
        fact: &RequestFact,
        source: &str,
        mut selected: impl FnMut(&AdmittedBinding, &CatalogClaimReceipt, ProjectedRequest<'_>),
    ) -> usize {
        if fact.invocation.source_hash != self.source_hash
            || !fact
                .invocation
                .source
                .to_str()
                .is_some_and(|owner| owner == self.source_id && self.shadow.scope.admits(owner))
        {
            return 0;
        }
        let Some(Some(invocation)) = self
            .invocations
            .get(&(fact.invocation.start, fact.invocation.end))
        else {
            return 0;
        };
        let plan = &self.shadow.active.plan;
        let dispatch = format!("{}.{}", fact.client_type.name, fact.member);
        let mut literals = HashMap::new();
        for (slot, output) in plan.http_slots("@angular/common", &dispatch) {
            let Output::HttpConsumerToEndpoint(descriptor) = output else {
                continue;
            };
            let resolved =
                match plan.resolve(
                    "@angular/common",
                    &dispatch,
                    slot,
                    output,
                    |atom| match atom {
                        Atom::PackageExport => Evidence::Proved,
                        Atom::ExactVersion(version) if version == &fact.framework_version => {
                            Evidence::Proved
                        }
                        Atom::ExactVersion(_) => Evidence::Disproved,
                        Atom::WrittenBoolean { .. } => Evidence::Unknown,
                    },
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
            let qualify = |literals: &mut HashMap<usize, Option<(String, SourceSpan)>>, index| {
                // One native positional selection and decode per demanded slot.
                literals.entry(index).or_insert_with(|| {
                    let argument =
                        exact_positional_argument(invocation.arguments(), index, |argument| {
                            argument.qualifier() == &ArgumentQualifier::Spread
                        })?;
                    Some((written_string(source, argument.span())?, argument.span()))
                });
            };
            let mut method_span = None;
            let method = recipe.project_method(|index| {
                qualify(&mut literals, index);
                let (literal, span) = literals[&index].as_ref()?;
                let method = Method::from_token(literal)?;
                method_span = Some(*span);
                Some(method)
            });
            qualify(&mut literals, recipe.path_argument);
            let path = literals[&recipe.path_argument]
                .as_ref()
                .map(|(path, span)| (path.as_str(), *span));
            let binding = self
                .shadow
                .http_bindings
                .get(&fact.invocation, descriptor.domain_revision);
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
        literals.len()
    }
}

#[cfg(feature = "csharp")]
#[path = "shadow_http_batch.rs"]
mod batch;
#[cfg(feature = "csharp")]
pub(crate) use batch::{
    DurableHttpObservation, prepare_artifact, prepare_batch, restore_project_sources,
};

#[cfg(feature = "csharp")]
pub(crate) fn capture_requested(owner: &Path) -> bool {
    tracing::enabled!(target: "clean_ctx::semantic_http", tracing::Level::TRACE)
        || owner
            .to_str()
            .is_some_and(|owner| reader().is_some_and(|reader| reader.admits(owner)))
}

pub(super) fn reader() -> Option<&'static reload::Reader> {
    static READER: OnceLock<Option<reload::Reader>> = OnceLock::new();
    READER
        .get_or_init(|| {
            let path = std::env::var_os("CLEAN_CTX_SEMANTIC_SHADOW_PROFILE")?;
            let ticket =
                std::env::var_os("CLEAN_CTX_SEMANTIC_SHADOW_RELOAD_TICKET").map(PathBuf::from);
            let result = reload::Reader::open(Path::new(&path), ticket);
            if result.is_none() {
                tracing::warn!("Semantic shadow catalog enrollment was refused");
            }
            result
        })
        .as_ref()
}
