//! Projection of governed native property operands through the existing graph vocabulary.
use super::{EntityRef, SemanticEdge, role_decisions::ClassRoleDecision};
use crate::ir::csharp_resolution::{CSharpResolution, CSharpResolutionEvidence, CSharpTypeIdentity, ResolvedProperty};
use crate::semantic_intelligence::{catalog::{CLR_ENTITY_PROPERTY_SLOT, Origin, Plan}, csharp};

pub(super) struct PropertyProjection<'a> {
    pub(super) edge: SemanticEdge,
    pub(super) property: &'a ResolvedProperty,
    pub(super) entity: &'a CSharpTypeIdentity,
    pub(super) origins: Vec<&'a Origin>,
    argument_evidence: &'a [CSharpResolutionEvidence],
    ancestry: &'a CSharpResolution<CSharpTypeIdentity>,
}

impl PropertyProjection<'_> {
    pub(super) fn dependency_sources(&self) -> impl Iterator<Item = &str> {
        let resolutions = [
            self.ancestry,
            &self.property.type_resolution,
        ];
        let evidence = resolutions
            .into_iter()
            .filter_map(|resolution| match resolution {
                CSharpResolution::Resolved { evidence, .. } => Some(evidence.as_slice()),
                _ => None,
            })
            .chain(std::iter::once(self.argument_evidence));
        std::iter::once(self.property.file.as_str())
            .chain(evidence.flatten().map(|proof| proof.file.as_str()))
    }
}

pub(super) fn project<'a>(
    class: &ClassRoleDecision<'a>,
    property: &'a ResolvedProperty,
    plan: &'a Plan<String>,
) -> Option<PropertyProjection<'a>> {
    let (operand, established) =
        csharp::select_native_property_argument(plan, property, CLR_ENTITY_PROPERTY_SLOT)?;
    let dbcontext = EntityRef::new("dotnet", "DbContext", &class.native.owner)
        .with_file(property.file.clone());
    let edge = crate::dotnet_meta::efcore::entity_edge(dbcontext, operand.written.trim());
    let (_, origins) = established.into_parts();
    Some(PropertyProjection { edge, property, entity: operand.identity, origins: origins.collect(), argument_evidence: operand.evidence, ancestry: &class.native.ancestry })
}

#[cfg(feature = "dotnet")]
pub(in crate::dotnet_meta) fn trace_compilation(
    classes: &super::RoleDecisions<'_>,
    file: &str,
    ordinary: &[SemanticEdge],
) {
    if !tracing::enabled!(target: "clean_ctx::semantic_ef", tracing::Level::TRACE) {
        return;
    }
    let mut by_owner = std::collections::HashMap::<_, Vec<_>>::new();
    for edge in ordinary.iter().filter(|edge| edge.relation == super::SemanticRelation::HasEntity) {
        by_owner.entry(edge.subject.name.as_str()).or_default().push(edge);
    }
    let mut decisions = std::collections::BTreeMap::new();
    for class in classes.iter().filter(|class| {
        class.native.files.iter().any(|owner| owner == file)
            && class.base() == Some(super::BaseRole::DbContext)
    }) {
        decisions.entry(class.native.owner.as_str())
            .and_modify(|entry| *entry = None)
            .or_insert(Some(class));
    }
    for (owner, class) in decisions {
        let Some(class) = class else {
            tracing::trace!(target: "clean_ctx::semantic_ef", file, owner,
                "Ambiguous written owner in CLR entity property parity");
            continue;
        };
        let ordinary = by_owner.remove(owner).into_iter().flatten();
        trace_parity(classes, class, file, ordinary);
    }
}

pub(super) fn trace_parity<'ordinary>(
    classes: &super::RoleDecisions<'_>,
    class: &ClassRoleDecision<'_>,
    file: &str,
    ordinary: impl IntoIterator<Item = &'ordinary SemanticEdge>,
) {
    let mut unbound_native = 0;
    let projected = class.property_relationships(file).filter_map(|projection| {
        let dependencies = classes.property_dependencies(projection);
        tracing::trace!(
            target: "clean_ctx::semantic_ef",
            owner = %class.native.owner,
            property = %projection.property.name,
            start = projection.property.span.start_byte,
            end = projection.property.span.end_byte,
            entity = %projection.entity.qualified_name,
            relation = ?projection.edge.relation,
            written_attribute_count = projection.property.written_attributes().count(),
            origins = ?projection.origins,
            dependencies = ?dependencies,
            "Observed native EF entity property"
        );
        if dependencies.is_none() {
            unbound_native += 1;
            return None;
        }
        Some(&projection.edge)
    });
    let (unmatched_ordinary, unmatched_native) =
        compare_entity_edges(ordinary.into_iter(), projected);
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| {
        counts.csharp_property_parity_unbound += unbound_native;
    });
    tracing::trace!(target: "clean_ctx::semantic_ef", file, owner = %class.native.owner,
        unmatched_ordinary, unmatched_native, unbound_native,
        "CLR entity property parity totals");
}

/// Compare public edge identity while allowing several property proofs for an edge.
pub(super) fn compare_entity_edges<'a>(
    ordinary: impl Iterator<Item = &'a SemanticEdge>,
    native: impl Iterator<Item = &'a SemanticEdge>,
) -> (usize, usize) {
    use crate::layers::meta::semantic::exact_edge_key;
    use std::collections::HashSet;
    let mut remaining = HashSet::new();
    let mut incompatible = 0;
    for edge in ordinary {
        if edge.call_evidence.is_some() {
            incompatible += 1;
        } else {
            remaining.insert(exact_edge_key(edge));
        }
    }
    let mut seen = HashSet::new();
    let unmatched_native = native.map(exact_edge_key)
        .filter(|key| seen.insert(*key) && !remaining.remove(key))
        .count();
    (remaining.len() + incompatible, unmatched_native)
}
