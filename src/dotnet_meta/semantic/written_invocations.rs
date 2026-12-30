//! Written generic invocation operands from the existing source-bound view.
use super::{EntityRef, RoleDecisions, SemanticEdge, SemanticRelation};
use crate::ir::invocation_evidence::{InvocationEvidenceView, SourceSpan, WrittenCallee};
use crate::semantic_intelligence::{catalog::{Atom, CLR_WRITTEN_AUTHORITY, CLR_WRITTEN_INVOCATION_SLOT, Origin, Output}, recognition::Evidence};

pub(crate) struct WrittenMappingOperands<'a> {
    pub(crate) owner: &'a str,
    pub(crate) invocation: SourceSpan,
    pub(crate) operands: Vec<(SemanticRelation, SourceSpan, &'a str)>,
    pub(crate) origins: &'a [&'a Origin],
    ancestry: &'a [crate::ir::csharp_resolution::CSharpResolutionEvidence],
}

impl WrittenMappingOperands<'_> {
    pub(super) fn dependencies(
        &self,
        roles: &RoleDecisions<'_>,
        evidence: &InvocationEvidenceView<'_>,
    ) -> Option<Vec<crate::layers::meta::semantic::SemanticDependency>> {
        let source = evidence.source_id();
        if roles.source_revision(source)? != evidence.source_hash() {
            return None;
        }
        roles.bind_dependencies(
            std::iter::once(source).chain(self.ancestry.iter().map(|proof| proof.file.as_str())),
        )
    }
}

/// Observe written mapping operands under an independently qualified class
/// role. The observation makes no assertion about external method binding.
pub(crate) fn visit_written_mapping_operands(
    roles: &RoleDecisions<'_>,
    evidence: &InvocationEvidenceView<'_>,
    mut visit: impl FnMut(WrittenMappingOperands<'_>),
) {
    let Some(plan) = roles.written_invocation_plan.filter(|plan| plan.has_written_generic_recipes()) else {
        return;
    };
    let mut parts = None;
    let mut recipes = std::collections::HashMap::new();
    let mut enclosing = Vec::<(crate::ir::csharp_resolution::CSharpSourceSpan, _)>::new();
    for (index, call) in evidence.occurrences().iter().enumerate() {
        let terminal = match call.callee() {
            WrittenCallee::Free { terminal } | WrittenCallee::Member { terminal, .. } => *terminal,
            WrittenCallee::Unsupported { .. } => continue,
        };
        let Ok(api) = evidence.slice(terminal) else { continue };
        let Some(arities) = recipes.entry(api).or_insert_with(|| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| counts.clr_written_invocation_dispatches += 1);
            plan.contains_slot(CLR_WRITTEN_AUTHORITY, api, CLR_WRITTEN_INVOCATION_SLOT)
                .then(std::collections::HashMap::new)
        }) else { continue };
        let occurrence = call.span();
        let arity = call.type_arguments().len();
        // Plan dispatch selects a recipe by spelling and retained arity.
        // The occurrence must still qualify before any operands are emitted.
        let selection = arities.entry(arity).or_insert_with(|| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| counts.clr_written_invocation_recognitions += 1);
            let established = plan.resolve(CLR_WRITTEN_AUTHORITY, api, CLR_WRITTEN_INVOCATION_SLOT, Output::WrittenGenericInvocation, |atom| match atom {
                Atom::WrittenInvocationIdentity => Evidence::Proved,
                Atom::WrittenGenericArity(required) if *required == arity => Evidence::Proved,
                Atom::WrittenGenericArity(_) => Evidence::Disproved,
                _ => Evidence::Unknown,
            }).ok()?;
            let (claim, origins) = established.into_parts();
            Some((plan.written_generic_recipe(claim)?, origins.collect::<Vec<_>>()))
        });
        let Some((recipe, origins)) = selection.as_ref() else { continue };
        let parts = parts.get_or_insert_with(|| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| counts.clr_written_invocation_owner_indexes += 1);
            let file = evidence.source_id();
            let mut parts: Vec<_> = roles.iter().flat_map(|role| {
                role.native.raw_parts.iter().filter(move |part| part.file == file)
                    .map(move |part| (part.span, (part, role)))
            }).collect();
            parts.sort_unstable_by_key(|(span, _)| (span.start_byte, std::cmp::Reverse(span.end_byte)));
            parts.into_iter().peekable()
        });
        enclosing.retain(|(span, _)| span.end_byte > occurrence.start_byte());
        while parts.peek().is_some_and(|(span, _)| span.start_byte <= occurrence.start_byte()) {
            if let Some((span, role)) = parts.next()
                && span.end_byte > occurrence.start_byte()
            {
                enclosing.push((span, role));
            }
        }
        let Some((span, (part, role))) = enclosing.last() else {
            continue;
        };
        if span.end_byte < occurrence.end_byte()
            || enclosing.iter().rev().nth(1).is_some_and(|(other, _)| other == span)
        {
            continue;
        }
        let member = part.non_class_members.partition_point(|member| member.end_byte <= occurrence.start_byte());
        if part.non_class_members.get(member).is_some_and(|member| member.start_byte < occurrence.end_byte()) {
            continue;
        }
        if role.base() != Some(recipe.owner) {
            continue;
        }
        let crate::ir::csharp_resolution::CSharpResolution::Resolved { evidence: ancestry, .. } =
            &role.native.ancestry
        else {
            continue;
        };
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| counts.clr_written_operand_validations += 1);
        let Some(arguments) = evidence.written_type_arguments_at(index) else { continue };
        let operands = recipe.project(&arguments);
        visit(WrittenMappingOperands { owner: &role.native.owner, invocation: occurrence, operands, origins, ancestry });
    }
}

pub(super) fn mapping_edge(
    profile: EntityRef,
    relation: SemanticRelation,
    entity: &str,
    file: &str,
) -> SemanticEdge {
    SemanticEdge {
        relation,
        subject: profile,
        object: EntityRef::new("dotnet", "Entity", entity).with_file(file.to_owned()),
        layer: "dotnet",
        call_evidence: None,
    }
}

pub(crate) fn trace_written_mapping_operands(
    roles: &RoleDecisions<'_>,
    evidence: &InvocationEvidenceView<'_>,
    ordinary: &[SemanticEdge],
) {
    if !tracing::enabled!(target: "clean_ctx::semantic_mapping", tracing::Level::TRACE) {
        return;
    }
    let mut remaining = std::collections::HashMap::new();
    let mut incompatible_ordinary = 0;
    for edge in ordinary {
        let compatible =
        matches!(edge.relation, SemanticRelation::MapsFrom | SemanticRelation::MapsTo)
            && edge.subject.domain == "dotnet"
            && edge.subject.entity_type == "MapperProfile"
            && edge.subject.file.as_deref() == Some(evidence.source_id())
            && edge.object.domain == "dotnet"
            && edge.object.entity_type == "Entity"
            && edge.object.file == edge.subject.file
            && edge.subject.canonical.is_none()
            && edge.object.canonical.is_none()
            && edge.layer == "dotnet"
            && edge.call_evidence.is_none();
        if !compatible {
            incompatible_ordinary += 1;
            continue;
        }
        *remaining.entry((edge.relation, edge.subject.name.as_str(), edge.object.name.as_str()))
            .or_insert(0usize) += 1;
    }
    let mut unmatched_written = 0;
    let mut unbound_written = 0;
    let mut dependencies = std::collections::HashMap::new();
    visit_written_mapping_operands(roles, evidence, |operands| {
        // One pinned source revision and one exact retained ancestry slice
        // determine the dependency set for every compatible mapping call.
        let ancestry = (operands.ancestry.as_ptr(), operands.ancestry.len());
        let dependencies = dependencies.entry(ancestry)
            .or_insert_with(|| operands.dependencies(roles, evidence));
        tracing::trace!(target: "clean_ctx::semantic_mapping",
            owner = operands.owner, occurrence = ?operands.invocation,
            operands = ?operands.operands, origins = ?operands.origins,
            ?dependencies,
            "Written CLR mapping operands");
        if dependencies.is_none() {
            unbound_written += 1;
            return;
        }
        for &(relation, _, value) in &operands.operands {
            match remaining.get_mut(&(relation, operands.owner, value.trim())) {
                Some(count) if *count != 0 => *count -= 1,
                _ => unmatched_written += 1,
            }
        }
    });
    let unmatched_ordinary = remaining.values().sum::<usize>() + incompatible_ordinary;
    let plan = roles.written_invocation_plan;
    tracing::trace!(target: "clean_ctx::semantic_mapping",
        source = evidence.source_id(), unmatched_written, unmatched_ordinary, unbound_written,
        plan_available = plan.is_some(),
        rules_present = plan.is_some_and(|plan| plan.has_written_generic_recipes()),
        "CLR written mapping parity totals");
}
