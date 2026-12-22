//! Exact field-specific guard written use, not callable or active applicability.
use super::route_objects::contains;
use crate::layers::meta::semantic::exact_edge_key;
use crate::ir::typescript_resolution::declaration_facets::ExpressionValue;
use crate::ir::typescript_resolution::{DeclarationId, Resolution, TypeScriptAuthority, Witness};
use crate::layers::meta::semantic::{SemanticEdge, SemanticRelation};
use crate::semantic_intelligence::{catalog::{Atom, Output, Plan, RouteGuardRole}, recognition::Evidence};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
pub(crate) fn kind_relation(index: usize) -> SemanticRelation {
    RouteGuardRole::ALL[index + 1].relation()
}

#[cfg(all(test, feature = "angular"))]
pub(crate) fn project(authority: &TypeScriptAuthority) -> Vec<SemanticEdge> {
    memberships(
        authority,
        &super::route_objects::project(authority),
        super::route_objects::guard_profile::plan(),
        &[RouteGuardRole::Activate],
    )
}
#[cfg(all(test, feature = "angular"))]
pub(crate) fn project_kinds(authority: &TypeScriptAuthority) -> Vec<SemanticEdge> {
    memberships(
        authority,
        &super::route_objects::project(authority),
        super::route_objects::guard_profile::plan(),
        &RouteGuardRole::ALL[1..],
    )
}

#[cfg(test)]
pub(crate) fn project_with_plan(authority: &TypeScriptAuthority, plan: &Plan<String>) -> Vec<SemanticEdge> {
    memberships(authority, &super::route_objects::project(authority), plan, &RouteGuardRole::ALL)
}

pub(super) fn project_selected(
    authority: &TypeScriptAuthority,
    routes: &[super::route_objects::RouteObject<'_>],
    plan: &Plan<String>,
) -> Vec<SemanticEdge> {
    memberships(authority, routes, plan, &RouteGuardRole::ALL)
}
#[cfg(feature = "angular")]
fn memberships(
    authority: &TypeScriptAuthority,
    routes: &[super::route_objects::RouteObject<'_>],
    plan: &Plan<String>,
    kinds: &[RouteGuardRole],
) -> Vec<SemanticEdge> {
    #[cfg(test)]
    for &role in kinds {
        use super::admission_work_metrics::{Consumer, projection};
        projection(match role {
            RouteGuardRole::Activate => Consumer::Activate,
            RouteGuardRole::Match => Consumer::Match,
            RouteGuardRole::Deactivate => Consumer::Deactivate,
            RouteGuardRole::Load => Consumer::Load,
            RouteGuardRole::ActivateChild => Consumer::ActivateChild,
        });
    }
    let mut activate_edges = Vec::new();
    let mut edges = Vec::new();
    let mut recipes = BTreeMap::new();
    for route in routes {
        let selected = recipes.entry(route.route_type).or_insert_with(|| {
            resolve_recipes(authority, route.route_type, plan, kinds)
        });
        if selected.is_empty() {
            continue;
        }
        let fields = crate::semantic_intelligence::typescript::select_named_fields(
            route.fields,
            selected.iter().map(|(field, _)| *field),
        );
        let mut qualified = BTreeMap::new();
        for &(field, role) in selected.iter() {
            let targets = qualified.entry(field).or_insert_with(|| {
                fields.get(field).and_then(|selection| selection.as_ref().ok())
                    .map_or_else(Vec::new, |array| guard_targets(authority, route, array))
            });
            for &id in targets.iter() {
                let edge = SemanticEdge {
                    subject: route.subject(authority),
                    object: super::string_token_authority::owner(id, "Guard"),
                    relation: role.relation(),
                    layer: "angular",
                    call_evidence: None,
                };
                if role == RouteGuardRole::Activate {
                    activate_edges.push(edge);
                } else {
                    edges.push(edge);
                }
            }
        }
    }
    activate_edges.extend(edges);
    activate_edges
}

fn guard_targets<'a>(
    authority: &TypeScriptAuthority,
    route: &super::route_objects::RouteObject<'a>,
    array: &'a crate::ir::typescript_resolution::declaration_facets::ExpressionFacet,
) -> Vec<&'a DeclarationId> {
    if !contains(route.object, array)
        || !authority.admits_demanded_structure(&authority.source, &authority.source_hash, array)
    {
        return Vec::new();
    }
    let ExpressionValue::Array(slots) = &array.value else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    slots.iter().filter_map(|slot| {
        if !contains(array, slot) {
            return None;
        }
        let ExpressionValue::Reference(Resolution::Resolved(id)) = &slot.value else {
            return None;
        };
        let span = crate::ir::invocation_evidence::SourceSpan::new(slot.start, slot.end).ok()?;
        (authority.demanded_reference_at(&authority.source, &authority.source_hash, slot.start, slot.end) == Some(id)
            && authority.value_reference_at(span) == Some(id)
            && id.start < id.end
            && !id.source_hash.is_empty()
            && ((id.source == authority.source && id.source_hash == authority.source_hash)
                || authority.witnesses.iter().any(|w| matches!(w, Witness::Content { path, hash } if path == &id.source && hash == &id.source_hash)))
            && seen.insert(id))
            .then_some(id)
    }).collect()
}

pub(super) fn resolve_recipes<'a>(
    authority: &TypeScriptAuthority,
    route_type: &crate::ir::typescript_resolution::DeclarationId,
    plan: &'a Plan<String>,
    kinds: &[RouteGuardRole],
) -> Vec<(&'a str, RouteGuardRole)> {
    let (package, export) = super::bootstrap_references::route_type();
    let mut applicability = crate::semantic_intelligence::typescript::package_applicability(
        authority, route_type, package,
    );
    kinds.iter().filter_map(|&role| {
        let claim = plan.resolve(
            package, export, role.slot(), Output::RouteGuardMembership(role),
            |atom| match atom {
                // The caller has already qualified this exact public type entry.
                Atom::PackageExport => Evidence::Proved,
                Atom::ExactVersion(version) => applicability(Some(version)),
                _ => Evidence::Unknown,
            },
        ).ok()?;
        Some((claim.primary.claim.as_str(), role))
    }).collect()
}

/// Complete installed guard projection is checked by exact source-owned
/// endpoint identities, independently of unrelated semantic relationships.
pub(crate) fn admits_complete(projected: &[SemanticEdge], edges: &[SemanticEdge]) -> bool {
    let mut actual = std::collections::HashSet::new();
    for edge in edges.iter().filter(|edge| RouteGuardRole::contains_relation(edge.relation)) {
        if edge.call_evidence.is_some() {
            return false;
        }
        actual.insert(exact_edge_key(edge));
    }
    let expected: std::collections::HashSet<_> = projected.iter().map(exact_edge_key).collect();
    actual == expected
}

/// Written ownership suppresses fallback even for duplicate or refused operands.
#[cfg(feature = "angular")]
pub(super) fn record_ownership(
    routes: &[super::route_objects::RouteObject<'_>],
    result: &mut super::route_objects::CompilationRoutes,
) {
    let fields = RouteGuardRole::ALL.map(super::route_objects::guard_profile::embedded_field);
    for route in routes {
        let mut present = [false; RouteGuardRole::ALL.len()];
        for (name, _) in route.fields {
            for (field, owned) in fields.iter().zip(&mut present) {
                *owned |= name.as_str() == *field;
            }
        }
        let span = (route.object.start, route.object.end);
        if present[0] {
            result.guard_owned.push(span);
        }
        for (field, owned) in fields.into_iter().zip(present).skip(1) {
            if owned {
                result.kinds_owned.push((span, field));
            }
        }
    }
}

/// Complete membership for exactly the requested explicit guard relation.
#[cfg(feature = "angular")]
pub(super) fn project_relation(
    authority: &TypeScriptAuthority,
    routes: &[super::route_objects::RouteObject<'_>],
    relation: SemanticRelation,
    plan: &Plan<String>,
) -> Vec<SemanticEdge> {
    let Some(role) = RouteGuardRole::ALL.into_iter().find(|role| role.relation() == relation) else {
        return Vec::new();
    };
    memberships(authority, routes, plan, &[role])
}
