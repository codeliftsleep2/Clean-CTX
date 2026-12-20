//! Written bootstrap associations only; no activation or provider effectiveness.
use crate::ir::typescript_resolution::declaration_facets::{
    ExpressionFacet, ExpressionValue, InvocationFacet,
};
use crate::ir::typescript_resolution::{DeclarationId, Namespace, Resolution, TypeScriptAuthority};
use crate::layers::meta::canonical_endpoint::{CanonicalEndpoint, InvocationOccurrence};
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};
use super::detect::member_decorator_reference::definitions as member_decorators;

#[cfg(feature = "angular")]
#[path = "router_installation_placement.rs"]
pub(crate) mod router_placement;

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum BootstrapApi {
    Application,
    MergeConfig,
    EnvironmentProviders,
    Router,
    DynamicPlatform,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ApiDefinition {
    role: BootstrapApi,
    package: &'static str,
    name: &'static str,
    returned_member: Option<ReturnedMember>,
    application_operands: Option<ApplicationOperands>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ApplicationOperands {
    root: usize,
    pub(super) config: usize,
    pub(super) config_package: &'static str,
    pub(super) config_type: &'static str,
    pub(super) providers_field: &'static str,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReturnedMember {
    pub(super) package: &'static str,
    pub(super) receiver: &'static str,
    pub(super) method: &'static str,
    pub(super) argument: usize,
}

fn bootstrap_apis() -> &'static [ApiDefinition; BootstrapApi::COUNT] {
    static APIS: std::sync::OnceLock<[ApiDefinition; BootstrapApi::COUNT]> =
        std::sync::OnceLock::new();
    APIS.get_or_init(|| {
        let rows = crate::semantic_intelligence::compile_reference(
            include_str!("bootstrap-api-reference.json"),
            |row: ApiDefinition| {
                (!row.package.is_empty()
                    && (row.role == BootstrapApi::DynamicPlatform)
                        == row.returned_member.is_some()
                    && (row.role == BootstrapApi::Application)
                        == row.application_operands.is_some()
                    && row.application_operands.as_ref().is_none_or(|operands| {
                        operands.root != operands.config
                            && !operands.config_package.is_empty()
                            && !operands.config_type.is_empty()
                            && !operands.providers_field.is_empty()
                    })
                    && row.returned_member.as_ref().is_none_or(|member| {
                        !member.package.is_empty()
                            && !member.receiver.is_empty()
                            && !member.method.is_empty()
                    }))
                .then_some((row.name, row))
            },
        )
        .expect("valid embedded Angular bootstrap API identities");
        let mut definitions = [const { None }; BootstrapApi::COUNT];
        for (_, row) in rows {
            let index = row.role as usize;
            assert!(
                definitions[index].replace(row).is_none(),
                "unique bootstrap API role"
            );
        }
        let router = super::routing::fields::fields();
        let index = BootstrapApi::Router as usize;
        assert!(definitions[index].is_none(), "router identity is owned by routing");
        definitions[index] = Some(ApiDefinition {
            role: BootstrapApi::Router,
            package: router.router_package,
            name: router.provide_router,
            returned_member: None,
            application_operands: None,
        });
        definitions.map(|definition| definition.expect("required bootstrap API identity"))
    })
}

impl BootstrapApi {
    const COUNT: usize = Self::DynamicPlatform as usize + 1;

    fn definition(self) -> &'static ApiDefinition {
        &bootstrap_apis()[self as usize]
    }

    pub(super) fn identity(self) -> (&'static str, &'static str) {
        let row = self.definition();
        (row.package, row.name)
    }
}

pub(super) fn dynamic_platform_member() -> &'static ReturnedMember {
    BootstrapApi::DynamicPlatform
        .definition()
        .returned_member
        .as_ref()
        .expect("required Angular platform member")
}

pub(super) fn application_operands() -> &'static ApplicationOperands {
    BootstrapApi::Application
        .definition()
        .application_operands
        .as_ref()
        .expect("required Angular application operands")
}

pub(super) fn route_type() -> (&'static str, &'static str) {
    let router = super::routing::fields::fields();
    (router.router_package, router.routes_type)
}

/// Capture nomination by native type spelling and initializer shape.
/// Projection independently verifies the exact public package identity.
pub(crate) fn nominates_satisfies_root(shape: &str, type_name: &str) -> bool {
    match shape {
        "object" => type_name == application_operands().config_type,
        "array" => type_name == route_type().1,
        _ => false,
    }
}

pub(crate) fn member_decorator(package: &str, export: &str) -> Option<bool> {
    if package != super::class_role_reference::CORE {
        return None;
    }
    member_decorators()
        .iter()
        .find_map(|(name, query)| (*name == export).then_some(*query))
}

pub(crate) fn demanded_apis() -> &'static [(&'static str, &'static str)] {
    static APIS: std::sync::OnceLock<Vec<(&'static str, &'static str)>> =
        std::sync::OnceLock::new();
    APIS.get_or_init(|| {
        bootstrap_apis()
            .iter()
            .map(|row| (row.package, row.name))
            .chain(member_decorators().iter().map(|(name, _)| {
                (super::class_role_reference::CORE, *name)
            }))
            .collect()
    })
}

pub(super) fn call<'a>(
    authority: &'a TypeScriptAuthority,
    facet: &'a InvocationFacet,
) -> Option<&'a [ExpressionFacet]> {
    call_for(authority, facet, BootstrapApi::Application)
}

fn call_for<'a>(
    authority: &'a TypeScriptAuthority,
    facet: &'a InvocationFacet,
    api: BootstrapApi,
) -> Option<&'a [ExpressionFacet]> {
    let (package, export) = api.identity();
    let expression = &facet.expression;
    let ExpressionValue::Call(callee, args) = &expression.value else {
        return None;
    };
    let ExpressionValue::Reference(Resolution::Resolved(api)) = &callee.value else {
        return None;
    };
    if api.name != export {
        return None;
    }
    if facet.source != authority.source
        || facet.source_hash != authority.source_hash
        || authority
            .invocation_facets
            .iter()
            .filter(|other| {
                other.source == facet.source
                    && other.expression.start == expression.start
                    && other.expression.end == expression.end
            })
            .count()
            != 1
    {
        return None;
    }
    if !authority.admits_demanded_structure(&facet.source, &facet.source_hash, expression) {
        return None;
    }
    if crate::semantic_intelligence::select_exact(
        crate::semantic_intelligence::typescript::demanded_value_reference(authority, callee),
        api,
    )
    .is_err()
        || !super::class_role_authority::public_entry_api(
            authority,
            api,
            package,
            package,
            export,
            Namespace::Value,
        )
    {
        return None;
    }
    Some(args)
}
pub(super) fn target<'a>(
    authority: &'a TypeScriptAuthority,
    args: &[ExpressionFacet],
    position: usize,
) -> Option<&'a DeclarationId> {
    let argument =
        crate::ir::invocation_evidence::exact_positional_argument(args, position, |arg| {
            matches!(arg.value, ExpressionValue::Spread(_))
        })?;
    crate::semantic_intelligence::established(
        crate::semantic_intelligence::typescript::demanded_value_reference(authority, argument),
    )
    .ok()
}
pub(super) fn native_class(
    authority: &TypeScriptAuthority,
    id: &DeclarationId,
    expected: super::decorators::ClassKind,
) -> bool {
    let mut facets = authority
        .declaration_facets
        .iter()
        .filter(|facet| facet.declaration == *id);
    let Some(facet) = facets.next() else {
        return false;
    };
    if facets.next().is_some() {
        return false;
    }
    let Some(DemandedValue::Declaration {
        id: actual,
        decorators,
        ..
    }) = authority.demanded_at(&id.source, &id.source_hash, id.start, id.end)
    else {
        return false;
    };
    if actual != id
        || *decorators
            != facet
                .decorators
                .iter()
                .map(|d| (d.start, d.end))
                .collect::<Vec<_>>()
    {
        return false;
    }
    let role = super::class_role_authority::declaration_role(authority, id);
    if role != Some(expected) {
        return false;
    }
    facet.decorators.iter().all(|decorator| {
        let expected:Vec<_>=std::iter::once(("callee".into(),decorator.callee.start,decorator.callee.end))
            .chain(decorator.arguments.iter().enumerate().map(|(i,a)|(format!("argument:{i}"),a.start,a.end))).collect();
        matches!(authority.demanded_at(&id.source,&id.source_hash,decorator.start,decorator.end),
            Some(DemandedValue::Structure {kind,children}) if kind=="decorator" && children==&expected)
        && matches!(&decorator.callee.value,ExpressionValue::Reference(Resolution::Resolved(api))
            if authority.demanded_reference_at(&id.source,&id.source_hash,decorator.callee.start,decorator.callee.end)==Some(api))
    })
}
fn config(authority: &TypeScriptAuthority, id: &DeclarationId) -> bool {
    let Some(facet) = authority
        .declaration_facets
        .iter()
        .find(|facet| facet.declaration == *id)
    else {
        return false;
    };
    super::config_composition::result_args(authority, facet).is_some()
        || super::application_config_providers::qualified_object(authority, facet)
}
/// Applicability shares the exact retained callee/call path with projection.
#[cfg(feature = "angular")]
pub(crate) fn has_call(authority: &TypeScriptAuthority) -> bool {
    !super::legacy_bootstrap::project(authority).is_empty()
        || authority.invocation_facets.iter().any(|facet| {
            call(authority, facet).is_some() || router_config(authority, facet).is_some()
        })
}
pub(super) fn subject(facet: &InvocationFacet) -> EntityRef {
    invocation_subject(facet, "ApplicationBootstrap", BootstrapApi::Application.identity().1)
}

fn invocation_subject(
    facet: &InvocationFacet,
    kind: &'static str,
    name: &'static str,
) -> EntityRef {
    let mut subject = EntityRef::new("angular", kind, name)
        .with_file(facet.source.to_string_lossy().into_owned());
    subject.canonical = Some(CanonicalEndpoint::InvocationOccurrence {
        invocation_occurrence: InvocationOccurrence {
            source: facet.source.clone(),
            source_hash: facet.source_hash.clone(),
            start: facet.expression.start,
            end: facet.expression.end,
        },
    });
    subject
}

fn router_config<'a>(
    authority: &'a TypeScriptAuthority,
    facet: &'a InvocationFacet,
) -> Option<&'a DeclarationId> {
    let args = call_for(authority, facet, BootstrapApi::Router)?;
    let position = super::routing::fields::fields().route_argument;
    let id = target(authority, args, position)?;
    let mut candidates = authority
        .declaration_facets
        .iter()
        .filter(|facet| facet.declaration == *id);
    let facet = candidates.next()?;
    (candidates.next().is_none() && super::route_objects::qualified_root(authority, facet))
        .then_some(id)
}

pub(crate) fn project(authority: &TypeScriptAuthority) -> Vec<SemanticEdge> {
    #[cfg(test)]
    super::delegated_work_metrics::construction(0);
    let mut edges = super::legacy_bootstrap::project(authority);
    for facet in &authority.invocation_facets {
        if let Some(id) = router_config(authority, facet) {
            edges.push(SemanticEdge {
                subject: invocation_subject(facet, "RouterInstallation", BootstrapApi::Router.identity().1),
                object: super::string_token_authority::owner(id, "RouteConfig"),
                relation: SemanticRelation::ProvidesRouteConfig,
                layer: "angular",
                call_evidence: None,
            });
            continue;
        }
        let Some(args) = call(authority, facet) else {
            continue;
        };
        let subject = subject(facet);
        edges.extend(super::bootstrap_inline_providers::project_call(
            authority,
            facet,
            args,
            subject.clone(),
        ));
        let operands = application_operands();
        for (position, kind, relation) in [
            (operands.root, "Component", SemanticRelation::DeclaresBootstrapRoot),
            (
                operands.config,
                "ApplicationConfig",
                SemanticRelation::UsesApplicationConfig,
            ),
        ] {
            let Some(id) = target(authority, args, position) else {
                continue;
            };
            if !(if position == operands.root {
                native_class(authority, id, super::decorators::ClassKind::Component)
            } else {
                config(authority, id)
            }) {
                continue;
            }
            edges.push(SemanticEdge {
                subject: subject.clone(),
                object: super::string_token_authority::owner(id, kind),
                relation,
                layer: "angular",
                call_evidence: None,
            });
        }
    }
    edges
}
#[cfg(feature = "angular")]
pub(crate) fn admits_projected(projected: &[SemanticEdge], edge: &SemanticEdge) -> bool {
    let same = |a: &EntityRef, b: &EntityRef| {
        a.domain == b.domain
            && a.entity_type == b.entity_type
            && a.name == b.name
            && a.file == b.file
            && a.canonical == b.canonical
    };
    projected.iter().any(|expected| {
        expected.relation == edge.relation
            && expected.layer == edge.layer
            && edge.call_evidence.is_none()
            && same(&expected.subject, &edge.subject)
            && same(&expected.object, &edge.object)
    })
}
