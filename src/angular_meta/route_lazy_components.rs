//! Written lazy selection from exact shared native route-object ownership.
use super::route_objects::contains;
use crate::ir::typescript_resolution::TypeScriptAuthority;
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};
#[cfg(test)]
pub(crate) fn project(authority: &TypeScriptAuthority) -> Vec<SemanticEdge> {
    project_selected(authority, &super::route_objects::project(authority))
}

pub(super) fn project_selected(
    authority: &TypeScriptAuthority,
    routes: &[super::route_objects::RouteObject<'_>],
) -> Vec<SemanticEdge> {
    #[cfg(test)]
    super::admission_work_metrics::projection(super::admission_work_metrics::Consumer::Lazy);
    routes.iter()
        .filter_map(|route| {
            let value = route.lazy_component.ok()?;
            if !contains(route.object, value) {
                return None;
            }
            let selection = authority.arrow_selection_at((value.start, value.end))?;
            if !super::bootstrap_references::native_class(
                authority,
                &selection.target,
                super::decorators::ClassKind::Component,
            ) {
                return None;
            }
            Some(SemanticEdge {
                subject: route.subject(authority),
                object: super::string_token_authority::owner(&selection.target, "Component"),
                relation: SemanticRelation::RouteMapsTo,
                layer: "angular",
                call_evidence: None,
            })
        })
        .collect()
}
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
            && edge.call_evidence.is_none()
    })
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
