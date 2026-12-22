//! Written lazy selection from exact shared native route-object ownership.
use super::route_objects::contains;
use crate::ir::typescript_resolution::TypeScriptAuthority;
use crate::layers::meta::semantic::SemanticEdge;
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
    let mut roles = std::collections::BTreeMap::new();
    routes.iter()
        .filter_map(|route| {
            let value = route.lazy_component.ok()?;
            if !contains(route.object, value) {
                return None;
            }
            let selection = authority.arrow_selection_at((value.start, value.end))?;
            if !*roles.entry(&selection.target).or_insert_with(|| {
                super::bootstrap_references::native_class(
                    authority,
                    &selection.target,
                    super::decorators::ClassKind::Component,
                )
            }) {
                return None;
            }
            Some(SemanticEdge {
                subject: route.subject(authority),
                object: super::string_token_authority::owner(&selection.target, "Component"),
                relation: super::routing::fields::fields().component_relation,
                layer: "angular",
                call_evidence: None,
            })
        })
        .collect()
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
