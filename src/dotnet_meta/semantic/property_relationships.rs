//! Projection of governed native property operands through the existing graph vocabulary.
use super::{BaseRole, EntityRef, SemanticEdge, SemanticRelation, role_decisions::ClassRoleDecision};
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
        resolutions.into_iter().filter_map(|resolution| match resolution {
            CSharpResolution::Resolved { evidence, .. } => Some(evidence.as_slice()),
            _ => None,
        }).chain(std::iter::once(self.argument_evidence)).flatten().map(|proof| proof.file.as_str())
    }
}

pub(super) fn project<'a>(
    class: &ClassRoleDecision<'a>,
    property: &'a ResolvedProperty,
    file: &str,
    plan: &'a Plan<String>,
) -> Option<PropertyProjection<'a>> {
    let (recipe, established) = csharp::native_property_recipe(plan, &property.type_resolution, CLR_ENTITY_PROPERTY_SLOT)?;
    if class.base()? != recipe.owner {
        return None;
    }
    if (recipe.owner, recipe.relation) != (BaseRole::DbContext, SemanticRelation::HasEntity) {
        return None;
    }
    let operand = csharp::property_generic_argument(property, recipe.argument)?;
    let dbcontext = EntityRef::new("dotnet", "DbContext", &class.native.owner)
        .with_file(file.to_owned());
    let mut edge = crate::dotnet_meta::efcore::entity_edge(dbcontext, operand.written.trim());
    edge.object.file = Some(file.to_owned());
    let (_, origins) = established.into_parts();
    Some(PropertyProjection { edge, property, entity: operand.identity, origins: origins.collect(), argument_evidence: operand.evidence, ancestry: &class.native.ancestry })
}

pub(super) fn trace_parity(
    classes: &super::RoleDecisions<'_>,
    class: &ClassRoleDecision<'_>,
    file: &str,
    ordinary: &[SemanticEdge],
) {
    // Per source and class, duplicate properties may contribute the same
    // public entity edge. Compare edge identities and trace each proof separately.
    let mut remaining: std::collections::HashSet<_> =
        ordinary.iter().map(|edge| edge.object.name.as_str()).collect();
    let mut unmatched_native = 0;
    let mut seen = std::collections::HashSet::new();
    for projection in class.property_relationships(file) {
        let written = projection.edge.object.name.as_str();
        if seen.insert(written) && !remaining.remove(written) {
            unmatched_native += 1;
        }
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
            dependencies = ?classes.property_dependencies(projection),
            "Qualified native EF entity property"
        );
    }
    tracing::trace!(target: "clean_ctx::semantic_ef", file, owner = %class.native.owner,
        unmatched_ordinary = remaining.len(), unmatched_native,
        "CLR entity property parity totals");
}
