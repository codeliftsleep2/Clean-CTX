//! Typed route target selection using shared native occurrence and role proof.
use crate::ir::typescript_resolution::{DeclarationId, Resolution, TypeScriptAuthority, declaration_facets::ExpressionValue};
use crate::layers::meta::semantic::SemanticEdge;
use crate::semantic_intelligence::catalog::{Output, Package, Plan, RouteTargetRole};
use super::route_objects::{RouteObject, contains};
use std::{collections::BTreeMap, sync::OnceLock};

fn role_index(role: RouteTargetRole) -> usize {
    match role {
        RouteTargetRole::EagerComponent => 0,
        RouteTargetRole::LazyComponent => 1,
        RouteTargetRole::LazyChildren => 2,
    }
}

pub(super) fn package() -> Package {
    let fields = super::routing::fields::fields();
    super::route_field_profile::package(RouteTargetRole::ALL.into_iter().map(|role| {
        let field = [fields.component, fields.lazy_component, fields.lazy_children][role_index(role)];
        (role.slot(), role.slot(), Output::RouteTargetMembership(role), field)
    }))
}

pub(super) fn plan() -> &'static Plan<String> {
    static PLAN: OnceLock<Plan<String>> = OnceLock::new();
    PLAN.get_or_init(|| super::route_field_profile::compile(package()))
}

pub(super) fn embedded_field(role: RouteTargetRole) -> &'static str {
    static FIELDS: OnceLock<[&'static str; 3]> = OnceLock::new();
    FIELDS.get_or_init(|| {
        let (package, export) = super::bootstrap_references::route_type();
        RouteTargetRole::ALL.map(|role| {
            plan().written_route_field(package, export, role.slot(), Output::RouteTargetMembership(role))
                .expect("required embedded route target field")
        })
    })[role_index(role)]
}

fn target_kind(authority: &TypeScriptAuthority, id: &DeclarationId, role: RouteTargetRole) -> Option<&'static str> {
    use super::decorators::ClassKind;
    if role != RouteTargetRole::LazyChildren {
        return super::bootstrap_references::native_class(authority, id, ClassKind::Component).then_some("Component");
    }
    let module = super::bootstrap_references::native_class(authority, id, ClassKind::Module);
    let mut facets = authority.declaration_facets.iter().filter(|facet| facet.declaration == *id);
    let routes = facets.next().is_some_and(|facet| facets.next().is_none() && super::route_objects::qualified_root(authority, facet));
    match (module, routes) {
        (true, false) => Some("Module"),
        (false, true) => Some("RouteConfig"),
        _ => None,
    }
}

pub(super) fn project_selected(
    authority: &TypeScriptAuthority,
    routes: &[RouteObject<'_>],
    role: RouteTargetRole,
    plan: &Plan<String>,
) -> Vec<SemanticEdge> {
    project_targets(authority, routes, &[(role, plan)])
}

/// One route-owned projection shares compatible field and target observations
/// across applicable descriptors. The caller's role order is retained.
pub(super) fn project_targets(
    authority: &TypeScriptAuthority,
    routes: &[RouteObject<'_>],
    requested: &[(RouteTargetRole, &Plan<String>)],
) -> Vec<SemanticEdge> {
    if requested.is_empty() { return Vec::new(); }
    #[cfg(test)]
    for &(role, _) in requested {
        super::admission_work_metrics::projection(match role {
            RouteTargetRole::EagerComponent => super::admission_work_metrics::Consumer::Eager,
            RouteTargetRole::LazyComponent => super::admission_work_metrics::Consumer::Lazy,
            RouteTargetRole::LazyChildren => super::admission_work_metrics::Consumer::Children,
        });
    }
    let (package, _) = super::bootstrap_references::route_type();
    let mut recipes = BTreeMap::new();
    let mut roles = BTreeMap::new();
    let mut edges = vec![Vec::new(); requested.len()];
    for route in routes {
        let fields = recipes.entry(route.route_type).or_insert_with(|| {
            let mut applicability = crate::semantic_intelligence::typescript::package_applicability(authority, route.route_type, package);
            requested.iter().map(|(role, plan)| {
                super::route_field_profile::selected_field_with(plan, role.slot(), Output::RouteTargetMembership(*role), &mut applicability)
            }).collect::<Vec<_>>()
        });
        let alternate = crate::semantic_intelligence::typescript::select_named_fields(route.fields,
            requested.iter().zip(fields.iter()).filter_map(|((role, _), field)| (*field).filter(|field| *field != embedded_field(*role))));
        let mut arrows = BTreeMap::new();
        for ((&(role, _), field), output) in requested.iter().zip(fields.iter()).zip(&mut edges) {
            let Some(field) = *field else { continue };
            let value = if field == embedded_field(role) {
                match role {
                    RouteTargetRole::EagerComponent => route.component,
                    RouteTargetRole::LazyComponent => route.lazy_component.ok(),
                    RouteTargetRole::LazyChildren => route.lazy_children.ok(),
                }
            } else {
                alternate.get(field).and_then(|value| value.as_ref().ok()).copied()
            };
            let Some(value) = value.filter(|value| contains(route.object, value)) else { continue };
            let id = match role {
                RouteTargetRole::EagerComponent => eager_reference(authority, value),
                RouteTargetRole::LazyComponent | RouteTargetRole::LazyChildren => {
                    *arrows.entry(field).or_insert_with(|| {
                        #[cfg(test)]
                        crate::work_observations_af_perf_002::update(|counts| counts.route_target_arrow_replays += 1);
                        authority.arrow_selection_for_field((value.start, value.end), Some(field)).map(|selection| &selection.target)
                    })
                }
            };
            let Some(id) = id else { continue };
            let Some(kind) = *roles.entry((id, role == RouteTargetRole::LazyChildren)).or_insert_with(|| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|counts| counts.route_target_role_evaluations += 1);
                target_kind(authority, id, role)
            }) else { continue };
            output.push(SemanticEdge {
                subject: route.subject(authority), object: super::string_token_authority::owner(id, kind),
                relation: role.relation(), layer: "angular", call_evidence: None,
            });
        }
    }
    edges.into_iter().flatten().collect()
}

fn eager_reference<'a>(authority: &'a TypeScriptAuthority, value: &'a crate::ir::typescript_resolution::declaration_facets::ExpressionFacet) -> Option<&'a DeclarationId> {
    let ExpressionValue::Reference(Resolution::Resolved(id)) = &value.value else { return None };
    let span = crate::ir::invocation_evidence::SourceSpan::new(value.start, value.end).ok()?;
    (authority.demanded_reference_at(&authority.source, &authority.source_hash, value.start, value.end) == Some(id)
        && authority.value_reference_at(span) == Some(id)).then_some(id)
}

#[cfg(test)]
pub(crate) fn project_with_plan(authority: &TypeScriptAuthority, role: RouteTargetRole, plan: &Plan<String>) -> Vec<SemanticEdge> {
    project_selected(authority, &super::route_objects::project(authority), role, plan)
}

#[cfg(test)]
pub(crate) fn reference_package() -> Package {
    package()
}

#[cfg(test)]
pub(crate) fn project_all_with_plan(authority: &TypeScriptAuthority, plan: &Plan<String>) -> Vec<SemanticEdge> {
    project_targets(authority, &super::route_objects::project(authority), &RouteTargetRole::ALL.map(|role| (role, plan)))
}
