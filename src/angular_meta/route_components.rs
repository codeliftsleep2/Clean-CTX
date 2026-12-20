//! Exact written eager membership; shared route ownership, no activation meaning.
use crate::ir::typescript_resolution::declaration_facets::ExpressionValue;
use crate::ir::typescript_resolution::{Resolution, TypeScriptAuthority};
use crate::layers::meta::semantic::{SemanticEdge, SemanticRelation};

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
                || !super::bootstrap_references::native_class(
                    authority,
                    id,
                    super::decorators::ClassKind::Component,
                )
            {
                return None;
            }
            Some(SemanticEdge {
                subject: route.subject(authority),
                object: super::string_token_authority::owner(id, "Component"),
                relation: SemanticRelation::RouteMapsTo,
                layer: "angular",
                call_evidence: None,
            })
        })
        .collect()
}

#[cfg(feature = "angular")]
pub(crate) fn admits_projected(projected: &[SemanticEdge], edge: &SemanticEdge) -> bool {
    let same = |a: &crate::layers::meta::semantic::EntityRef,
                b: &crate::layers::meta::semantic::EntityRef| {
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

/// Ownership, independent of target eligibility, prevents weak fallback on refusal.
#[cfg(feature = "angular")]
pub(super) fn owned_objects(routes: &[super::route_objects::RouteObject<'_>]) -> Vec<(usize, usize)> {
    routes.iter()
        .map(|route| (route.object.start, route.object.end))
        .collect()
}
