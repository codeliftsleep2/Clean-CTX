//! Written lazy selection from exact shared native route-object ownership.
use super::route_objects::contains;
use crate::ir::typescript_resolution::TypeScriptAuthority;
use crate::layers::meta::semantic::SemanticEdge;
/// Framework roles remain distinct even though neutral selection is shared.
#[cfg(feature = "angular")]
fn target_role(
    authority: &TypeScriptAuthority,
    target: &crate::ir::typescript_resolution::DeclarationId,
) -> Option<&'static str> {
    let module = super::bootstrap_references::native_class(
        authority,
        target,
        super::decorators::ClassKind::Module,
    );
    let mut facets = authority
        .declaration_facets
        .iter()
        .filter(|facet| facet.declaration == *target);
    let routes = facets.next().is_some_and(|facet| {
        facets.next().is_none() && super::route_objects::qualified_root(authority, facet)
    });
    match (module, routes) {
        (true, false) => Some("Module"),
        (false, true) => Some("RouteConfig"),
        _ => None,
    }
}
#[cfg(test)]
pub(crate) fn project(authority: &TypeScriptAuthority) -> Vec<SemanticEdge> {
    project_selected(authority, &super::route_objects::project(authority))
}

pub(super) fn project_selected(
    authority: &TypeScriptAuthority,
    routes: &[super::route_objects::RouteObject<'_>],
) -> Vec<SemanticEdge> {
    #[cfg(test)]
    super::admission_work_metrics::projection(super::admission_work_metrics::Consumer::Children);
    let mut roles = std::collections::BTreeMap::new();
    routes.iter()
        .filter_map(|route| {
            let value = route.lazy_children.ok()?;
            if !contains(route.object, value) {
                return None;
            }
            let selection = authority.arrow_selection_at((value.start, value.end))?;
            let role = (*roles.entry(&selection.target).or_insert_with(|| {
                target_role(authority, &selection.target)
            }))?;
            Some(SemanticEdge {
                subject: route.subject(authority),
                object: super::string_token_authority::owner(&selection.target, role),
                relation: super::routing::fields::fields().children_relation,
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
            !matches!(route.lazy_children, Err(crate::semantic_intelligence::Refusal::MissingProof))
        })
        .map(|route| (route.object.start, route.object.end))
        .collect()
}
