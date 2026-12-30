//! Written native merge inputs; no provider flattening, merge order or runtime values.
use crate::ir::typescript_resolution::declaration_facets::{
    DeclarationFacet, ExpressionFacet, ExpressionValue,
};
use crate::ir::typescript_resolution::{DeclarationId, Namespace, Resolution, TypeScriptAuthority};
use crate::layers::meta::semantic::{SemanticEdge, SemanticRelation};
use crate::semantic_intelligence::typescript::{
    proves_const_initializer, proves_reference, proves_structure,
};

#[cfg(feature = "angular")]
#[path = "config_composition_evidence.rs"]
pub(crate) mod evidence;

pub(super) fn result_args<'a>(
    authority: &TypeScriptAuthority,
    facet: &'a DeclarationFacet,
) -> Option<&'a [ExpressionFacet]> {
    let initializer = facet.initializer.as_ref()?;
    let ExpressionValue::Call(callee, args) = &initializer.value else {
        return None;
    };
    let ExpressionValue::Reference(Resolution::Resolved(api)) = &callee.value else {
        return None;
    };
    let id = &facet.declaration;
    let (package, export) = super::bootstrap_references::BootstrapApi::MergeConfig.identity();
    if !proves_reference(authority, id, callee, api)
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
    let qualified = if facet.type_annotation.is_some() {
        let operands = super::bootstrap_references::application_operands();
        super::typed_provider_root::admits_qualified(
            authority,
            facet,
            operands.config_package,
            operands.config_type,
        )
    } else {
        proves_const_initializer(authority, facet, initializer)
            && proves_structure(authority, id, initializer)
    };
    qualified.then_some(args.as_slice())
}

/// Preserve written positions while qualifying each input independently.
fn reference_arguments<'a>(
    authority: &'a TypeScriptAuthority,
    facet: &'a DeclarationFacet,
    args: &'a [ExpressionFacet],
) -> impl Iterator<Item = (usize, &'a ExpressionFacet, &'a DeclarationId)> {
    args.iter().enumerate().filter_map(move |(index, argument)| {
        let ExpressionValue::Reference(Resolution::Resolved(input)) = &argument.value else {
            return None;
        };
        proves_reference(authority, &facet.declaration, argument, input)
            .then_some((index, argument, input))
    })
}
#[cfg(feature = "angular")]
pub(crate) fn has_owner(authority: &TypeScriptAuthority) -> bool {
    authority.declaration_facets.iter().any(|facet| {
        facet.declaration.source == authority.source && result_args(authority, facet).is_some()
    })
}
pub(crate) fn project(authority: &TypeScriptAuthority) -> Vec<SemanticEdge> {
    #[cfg(test)]
    super::delegated_work_metrics::construction(2);
    let mut edges = Vec::new();
    for facet in &authority.declaration_facets {
        let id = &facet.declaration;
        if id.source != authority.source
            || id.source_hash != authority.source_hash
            || !authority.declarations.contains(id)
        {
            continue;
        }
        let mut bindings = authority
            .references
            .iter()
            .filter(|(name, namespace, _)| name == &id.name && *namespace == Namespace::Value);
        if !matches!(bindings.next(),Some((_,_,Resolution::Resolved(actual))) if actual==id)
            || bindings.next().is_some()
        {
            continue;
        }
        let Some(args) = result_args(authority, facet) else {
            continue;
        };
        for (_, _, input) in reference_arguments(authority, facet, args) {
            let Some(leaf) = authority
                .declaration_facets
                .iter()
                .find(|f| f.declaration == *input)
            else {
                continue;
            };
            if result_args(authority, leaf).is_none()
                && !super::application_config_providers::qualified_object(authority, leaf)
            {
                continue;
            }
            let edge = SemanticEdge {
                subject: super::string_token_authority::owner(id, "ApplicationConfig"),
                object: super::string_token_authority::owner(input, "ApplicationConfig"),
                relation: SemanticRelation::IncludesApplicationConfig,
                layer: "angular",
                call_evidence: None,
            };
            // Public pair semantics; all original argument facets remain private.
            if !edges.iter().any(|e: &SemanticEdge| {
                e.subject.canonical == edge.subject.canonical
                    && e.object.canonical == edge.object.canonical
            }) {
                edges.push(edge);
            }
        }
    }
    edges
}
