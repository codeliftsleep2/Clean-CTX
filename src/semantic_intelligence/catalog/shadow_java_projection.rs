use super::{AnnotationObservation, AnnotationOwner, Member, MemberValue};
use super::routes::{explicit_member_count, select_written_route_with_count};
use crate::semantic_intelligence::catalog::Atom;
use crate::layers::meta::http::EndpointRecipeTarget;
use crate::semantic_intelligence::catalog::receipt::CatalogClaimReceipt;
use std::collections::HashMap;

type EndpointProjection<'a> = Result<
    (crate::layers::meta::http::Method, Option<&'a [String]>),
    crate::semantic_intelligence::Refusal,
>;

use crate::semantic_intelligence::recognition::Evidence;

fn annotation_applicability<'a>(
    observation: AnnotationObservation<'a>,
    atom: &Atom,
    mut read: impl FnMut(&str) -> Option<&'a Member>,
) -> Evidence {
    let mut observed_value = |member: &str, allow_default| {
        read(member)?.eligible_value(allow_default)
    };
    let comparison = match atom {
        Atom::JvmAnnotationBoolean { member, value, allow_default } => {
            match observed_value(member, *allow_default) {
                Some(MemberValue::Boolean(actual)) => actual == value,
                _ => return Evidence::Unknown,
            }
        }
        Atom::JvmAnnotationString { member, value, allow_default } => {
            match observed_value(member, *allow_default) {
                Some(MemberValue::String(actual)) => actual == value,
                _ => return Evidence::Unknown,
            }
        }
        _ => return atom.reference_applicability(Evidence::Proved, &observation.dependency.version),
    };
    if comparison {
        Evidence::Proved
    } else {
        Evidence::Disproved
    }
}

pub(super) fn project_endpoint<'a>(
    plan: &'a super::super::super::Plan<String>,
    observation: AnnotationObservation<'a>,
    domain: Option<u64>,
    retain_claim: bool,
    mut selected: impl FnMut(
        EndpointProjection<'a>,
        &[&'a super::super::super::Origin],
        Option<CatalogClaimReceipt>,
    ),
) {
    use crate::layers::meta::http::RouteShape;
    let AnnotationObservation {
        occurrence,
        dependency,
    } = observation;
    let target = match occurrence.owner.as_ref() {
        Some(AnnotationOwner::Method(_)) => EndpointRecipeTarget::Method,
        Some(AnnotationOwner::Type(_)) => EndpointRecipeTarget::TypePrefix,
        Some(AnnotationOwner::Field(_)) | None => return,
    };
    let mut routes = HashMap::new();
    let mut explicit_count = None;
    let mut annotation_members = HashMap::new();
    let mut read_member = |member: &str| {
        if let Some(value) = annotation_members.get(member) {
            return *value;
        }
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|work| work.jvm_annotation_member_reads += 1);
        let value = occurrence.members.get(member);
        annotation_members.insert(member.to_owned(), value);
        value
    };
    let package = dependency.artifact.as_str();
    let scoped = domain.into_iter().flat_map(|domain| {
        plan.http_endpoint_slots_in_domain(domain, package, &occurrence.name, target)
    });
    let diagnostic = domain
        .is_none()
        .then(|| plan.http_endpoint_slots_for_target(&occurrence.name, target, Some(package)))
        .into_iter()
        .flatten()
        .map(|(_, slot, output)| (slot, output));
    for (slot, output) in scoped.chain(diagnostic) {
        let result = plan.resolve(package, &occurrence.name, slot, output, |atom| {
            annotation_applicability(observation, atom, &mut read_member)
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
                        .or_insert_with(|| {
                            #[cfg(test)]
                            crate::work_observations_af_perf_002::update(|work| {
                                work.jvm_route_recipe_selections += 1;
                            });
                            let count = *explicit_count
                                .get_or_insert_with(|| explicit_member_count(occurrence));
                            select_written_route_with_count(recipe, count, &mut read_member)
                        }),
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
