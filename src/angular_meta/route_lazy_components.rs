//! Written lazy selection from exact shared native route-object ownership.
#[cfg(test)]
use crate::ir::typescript_resolution::TypeScriptAuthority;
#[cfg(test)]
use crate::layers::meta::semantic::SemanticEdge;
#[cfg(test)]
use crate::semantic_intelligence::catalog::RouteTargetRole;

#[cfg(test)]
pub(crate) fn project(authority: &TypeScriptAuthority) -> Vec<SemanticEdge> {
    project_selected(authority, &super::route_objects::project(authority))
}

#[cfg(test)]
pub(super) fn project_selected(
    authority: &TypeScriptAuthority,
    routes: &[super::route_objects::RouteObject<'_>],
) -> Vec<SemanticEdge> {
    super::route_targets::project_selected(authority, routes, RouteTargetRole::LazyComponent, super::route_targets::plan())
}
/// Ownership precedes proof. Refused/duplicate/unsupported owned fields never
/// fall back to the legacy spelling/file producer.
#[cfg(feature = "angular")]
pub(super) fn owned_objects(routes: &[super::route_objects::RouteObject<'_>]) -> Vec<(usize, usize)> {
    routes.iter()
        .filter(|route| {
            !matches!(route.lazy_component, Err(crate::semantic_intelligence::Refusal::MissingProof))
        })
        .map(|route| (route.object.start, route.object.end))
        .collect()
}
