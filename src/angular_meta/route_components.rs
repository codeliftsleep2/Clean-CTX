//! Exact written eager membership; shared route ownership, no activation meaning.
use crate::ir::typescript_resolution::declaration_facets::ExpressionValue;
use crate::ir::typescript_resolution::{Resolution, TypeScriptAuthority};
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
    super::admission_work_metrics::projection(super::admission_work_metrics::Consumer::Eager);
    let mut roles = std::collections::BTreeMap::new();
    routes.iter()
        .filter_map(|route| {
            let value = route.component?;
            let ExpressionValue::Reference(Resolution::Resolved(id)) = &value.value else {
                return None;
            };
            let span =
                crate::ir::invocation_evidence::SourceSpan::new(value.start, value.end).ok()?;
            if authority.demanded_reference_at(
                &authority.source,
                &authority.source_hash,
                value.start,
                value.end,
            ) != Some(id)
                || authority.value_reference_at(span) != Some(id)
                || !*roles.entry(id).or_insert_with(|| {
                    super::bootstrap_references::native_class(
                        authority,
                        id,
                        super::decorators::ClassKind::Component,
                    )
                })
            {
                return None;
            }
            Some(SemanticEdge {
                subject: route.subject(authority),
                object: super::string_token_authority::owner(id, "Component"),
                relation: super::routing::fields::fields().component_relation,
                layer: "angular",
                call_evidence: None,
            })
        })
        .collect()
}

/// Ownership, independent of target eligibility, prevents weak fallback on refusal.
#[cfg(feature = "angular")]
pub(super) fn owned_objects(routes: &[super::route_objects::RouteObject<'_>]) -> Vec<(usize, usize)> {
    routes.iter()
        .map(|route| (route.object.start, route.object.end))
        .collect()
}
