//! Shared exact native annotation/const-initializer proof for typed provider roots.
use crate::ir::typescript_resolution::declaration_facets::{DeclarationFacet, ExpressionValue};
use crate::ir::typescript_resolution::demanded_occurrences::DemandedValue;
use crate::ir::typescript_resolution::{DeclarationId, Namespace, Resolution, TypeScriptAuthority};
use crate::semantic_intelligence::typescript::{
    has_unique_declaration_facet, proves_const_initializer, proves_structure,
};

pub(super) fn admits(
    authority: &TypeScriptAuthority,
    facet: &DeclarationFacet,
    package: &str,
    export: &str,
) -> bool {
    let id = &facet.declaration;
    if id.source != authority.source
        || id.source_hash != authority.source_hash
        || id.kind != "variable_declarator"
        || !has_unique_declaration_facet(authority, id)
        || !authority.declarations.contains(id)
    {
        return false;
    }
    let (Some(annotation), Some(initializer)) = (&facet.type_annotation, &facet.initializer) else {
        return false;
    };
    if !(id.start <= annotation.start
        && annotation.start < annotation.end
        && annotation.end <= initializer.start
        && initializer.start < initializer.end
        && initializer.end <= id.end)
    {
        return false;
    }
    let ExpressionValue::Reference(Resolution::Resolved(target)) = &annotation.value else {
        return false;
    };
    proves_source_type_reference(authority, annotation, target)
        && super::class_role_authority::public_entry_api(
            authority,
            target,
            package,
            package,
            export,
            Namespace::Type,
        )
        && proves_structure(authority, id, initializer)
}

/// Qualified native typed-object identity for an already demanded target.
/// Owner-only inventories remain required for existing source-owned consumers.
pub(super) fn admits_qualified(
    authority: &TypeScriptAuthority,
    facet: &DeclarationFacet,
    package: &str,
    export: &str,
) -> bool {
    qualified_type(authority, facet, package, export).is_some()
}

pub(super) fn qualified_type<'a>(
    authority: &'a TypeScriptAuthority,
    facet: &'a DeclarationFacet,
    package: &str,
    export: &str,
) -> Option<&'a DeclarationId> {
    qualify_type(authority, facet, package, export, false)
}

/// Source-owned route roots require both lexical and demanded type evidence.
#[cfg(feature = "angular")]
pub(super) fn qualified_source_type<'a>(
    authority: &'a TypeScriptAuthority,
    facet: &'a DeclarationFacet,
    package: &str,
    export: &str,
) -> Option<&'a DeclarationId> {
    let id = &facet.declaration;
    if id.source != authority.source
        || id.source_hash != authority.source_hash
        || !authority.declarations.contains(id)
    {
        return None;
    }
    qualify_type(authority, facet, package, export, true)
}

fn qualify_type<'a>(
    authority: &'a TypeScriptAuthority,
    facet: &'a DeclarationFacet,
    package: &str,
    export: &str,
    require_source_reference: bool,
) -> Option<&'a DeclarationId> {
    let id = &facet.declaration;
    let (Some(annotation), Some(initializer)) = (&facet.type_annotation, &facet.initializer) else {
        return None;
    };
    if !proves_const_initializer(authority, facet, initializer) {
        return None;
    }
    let ExpressionValue::Reference(Resolution::Resolved(target)) = &annotation.value else {
        return None;
    };
    let Some(DemandedValue::TypeReference(Resolution::Resolved(actual))) = authority.demanded_at(
        &id.source,
        &id.source_hash,
        annotation.start,
        annotation.end,
    ) else {
        return None;
    };
    (actual == target
        && (!require_source_reference
            || proves_source_type_reference(authority, annotation, target))
        && super::class_role_authority::public_entry_api(
            authority,
            target,
            package,
            package,
            export,
            Namespace::Type,
        )
        && proves_structure(authority, id, initializer))
        .then_some(target)
}

fn proves_source_type_reference(
    authority: &TypeScriptAuthority,
    annotation: &crate::ir::typescript_resolution::declaration_facets::ExpressionFacet,
    target: &DeclarationId,
) -> bool {
    let Ok(span) =
        crate::ir::invocation_evidence::SourceSpan::new(annotation.start, annotation.end)
    else {
        return false;
    };
    crate::semantic_intelligence::select_exact(
        crate::semantic_intelligence::typescript::type_reference(authority, span),
        target,
    )
    .is_ok()
}

pub(super) fn admits_satisfies(
    authority: &TypeScriptAuthority,
    facet: &DeclarationFacet,
    package: &str,
    export: &str,
) -> bool {
    satisfies_type(authority, facet, package, export).is_some()
}

pub(super) fn satisfies_type<'a>(
    authority: &'a TypeScriptAuthority,
    facet: &'a DeclarationFacet,
    package: &str,
    export: &str,
) -> Option<&'a DeclarationId> {
    let id = &facet.declaration;
    let object = facet.initializer.as_ref()?;
    if facet.type_annotation.is_some()
        || id.kind != "variable_declarator"
        || !has_unique_declaration_facet(authority, id)
    {
        return None;
    }
    let Some(DemandedValue::Declaration {
        id: actual,
        is_const: true,
        annotation: None,
        initializer: Some((start, end)),
        ..
    }) = authority.demanded_at(&id.source, &id.source_hash, id.start, id.end)
    else {
        return None;
    };
    if actual != id
        || !(id.start <= *start && *start == object.start && object.end < *end && *end <= id.end)
    {
        return None;
    }
    let Some(DemandedValue::Structure { kind, children }) =
        authority.demanded_at(&id.source, &id.source_hash, *start, *end)
    else {
        return None;
    };
    let [(value, value_start, value_end), (ty, ty_start, ty_end)] = children.as_slice() else {
        return None;
    };
    if kind != "satisfies"
        || value != "value"
        || ty != "type"
        || (*value_start, *value_end) != (object.start, object.end)
        || !(object.end <= *ty_start && *ty_start < *ty_end && *ty_end <= *end)
        || !proves_structure(authority, id, object)
    {
        return None;
    }
    let Some(DemandedValue::TypeReference(Resolution::Resolved(target))) =
        authority.demanded_at(&id.source, &id.source_hash, *ty_start, *ty_end)
    else {
        return None;
    };
    super::class_role_authority::public_entry_api(
        authority,
        target,
        package,
        package,
        export,
        Namespace::Type,
    )
    .then_some(target)
}
