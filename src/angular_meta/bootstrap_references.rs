//! Written bootstrap associations only; no activation or provider effectiveness.
use crate::ir::typescript_resolution::declaration_facets::{
    ExpressionFacet, ExpressionValue, InvocationFacet,
};
use crate::ir::typescript_resolution::demanded_occurrences::DemandedValue;
use crate::ir::typescript_resolution::{DeclarationId, Namespace, Resolution, TypeScriptAuthority};
use crate::layers::meta::canonical_endpoint::{CanonicalEndpoint, InvocationOccurrence};
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};

#[cfg(feature = "angular")]
#[path = "router_installation_placement.rs"]
pub(crate) mod router_placement;

pub(crate) const DEMANDED_APIS: &[(&str, &str)] = &[
    ("@angular/platform-browser", "bootstrapApplication"),
    ("@angular/core", "mergeApplicationConfig"),
    ("@angular/core", "makeEnvironmentProviders"),
    ("@angular/router", "provideRouter"),
    ("@angular/core", "ViewChild"),
    ("@angular/core", "ContentChild"),
    ("@angular/core", "ViewChildren"),
    ("@angular/core", "ContentChildren"),
    ("@angular/core", "Input"),
    ("@angular/core", "Output"),
    (
        "@angular/platform-browser-dynamic",
        "platformBrowserDynamic",
    ),
];

pub(super) fn call<'a>(
    authority: &'a TypeScriptAuthority,
    facet: &'a InvocationFacet,
) -> Option<&'a [ExpressionFacet]> {
    call_for(
        authority,
        facet,
        "@angular/platform-browser",
        "bootstrapApplication",
    )
}

fn call_for<'a>(
    authority: &'a TypeScriptAuthority,
    facet: &'a InvocationFacet,
    package: &str,
    export: &str,
) -> Option<&'a [ExpressionFacet]> {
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
    let Some(DemandedValue::Structure { kind, children }) = authority.demanded_at(
        &facet.source,
        &facet.source_hash,
        expression.start,
        expression.end,
    ) else {
        return None;
    };
    let expected: Vec<_> = std::iter::once(("callee".into(), callee.start, callee.end))
        .chain(
            args.iter()
                .enumerate()
                .map(|(i, a)| (format!("argument:{i}"), a.start, a.end)),
        )
        .collect();
    if kind != "call" || children != &expected {
        return None;
    }
    let mut previous = expression.start;
    if !expected.iter().all(|(_, start, end)| {
        let valid = previous <= *start && start < end && *end <= expression.end;
        previous = *end;
        valid
    }) {
        return None;
    }
    let span = crate::ir::invocation_evidence::SourceSpan::new(callee.start, callee.end).ok()?;
    if authority.value_reference_at(span) != Some(api)
        || authority.demanded_reference_at(
            &facet.source,
            &facet.source_hash,
            callee.start,
            callee.end,
        ) != Some(api)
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
    let ExpressionValue::Reference(Resolution::Resolved(expected)) = &argument.value else {
        return None;
    };
    let actual = authority.demanded_reference_at(
        &authority.source,
        &authority.source_hash,
        argument.start,
        argument.end,
    )?;
    let span =
        crate::ir::invocation_evidence::SourceSpan::new(argument.start, argument.end).ok()?;
    (actual == expected && authority.value_reference_at(span) == Some(actual)).then_some(actual)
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
    invocation_subject(facet, "ApplicationBootstrap", "bootstrapApplication")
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
    let args = call_for(authority, facet, "@angular/router", "provideRouter")?;
    let id = target(authority, args, 0)?;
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
                subject: invocation_subject(facet, "RouterInstallation", "provideRouter"),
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
        for (position, kind, relation) in [
            (0, "Component", SemanticRelation::DeclaresBootstrapRoot),
            (
                1,
                "ApplicationConfig",
                SemanticRelation::UsesApplicationConfig,
            ),
        ] {
            let Some(id) = target(authority, args, position) else {
                continue;
            };
            if !(if position == 0 {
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
