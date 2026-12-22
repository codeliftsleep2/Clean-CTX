//! Existing route-to-resolver relationship and its governed field selection.
use crate::semantic_intelligence::catalog::{Output, Package, Plan, ROUTE_RESOLVER_SLOT};
use crate::ir::typescript_resolution::{DeclarationId, TypeScriptAuthority};
use std::sync::OnceLock;

pub(super) fn package() -> Package {
    super::super::route_field_profile::package([("route-resolver-field", ROUTE_RESOLVER_SLOT,
        Output::RouteResolverMembership, super::super::routing::fields::fields().resolve)])
}

pub(super) fn plan() -> &'static Plan<String> {
    static PLAN: OnceLock<Plan<String>> = OnceLock::new();
    PLAN.get_or_init(|| {
        super::super::route_field_profile::compile(package())
    })
}

pub(in crate::angular_meta) fn embedded_field() -> &'static str {
    static FIELD: OnceLock<&'static str> = OnceLock::new();
    FIELD.get_or_init(|| {
        let (package, export) = super::super::bootstrap_references::route_type();
        plan().written_route_field(package, export, ROUTE_RESOLVER_SLOT, Output::RouteResolverMembership).expect("required embedded route resolver field")
    })
}

pub(super) fn selected_field<'a>(
    authority: &TypeScriptAuthority,
    route_type: &DeclarationId,
    plan: &'a Plan<String>,
) -> Option<&'a str> {
    super::super::route_field_profile::selected_field(authority, route_type, plan, ROUTE_RESOLVER_SLOT, Output::RouteResolverMembership)
}
