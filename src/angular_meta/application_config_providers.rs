//! Native ApplicationConfig declaration ownership; no application selection.
use crate::ir::typescript_resolution::declaration_facets::{
    DeclarationFacet, ExpressionFacet, ExpressionValue,
};
use crate::ir::typescript_resolution::{Namespace, Resolution, TypeScriptAuthority};
#[cfg(feature = "angular")]
use crate::layers::meta::semantic::EntityRef;
use crate::layers::meta::semantic::{SemanticEdge, SemanticRelation};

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
                SemanticRelation::RegistersProvider,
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
        let ExpressionValue::Object(fields) = &object.value else {
            continue;
        };
        if fields.iter().any(|(key, _)| key.is_empty()) {
            continue;
        }
        let mut providers = fields.iter().filter(|(key, _)| key == "providers");
        let Some((_, provider)) = providers.next() else {
            continue;
        };
        if providers.next().is_some()
            || provider.start < object.start
            || provider.start >= provider.end
            || provider.end > object.end
        {
            continue;
        }
        roots.push((&facet.declaration, provider));
    }
    roots
}

fn source_object(authority: &TypeScriptAuthority, facet: &DeclarationFacet) -> bool {
    let id = &facet.declaration;
    id.source == authority.source
        && id.source_hash == authority.source_hash
        && authority.declarations.contains(id)
        && (super::typed_provider_root::admits(
            authority,
            facet,
            "@angular/core",
            "ApplicationConfig",
        ) || super::typed_provider_root::admits_satisfies(
            authority,
            facet,
            "@angular/core",
            "ApplicationConfig",
        ))
        && facet
            .initializer
            .as_ref()
            .is_some_and(|value| matches!(value.value, ExpressionValue::Object(_)))
}

pub(super) fn qualified_object(authority: &TypeScriptAuthority, facet: &DeclarationFacet) -> bool {
    facet
        .initializer
        .as_ref()
        .is_some_and(|value| matches!(value.value, ExpressionValue::Object(_)))
        && (super::typed_provider_root::admits_qualified(
            authority,
            facet,
            "@angular/core",
            "ApplicationConfig",
        ) || super::typed_provider_root::admits_satisfies(
            authority,
            facet,
            "@angular/core",
            "ApplicationConfig",
        ))
}

#[cfg(test)]
#[cfg(feature = "angular")]
pub(crate) fn admits(authority: &TypeScriptAuthority, edge: &SemanticEdge) -> bool {
    admits_projected(&project(authority), edge)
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
            && same(&expected.subject, &edge.subject)
            && same(&expected.object, &edge.object)
    })
}
