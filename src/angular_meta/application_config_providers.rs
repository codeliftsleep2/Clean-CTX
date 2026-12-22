//! Native ApplicationConfig declaration ownership; no application selection.
use crate::ir::typescript_resolution::declaration_facets::{
    DeclarationFacet, ExpressionFacet, ExpressionValue,
};
use crate::ir::typescript_resolution::{Namespace, Resolution, TypeScriptAuthority};
use crate::layers::meta::semantic::SemanticEdge;

/// Native root nomination only. Fields and terminal membership are still replayed
/// by project/admission; no written type name or import text grants authority.
#[cfg(feature = "angular")]
pub(crate) fn has_owner(authority: &TypeScriptAuthority) -> bool {
    authority
        .declaration_facets
        .iter()
        .any(|facet| source_object(authority, facet))
}

pub(crate) fn project(authority: &TypeScriptAuthority) -> Vec<SemanticEdge> {
    #[cfg(test)]
    super::delegated_work_metrics::construction(1);
    registration_roots(authority)
        .into_iter()
        .flat_map(|(id, provider)| {
            super::provider_imported::project_entries(
                authority,
                id,
                super::string_token_authority::owner(id, "ApplicationConfig"),
                provider,
                false,
                super::provider_position::Position::Ordinary.relation(),
                true,
            )
        })
        .collect()
}

pub(super) fn registration_roots(
    authority: &TypeScriptAuthority,
) -> Vec<(
    &crate::ir::typescript_resolution::DeclarationId,
    &ExpressionFacet,
)> {
    let mut roots = Vec::new();
    for facet in &authority.declaration_facets {
        if !source_object(authority, facet) {
            continue;
        }
        // A competing same-source binding cannot be resolved by display name.
        let mut bindings = authority
            .references
            .iter()
            .filter(|(name, ns, _)| name == &facet.declaration.name && *ns == Namespace::Value);
        let Some((_, _, Resolution::Resolved(id))) = bindings.next() else {
            continue;
        };
        if bindings.next().is_some() || id != &facet.declaration {
            continue;
        }
        let Some(object) = &facet.initializer else {
            continue;
        };
        let Some(provider) = provider_field(object) else {
            continue;
        };
        roots.push((&facet.declaration, provider));
    }
    roots
}

pub(super) fn provider_field(object: &ExpressionFacet) -> Option<&ExpressionFacet> {
    let ExpressionValue::Object(fields) = &object.value else {
        return None;
    };
    let name = super::bootstrap_references::application_operands().providers_field;
    let ([provider], opaque_field) =
        crate::semantic_intelligence::typescript::select_fields(fields, [name]);
    if opaque_field {
        return None;
    }
    let provider = provider.ok()?;
    super::route_objects::contains(object, provider).then_some(provider)
}

fn source_object(authority: &TypeScriptAuthority, facet: &DeclarationFacet) -> bool {
    let id = &facet.declaration;
    let operands = super::bootstrap_references::application_operands();
    id.source == authority.source
        && id.source_hash == authority.source_hash
        && authority.declarations.contains(id)
        && (super::typed_provider_root::admits(
            authority,
            facet,
            operands.config_package,
            operands.config_type,
        ) || super::typed_provider_root::admits_satisfies(
            authority,
            facet,
            operands.config_package,
            operands.config_type,
        ))
        && facet
            .initializer
            .as_ref()
            .is_some_and(|value| matches!(value.value, ExpressionValue::Object(_)))
}

pub(super) fn qualified_object(authority: &TypeScriptAuthority, facet: &DeclarationFacet) -> bool {
    let operands = super::bootstrap_references::application_operands();
    facet
        .initializer
        .as_ref()
        .is_some_and(|value| matches!(value.value, ExpressionValue::Object(_)))
        && (super::typed_provider_root::admits_qualified(
            authority,
            facet,
            operands.config_package,
            operands.config_type,
        ) || super::typed_provider_root::admits_satisfies(
            authority,
            facet,
            operands.config_package,
            operands.config_type,
        ))
}

#[cfg(test)]
#[cfg(feature = "angular")]
pub(crate) fn admits(authority: &TypeScriptAuthority, edge: &SemanticEdge) -> bool {
    let key = crate::layers::meta::semantic::exact_edge_key;
    project(authority).iter().any(|expected| key(expected) == key(edge))
}
