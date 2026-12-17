use super::{Occurrence, ResolvedDependency, select_written_route};
use crate::semantic_intelligence::catalog::receipt::CatalogClaimReceipt;
use std::collections::HashMap;

type EndpointProjection<'a> = Result<
    (crate::layers::meta::http::Method, Option<&'a [String]>),
    crate::semantic_intelligence::Refusal,
>;

pub(super) fn annotation_applicability(
    atom: &super::super::super::Atom,
    version: &str,
) -> crate::semantic_intelligence::recognition::Evidence {
    use super::super::super::Atom;
    use crate::semantic_intelligence::recognition::Evidence;
    match atom {
        Atom::PackageExport => Evidence::Proved,
        Atom::ExactVersion(required) if required == version => Evidence::Proved,
        Atom::ExactVersion(_) => Evidence::Disproved,
        Atom::WrittenBoolean { .. } => Evidence::Unknown,
    }
}

pub(super) fn project_endpoint<'a>(
    plan: &'a super::super::super::Plan<String>,
    occurrence: &'a Occurrence,
    dependency: &ResolvedDependency,
    domain: Option<u64>,
    retain_claim: bool,
    mut selected: impl FnMut(
        EndpointProjection<'a>,
        &[&'a super::super::super::Origin],
        Option<CatalogClaimReceipt>,
    ),
) {
    use crate::layers::meta::http::{EndpointRecipeTarget, RouteShape};
    let target = if occurrence.type_owner.is_some() {
        EndpointRecipeTarget::TypePrefix
    } else {
        EndpointRecipeTarget::Method
    };
    let mut routes = HashMap::new();
    let package = dependency.artifact.as_str();
    let scoped = domain.into_iter().flat_map(|domain| {
        plan.http_endpoint_slots_in_domain(domain, package, &occurrence.name, target)
    });
    let diagnostic = domain
        .is_none()
        .then(|| plan.http_endpoint_slots_for_target(&occurrence.name, target))
        .into_iter()
        .flatten()
        .filter_map(|(owner, slot, output)| (owner == package).then_some((slot, output)));
    for (slot, output) in scoped.chain(diagnostic) {
        let result = plan.resolve(package, &occurrence.name, slot, output, |atom| {
            annotation_applicability(atom, &dependency.version)
        });
        let projection = result
            .as_ref()
            .map_err(|reason| *reason)
            .and_then(|resolved| {
                let recipe = plan
                    .http_endpoint_recipe(&resolved.primary.claim)
                    .ok_or(crate::semantic_intelligence::Refusal::MissingProof)?;
                Ok((
                    recipe.method,
                    *routes
                        .entry((
                            recipe.path_members.as_slice(),
                            recipe.empty_default_path,
                            recipe.allow_equal_path_aliases,
                        ))
                        .or_insert_with(|| select_written_route(occurrence, recipe)),
                ))
            });
        let (method, route) = projection
            .as_ref()
            .map_or((None, None), |(method, route)| (Some(*method), *route));
        let claim = if retain_claim {
            result.as_ref().ok().map(|resolved| {
                CatalogClaimReceipt::capture(package, &occurrence.name, slot, output, resolved)
            })
        } else {
            None
        };
        let origins = result
            .ok()
            .map(|resolved| resolved.into_parts().1.collect::<Vec<_>>());
        selected(projection, origins.as_deref().unwrap_or_default(), claim);
        tracing::trace!(target: "clean_ctx::semantic_java", descriptor = slot,
            annotation_start = occurrence.span.0, ?method,
            profile_origins = ?origins,
            route_qualified = route.is_some_and(|routes| routes.iter().all(|route| RouteShape::from_written(route).arity().is_some())),
            "Java HTTP method catalog comparison");
    }
    if !routes.is_empty() {
        tracing::trace!(
            target: "clean_ctx::semantic_java",
            annotation_start = occurrence.span.0,
            route_selections = routes.len(),
            "Java HTTP endpoint projection work"
        );
    }
}
