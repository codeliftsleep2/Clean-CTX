//! Written native merge inputs; no provider flattening, merge order or runtime values.
use crate::ir::typescript_resolution::declaration_facets::{
    DeclarationFacet, ExpressionFacet, ExpressionValue,
};
use crate::ir::typescript_resolution::demanded_occurrences::DemandedValue;
use crate::ir::typescript_resolution::{Namespace, Resolution, TypeScriptAuthority};
#[cfg(feature = "angular")]
use crate::layers::meta::semantic::EntityRef;
use crate::layers::meta::semantic::{SemanticEdge, SemanticRelation};

#[cfg(feature = "angular")]
#[path = "config_composition_evidence.rs"]
pub(crate) mod evidence;

pub(super) fn result_args<'a>(
    authority: &TypeScriptAuthority,
    facet: &'a DeclarationFacet,
) -> Option<&'a [ExpressionFacet]> {
    let initializer = facet.initializer.as_ref()?;
    let id = &facet.declaration;
    let operands = super::bootstrap_references::application_operands();
    if !super::typed_provider_root::admits_qualified(
        authority,
        facet,
        operands.config_package,
        operands.config_type,
    ) && !(facet.type_annotation.is_none()
        && id.kind == "variable_declarator"
        && id.start <= initializer.start
        && initializer.start < initializer.end
        && initializer.end <= id.end
        && authority
            .declaration_facets
            .iter()
            .filter(|other| other.declaration == *id)
            .count()
            == 1
        && matches!(authority.demanded_at(&id.source, &id.source_hash, id.start, id.end),
            Some(DemandedValue::Declaration { id: actual, is_const: true, annotation: None, initializer: Some(span), .. })
                if actual == id && *span == (initializer.start, initializer.end))
        && authority.admits_demanded_structure(&id.source, &id.source_hash, initializer))
    {
        return None;
    }
    let ExpressionValue::Call(callee, args) = &initializer.value else {
        return None;
    };
    let ExpressionValue::Reference(Resolution::Resolved(api)) = &callee.value else {
        return None;
    };
    let (package, export) = super::bootstrap_references::BootstrapApi::MergeConfig.identity();
    if authority.demanded_reference_at(&id.source, &id.source_hash, callee.start, callee.end)
        != Some(api)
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
        for arg in args {
            let ExpressionValue::Reference(Resolution::Resolved(input)) = &arg.value else {
                continue;
            };
            if authority.demanded_reference_at(&id.source, &id.source_hash, arg.start, arg.end)
                != Some(input)
            {
                continue;
            }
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
#[cfg(feature = "angular")]
pub(crate) fn admits_projected(projected: &[SemanticEdge], edge: &SemanticEdge) -> bool {
    let same = |a: &EntityRef, b: &EntityRef| {
        a.domain == b.domain
            && a.entity_type == b.entity_type
            && a.name == b.name
            && a.file == b.file
            && a.canonical == b.canonical
    };
    edge.call_evidence.is_none()
        && projected.iter().any(|expected| {
            expected.relation == edge.relation
                && expected.layer == edge.layer
                && same(&expected.subject, &edge.subject)
                && same(&expected.object, &edge.object)
        })
}
