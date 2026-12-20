//! Exact TypeScript value-reference to direct named-import evidence.

use super::invocation_evidence::SourceSpan;
#[path = "typescript_value_import_index.rs"]
mod index;
pub(crate) use index::ValueImportIndex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValueImportBinding {
    pub source_id: String,
    pub source_hash: String,
    pub reference_span: SourceSpan,
    pub import_span: SourceSpan,
    pub imported_name: String,
    pub local_name: String,
    pub module_specifier: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg(any(feature = "angular", test))]
pub(crate) struct NamespaceValueImportBinding {
    pub source_id: String,
    pub source_hash: String,
    pub reference_span: SourceSpan,
    pub import_span: SourceSpan,
    pub namespace_name: String,
    pub imported_name: String,
    pub module_specifier: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NamedObjectMemberImportBinding {
    pub source_id: String,
    pub source_hash: String,
    pub reference_span: SourceSpan,
    pub imported_object: String,
    pub local_object: String,
    pub member_name: String,
    pub module_specifier: String,
}

/// Bind `LocalAlias.member` through one direct-relative named value import.
/// This is declaration mechanics only; no framework role is implied.
pub(crate) fn bind_direct_named_object_member_import(
    source_id: &str,
    source: &str,
    reference_span: SourceSpan,
) -> Option<NamedObjectMemberImportBinding> {
    let language = crate::compression::language::safe_typescript_language()?;
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).ok()?;
    let tree = parser.parse(source, None)?;
    if tree.root_node().has_error() {
        return None;
    }
    let reference = tree
        .root_node()
        .named_descendant_for_byte_range(reference_span.start_byte(), reference_span.end_byte())?;
    if reference.kind() != "member_expression"
        || reference.start_byte() != reference_span.start_byte()
        || reference.end_byte() != reference_span.end_byte()
    {
        return None;
    }
    let object = reference.child_by_field_name("object")?;
    let member = reference.child_by_field_name("property")?;
    if object.kind() != "identifier" || member.kind() != "property_identifier" {
        return None;
    }
    let object_span = SourceSpan::new(object.start_byte(), object.end_byte()).ok()?;
    let binding = bind_named_value_import_in_tree(
        source_id,
        source,
        object_span,
        true,
        true,
        tree.root_node(),
    )?;
    Some(NamedObjectMemberImportBinding {
        source_id: source_id.to_owned(),
        source_hash: binding.source_hash,
        reference_span,
        imported_object: binding.imported_name,
        local_object: binding.local_name,
        member_name: member.utf8_text(source.as_bytes()).ok()?.to_owned(),
        module_specifier: binding.module_specifier,
    })
}

/// Bind one exact identifier occurrence to one value-space named
/// import from a direct-relative module. Framework meaning is deliberately
/// outside this mechanical boundary. An `as` alias is normalized into separate
/// imported and local names; the local spelling never becomes declaration
/// identity.
#[cfg(test)]
pub(crate) fn bind_direct_named_value_import(
    source_id: &str,
    source: &str,
    reference_span: SourceSpan,
) -> Option<ValueImportBinding> {
    bind_named_value_import_with_scope(source_id, source, reference_span, true, false)
}

pub(crate) fn bind_direct_named_value_import_allow_alias(
    source_id: &str,
    source: &str,
    reference_span: SourceSpan,
) -> Option<ValueImportBinding> {
    bind_named_value_import_with_scope(source_id, source, reference_span, true, true)
}

/// Bind one exact identifier occurrence to one value-space named
/// import. Framework consumers interpret the returned module specifier.
#[cfg(feature = "typescript")]
pub(crate) fn bind_named_value_import(
    source_id: &str,
    source: &str,
    reference_span: SourceSpan,
) -> Option<ValueImportBinding> {
    bind_named_value_import_with_scope(source_id, source, reference_span, false, false)
}

pub(crate) fn bind_named_value_import_allow_alias(
    source_id: &str,
    source: &str,
    reference_span: SourceSpan,
) -> Option<ValueImportBinding> {
    bind_named_value_import_with_scope(source_id, source, reference_span, false, true)
}

fn bind_named_value_import_with_scope(
    source_id: &str,
    source: &str,
    reference_span: SourceSpan,
    relative_only: bool,
    allow_alias: bool,
) -> Option<ValueImportBinding> {
    let language = crate::compression::language::safe_typescript_language()?;
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).ok()?;
    let tree = parser.parse(source, None)?;
    bind_named_value_import_in_tree(
        source_id,
        source,
        reference_span,
        relative_only,
        allow_alias,
        tree.root_node(),
    )
}

pub(crate) fn bind_named_value_import_in_tree(
    source_id: &str,
    source: &str,
    reference_span: SourceSpan,
    relative_only: bool,
    allow_alias: bool,
    root: tree_sitter::Node<'_>,
) -> Option<ValueImportBinding> {
    ValueImportIndex::new(source_id, source, root).bind_named(
        reference_span,
        relative_only,
        allow_alias,
    )
}

/// Bind one exact `Namespace.member` occurrence through one value-space
/// namespace import from a direct-relative module. Export and framework
/// authority remain outside this mechanical boundary.
#[cfg(test)]
pub(crate) fn bind_direct_namespace_value_import(
    source_id: &str,
    source: &str,
    reference_span: SourceSpan,
) -> Option<NamespaceValueImportBinding> {
    let language = crate::compression::language::safe_typescript_language()?;
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).ok()?;
    let tree = parser.parse(source, None)?;
    ValueImportIndex::new(source_id, source, tree.root_node()).bind_namespace(reference_span, true)
}

#[cfg(test)]
#[path = "../tests/ir/typescript_value_import_binding.rs"]
mod tests;
