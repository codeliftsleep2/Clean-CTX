//! Functional DI role interpretation over retained native type/value evidence.
use super::class_role_authority::public_api;
use crate::ir::invocation_evidence::{InvocationOccurrence, SourceSpan, WrittenCallee};
#[cfg(feature = "angular")]
use crate::ir::typescript_resolution::Resolution;
use crate::ir::typescript_resolution::{DeclarationId, TypeScriptAuthority};
use std::collections::BTreeMap;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FunctionalRole<'a> {
    pub(super) entry: &'a str,
    pub(super) kind: &'a str,
    package: Option<&'a str>,
}

pub(super) fn functional_role(name: &str) -> Option<&'static FunctionalRole<'static>> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Row<'a> {
        export: &'a str,
        #[serde(borrow)]
        role: FunctionalRole<'a>,
    }
    static ROLES: std::sync::OnceLock<Vec<(&'static str, FunctionalRole<'static>)>> =
        std::sync::OnceLock::new();
    ROLES.get_or_init(|| {
        crate::semantic_intelligence::compile_reference(
            include_str!("functional-role-reference.json"),
            |row: Row<'static>| Some((row.export, row.role)),
        )
        .expect("valid Angular functional role reference")
    })
    .iter()
    .find_map(|(export, role)| (*export == name).then_some(role))
}

fn role_kind(
    authority: &TypeScriptAuthority,
    role: &crate::ir::typescript_resolution::DeclarationId,
) -> Option<&'static str> {
    let definition = functional_role(&role.name)?;
    let admitted = if let Some(package) = definition.package {
        super::class_role_authority::public_entry_api(
            authority,
            role,
            package,
            definition.entry,
            &role.name,
            crate::ir::typescript_resolution::Namespace::Type,
        )
    } else {
        public_api(authority, role, definition.entry, &role.name)
    };
    admitted.then_some(definition.kind)
}

/// Producer applicability only; exact owner/call admission remains in project.
#[cfg(feature = "angular")]
pub(crate) fn has_role(authority: &TypeScriptAuthority) -> bool {
    authority.type_reference_sites.iter().any(|(_,_,resolution)|
        matches!(resolution, Resolution::Resolved(role) if role_kind(authority, role).is_some()))
}

pub(super) fn project<'a>(
    authority: &'a TypeScriptAuthority,
    root: tree_sitter::Node<'_>,
    call: &InvocationOccurrence,
    roles: &mut BTreeMap<&'a DeclarationId, Option<&'static str>>,
) -> Option<crate::layers::meta::semantic::SemanticEdge> {
    let callee = match call.callee() {
        WrittenCallee::Free { terminal } => *terminal,
        WrittenCallee::Member { receiver, terminal } => {
            SourceSpan::new(receiver.start_byte(), terminal.end_byte()).ok()?
        }
        _ => return None,
    };
    let api = authority.value_reference_at(callee)?;
    if !public_api(authority, api, "@angular/core", "inject") {
        return None;
    }
    let context = call.declaration_context()?;
    let span = context.declaration();
    let mut node = root.named_descendant_for_byte_range(span.start_byte(), span.end_byte())?;
    if node.start_byte() != span.start_byte() || node.end_byte() != span.end_byte() {
        return None;
    }
    while node.kind() != "variable_declarator" {
        node = node.parent()?;
    }
    let value = node.child_by_field_name("value")?;
    if !(matches!(value.kind(), "arrow_function" | "function_expression")
        && value.start_byte() <= call.span().start_byte()
        && call.span().end_byte() <= value.end_byte())
    {
        return None;
    }
    let annotation = node.child_by_field_name("type")?;
    let role_type = annotation.named_child(0)?;
    let role_type = if role_type.kind() == "generic_type" {
        role_type.child_by_field_name("name")?
    } else {
        role_type
    };
    let span = SourceSpan::new(role_type.start_byte(), role_type.end_byte()).ok()?;
    let role = crate::semantic_intelligence::established(
        crate::semantic_intelligence::typescript::type_reference(authority, span),
    )
    .ok()?;
    let kind = (*roles
        .entry(role)
        .or_insert_with(|| role_kind(authority, role)))?;
    let mut owners = authority.declarations.iter().filter(|id| {
        id.source == authority.source
            && id.start == node.start_byte()
            && id.end == node.end_byte()
            && id.kind == "variable_declarator"
            && id.source_hash == authority.source_hash
    });
    let owner = owners.next()?;
    if owners.next().is_some() {
        return None;
    }
    let index = authority.declaration_facet_index(owner)?;
    let same_owner = |index| {
        authority
            .declaration_facets
            .get(index)
            .is_some_and(|facet| facet.declaration == *owner)
    };
    if index.checked_sub(1).is_some_and(same_owner) || same_owner(index + 1) {
        return None;
    }
    let token = authority.value_reference_at(call.arguments().first()?.span())?;
    Some(super::inject_authority::canonical_edge(owner, kind, token))
}
