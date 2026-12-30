//! Exact native Routes-object provider membership through shared ownership.
use crate::ir::typescript_resolution::{DeclarationId, TypeScriptAuthority, declaration_facets::ExpressionFacet};
use crate::layers::meta::semantic::EntityRef;
use crate::layers::meta::semantic::SemanticEdge;
use crate::semantic_intelligence::catalog::{Output, Package, Plan, ROUTE_PROVIDER_SLOT};
use std::{collections::BTreeMap, sync::OnceLock};

type RegistrationRoot<'native, 'plan> = (EntityRef, &'native DeclarationId, &'native ExpressionFacet, &'plan str);

fn package() -> Package {
    super::route_field_profile::package([("route-provider-field", ROUTE_PROVIDER_SLOT,
        Output::RouteProviderMembership, super::routing::fields::fields().providers)])
}

pub(super) fn plan() -> &'static Plan<String> {
    static PLAN: OnceLock<Plan<String>> = OnceLock::new();
    PLAN.get_or_init(|| super::route_field_profile::compile(package()))
}

pub(super) fn embedded_field() -> &'static str {
    static FIELD: OnceLock<&'static str> = OnceLock::new();
    FIELD.get_or_init(|| {
        let (package, export) = super::bootstrap_references::route_type();
        plan().written_route_field(package, export, ROUTE_PROVIDER_SLOT, Output::RouteProviderMembership)
            .expect("required embedded route provider field")
    })
}

#[cfg(test)]
pub(crate) fn project(authority: &TypeScriptAuthority) -> Vec<SemanticEdge> {
    project_selected(authority, &super::route_objects::project(authority))
}

#[cfg(test)]
fn project_selected(
    authority: &TypeScriptAuthority,
    routes: &[super::route_objects::RouteObject<'_>],
) -> Vec<SemanticEdge> {
    project_selected_with_plan(authority, routes, plan())
}

pub(super) fn project_selected_with_plan(
    authority: &TypeScriptAuthority,
    routes: &[super::route_objects::RouteObject<'_>],
    plan: &Plan<String>,
) -> Vec<SemanticEdge> {
    #[cfg(all(test, feature = "angular"))]
    super::admission_work_metrics::projection(super::admission_work_metrics::Consumer::Providers);
    selected_registration_roots(authority, routes, plan)
        .into_iter()
        .flat_map(|(subject, id, providers, _)| {
            super::provider_imported::project_entries(
                authority,
                id,
                subject,
                providers,
                false,
                super::provider_position::Position::Ordinary.relation(),
                true,
            )
        })
        .collect()
}

#[cfg(feature = "angular")]
pub(super) fn registration_roots<'a>(
    authority: &'a TypeScriptAuthority,
    installed: Option<&'a super::class_role_authority::InstalledRouteProjection>,
) -> Vec<RegistrationRoot<'a, 'a>> {
    let plan = match installed.filter(|routes| routes.providers_enrolled) {
        Some(routes) => routes.current_for(authority),
        None => Some(plan()),
    };
    plan.map_or_else(Vec::new, |plan| selected_registration_roots(authority, &super::route_objects::project(authority), plan))
}

fn selected_registration_roots<'a, 'plan>(
    authority: &TypeScriptAuthority,
    routes: &[super::route_objects::RouteObject<'a>],
    plan: &'plan Plan<String>,
) -> Vec<RegistrationRoot<'a, 'plan>> {
    let mut fields = BTreeMap::new();
    routes.iter()
        .filter_map(|route| {
            let field = (*fields.entry(route.route_type).or_insert_with(|| {
                super::route_field_profile::selected_field(authority, route.route_type, plan, ROUTE_PROVIDER_SLOT, Output::RouteProviderMembership)
            }))?;
            let providers = if field == embedded_field() { route.providers } else {
                crate::semantic_intelligence::typescript::select_fields(route.fields, [field]).0[0].ok()
                    .filter(|providers| super::route_objects::contains(route.object, providers))
            }?;
            Some((route.subject(authority), &route.root.declaration, providers, field))
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn reference_package() -> Package { package() }

#[cfg(test)]
pub(crate) fn project_with_plan(authority: &TypeScriptAuthority, plan: &Plan<String>) -> Vec<SemanticEdge> {
    project_selected_with_plan(authority, &super::route_objects::project(authority), plan)
}
