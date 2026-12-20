//! Exact native Routes-object provider membership through shared ownership.
use crate::ir::typescript_resolution::TypeScriptAuthority;
use crate::layers::meta::semantic::EntityRef;
use crate::layers::meta::semantic::{SemanticEdge, SemanticRelation};

#[cfg(test)]
pub(crate) fn project(authority: &TypeScriptAuthority) -> Vec<SemanticEdge> {
    project_selected(authority, &super::route_objects::project(authority))
}

pub(super) fn project_selected(
    authority: &TypeScriptAuthority,
    routes: &[super::route_objects::RouteObject<'_>],
) -> Vec<SemanticEdge> {
    #[cfg(all(test, feature = "angular"))]
    super::admission_work_metrics::projection(super::admission_work_metrics::Consumer::Providers);
    selected_registration_roots(authority, routes)
        .into_iter()
        .flat_map(|(subject, id, providers)| {
            super::provider_imported::project_entries(
                authority,
                id,
                subject,
                providers,
                false,
                SemanticRelation::RegistersProvider,
                true,
            )
        })
        .collect()
}

#[cfg(feature = "angular")]
pub(super) fn registration_roots(
    authority: &TypeScriptAuthority,
) -> Vec<(
    EntityRef,
    &crate::ir::typescript_resolution::DeclarationId,
    &crate::ir::typescript_resolution::declaration_facets::ExpressionFacet,
)> {
    selected_registration_roots(authority, &super::route_objects::project(authority))
}

fn selected_registration_roots<'a>(
    authority: &TypeScriptAuthority,
    routes: &[super::route_objects::RouteObject<'a>],
) -> Vec<(
    EntityRef,
    &'a crate::ir::typescript_resolution::DeclarationId,
    &'a crate::ir::typescript_resolution::declaration_facets::ExpressionFacet,
)> {
    routes.iter()
        .filter_map(|route| {
            let providers = route.providers?;
            Some((route.subject(authority), &route.root.declaration, providers))
        })
        .collect()
}

/// Reproduce the exact root/object/field/entry join, including subject identity.
#[cfg(feature = "angular")]
pub(crate) fn admits_projected(projected: &[SemanticEdge], edge: &SemanticEdge) -> bool {
    let same = |a: &EntityRef, b: &EntityRef| {
        a.domain == b.domain
            && a.entity_type == b.entity_type
            && a.name == b.name
            && a.file == b.file
            && a.canonical == b.canonical
    };
    projected.iter().any(|expected| {
        expected.relation == edge.relation
            && expected.layer == edge.layer
            && same(&expected.subject, &edge.subject)
            && same(&expected.object, &edge.object)
    })
}
