//! Private same-file TypeScript direct type-reference to named-import evidence.

// Prereq3b intentionally freezes private compilation-local evidence before
// the separately authorized Store-qualification consumer exists.
#![allow(dead_code)]

use super::invocation_evidence::SourceSpan;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TypeImportBinding {
    source_id: String,
    source_hash: String,
    type_reference_span: SourceSpan,
    type_head_span: SourceSpan,
    import_statement_span: SourceSpan,
    local_binding_span: SourceSpan,
    imported_symbol_span: SourceSpan,
    imported_symbol_name: String,
    module_specifier_span: SourceSpan,
    module_specifier: String,
}

impl TypeImportBinding {
    pub(crate) fn source_id(&self) -> &str {
        &self.source_id
    }

    pub(crate) fn source_hash(&self) -> &str {
        &self.source_hash
    }

    pub(crate) fn type_reference_span(&self) -> SourceSpan {
        self.type_reference_span
    }

    pub(crate) fn type_head_span(&self) -> SourceSpan {
        self.type_head_span
    }

    pub(crate) fn import_statement_span(&self) -> SourceSpan {
        self.import_statement_span
    }

    pub(crate) fn local_binding_span(&self) -> SourceSpan {
        self.local_binding_span
    }

    pub(crate) fn imported_symbol_span(&self) -> SourceSpan {
        self.imported_symbol_span
    }

    pub(crate) fn imported_symbol_name(&self) -> &str {
        &self.imported_symbol_name
    }

    pub(crate) fn module_specifier_span(&self) -> SourceSpan {
        self.module_specifier_span
    }

    pub(crate) fn module_specifier(&self) -> &str {
        &self.module_specifier
    }
}

/// Bind an exact supported direct type-reference occurrence to its same-file,
/// direct, unaliased named import. Unsupported or ambiguous forms fail closed.
#[cfg(test)]
pub(crate) fn bind_type_reference_to_named_import(
    source_id: &str,
    source: &str,
    type_reference_span: SourceSpan,
) -> Option<TypeImportBinding> {
    let language = crate::compression::language::safe_typescript_language()?;
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).ok()?;
    let tree = parser.parse(source, None)?;
    bind_type_reference_to_named_import_in_tree(
        source_id,
        source,
        type_reference_span,
        tree.root_node(),
    )
}

pub(crate) fn bind_type_reference_to_named_import_in_tree(
    source_id: &str,
    source: &str,
    type_reference_span: SourceSpan,
    root: tree_sitter::Node<'_>,
) -> Option<TypeImportBinding> {
    bind_type_reference_in_tree(source_id, source, type_reference_span, root, false)
}

pub(crate) fn bind_type_reference_in_tree(
    source_id: &str,
    source: &str,
    type_reference_span: SourceSpan,
    root: tree_sitter::Node<'_>,
    allow_alias: bool,
) -> Option<TypeImportBinding> {
    bind_type_reference_with_options(
        source_id,
        source,
        type_reference_span,
        root,
        allow_alias,
        false,
    )
}

pub(crate) fn bind_written_type_import_in_tree(
    source_id: &str,
    source: &str,
    type_reference_span: SourceSpan,
    root: tree_sitter::Node<'_>,
) -> Option<TypeImportBinding> {
    bind_type_reference_with_options(source_id, source, type_reference_span, root, true, true)
}

fn bind_type_reference_with_options(
    source_id: &str,
    source: &str,
    type_reference_span: SourceSpan,
    root: tree_sitter::Node<'_>,
    allow_alias: bool,
    allow_type_only: bool,
) -> Option<TypeImportBinding> {
    if root.has_error() {
        return None;
    }

    let reference = root.named_descendant_for_byte_range(
        type_reference_span.start_byte(),
        type_reference_span.end_byte(),
    )?;
    if reference.start_byte() != type_reference_span.start_byte()
        || reference.end_byte() != type_reference_span.end_byte()
    {
        return None;
    }
    let head = direct_type_head(reference)?;
    let name = head.utf8_text(source.as_bytes()).ok()?;
    let (statement, binding, imported, module) = select_import(root, name, source.as_bytes(), allow_type_only, allow_alias)?;
    let module_value = module.utf8_text(source.as_bytes()).ok()?;
    Some(TypeImportBinding {
        source_id: source_id.to_owned(),
        source_hash: crate::cache::content_hash(source.as_bytes()),
        type_reference_span,
        type_head_span: span(head)?,
        import_statement_span: span(statement)?,
        local_binding_span: span(binding)?,
        imported_symbol_span: span(imported)?,
        imported_symbol_name: imported.utf8_text(source.as_bytes()).ok()?.to_owned(),
        module_specifier_span: span(module)?,
        module_specifier: module_value.to_owned(),
    })
}

fn direct_type_head(reference: tree_sitter::Node<'_>) -> Option<tree_sitter::Node<'_>> {
    match reference.kind() {
        "type_identifier" => Some(reference),
        "generic_type" => reference.child_by_field_name("name")
            .filter(|head| head.kind() == "type_identifier"),
        _ => None,
    }
}

type ImportNodes<'tree> = (
    tree_sitter::Node<'tree>, tree_sitter::Node<'tree>, tree_sitter::Node<'tree>, tree_sitter::Node<'tree>,
);

fn select_import<'tree>(root: tree_sitter::Node<'tree>, name: &str, source: &[u8], allow_type_only: bool, allow_alias: bool) -> Option<ImportNodes<'tree>> {
    if has_type_space_collision(root, name, source) {
        return None;
    }
    let mut imports = Vec::new();
    collect_matching_imports(root, name, source, allow_type_only, &mut imports);
    let [selected] = imports.as_slice() else { return None };
    (allow_alias || selected.1 == selected.2).then_some(*selected)
}

/// A borrowed, operation-local view for written direct type imports. Only
/// import selection is reused. Each caller still provides its exact type node.
#[cfg(feature = "angular")]
type WrittenImport<'a> = (&'a str, &'a str);

#[cfg(feature = "angular")]
pub(crate) struct WrittenTypeImports<'source, 'tree> {
    source: &'source str,
    root: tree_sitter::Node<'tree>,
    imports: Option<WrittenImportIndex<'source>>,
}

#[cfg(feature = "angular")]
type WrittenImportIndex<'a> = std::collections::HashMap<&'a str, Option<WrittenImport<'a>>>;

#[cfg(feature = "angular")]
impl<'source, 'tree> WrittenTypeImports<'source, 'tree> {
    pub(crate) fn new(source: &'source str, root: tree_sitter::Node<'tree>) -> Self {
        Self { source, root, imports: None }
    }

    pub(crate) fn bind_direct(&mut self, node: tree_sitter::Node<'tree>) -> Option<(&'source str, &'source str)> {
        if self.root.has_error() || node.id() != self.root.named_descendant_for_byte_range(node.start_byte(), node.end_byte())?.id() {
            return None;
        }
        let name = direct_type_head(node)?.utf8_text(self.source.as_bytes()).ok()?;
        self.imports.get_or_insert_with(|| index_written_imports(self.root, self.source.as_bytes()))
            .get(name).copied().flatten()
    }
}

#[cfg(feature = "angular")]
fn index_written_imports<'a>(root: tree_sitter::Node<'_>, source: &'a [u8]) -> WrittenImportIndex<'a> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| counts.typescript_written_type_import_index_builds += 1);
    let mut index = WrittenImportIndex::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if let Some(name) = type_space_name(node, source) {
            index.insert(name, None);
        }
        if node.kind() == "import_statement" {
            visit_named_imports(node, true, |(_, local, imported, module)| {
                if let (Ok(local), Ok(imported), Ok(module)) = (local.utf8_text(source), imported.utf8_text(source), module.utf8_text(source)) {
                    index.entry(local).and_modify(|selected| *selected = None).or_insert(Some((module, imported)));
                }
            });
        } else {
            pending.extend(node.named_children(&mut node.walk()));
        }
    }
    index
}

fn span(node: tree_sitter::Node<'_>) -> Option<SourceSpan> {
    SourceSpan::new(node.start_byte(), node.end_byte()).ok()
}

fn collect_matching_imports<'tree>(
    node: tree_sitter::Node<'tree>,
    name: &str,
    source: &[u8],
    allow_type_only: bool,
    output: &mut Vec<(
        tree_sitter::Node<'tree>,
        tree_sitter::Node<'tree>,
        tree_sitter::Node<'tree>,
        tree_sitter::Node<'tree>,
    )>,
) {
    if node.kind() == "import_statement" {
        visit_named_imports(node, allow_type_only, |entry| {
            if entry.1.utf8_text(source).ok() == Some(name) {
                output.push(entry);
            }
        });
        return;
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_matching_imports(child, name, source, allow_type_only, output);
    }
}

fn visit_named_imports<'tree>(
    statement: tree_sitter::Node<'tree>,
    allow_type_only: bool,
    mut visit: impl FnMut(ImportNodes<'tree>),
) {
    if !allow_type_only && has_direct_child(statement, "type") {
        return;
    }
    let Some(module) = statement
        .child_by_field_name("source")
        .filter(|node| node.kind() == "string")
        .and_then(single_string_fragment)
    else {
        return;
    };
    let Some(clause) = statement
        .named_children(&mut statement.walk())
        .find(|node| node.kind() == "import_clause")
    else {
        return;
    };
    let Some(named) = clause
        .named_children(&mut clause.walk())
        .find(|node| node.kind() == "named_imports")
    else {
        return;
    };
    let mut cursor = named.walk();
    for specifier in named
        .named_children(&mut cursor)
        .filter(|node| node.kind() == "import_specifier")
    {
        if !allow_type_only && has_direct_child(specifier, "type") {
            continue;
        }
        let Some(imported) = specifier
            .child_by_field_name("name")
            .filter(|node| node.kind() == "identifier")
        else {
            continue;
        };
        let binding = specifier.child_by_field_name("alias").unwrap_or(imported);
        visit((statement, binding, imported, module));
    }
}

fn single_string_fragment(string: tree_sitter::Node<'_>) -> Option<tree_sitter::Node<'_>> {
    let fragments: Vec<_> = string
        .named_children(&mut string.walk())
        .filter(|node| node.kind() == "string_fragment")
        .collect();
    let [fragment] = fragments.as_slice() else {
        return None;
    };
    Some(*fragment)
}

fn has_direct_child(node: tree_sitter::Node<'_>, kind: &str) -> bool {
    node.children(&mut node.walk())
        .any(|child| child.kind() == kind)
}

fn has_type_space_collision(node: tree_sitter::Node<'_>, name: &str, source: &[u8]) -> bool {
    if type_space_name(node, source) == Some(name) {
        return true;
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .any(|child| has_type_space_collision(child, name, source))
}

fn type_space_name(node: tree_sitter::Node<'_>, source: &[u8]) -> Option<&str> {
    matches!(
        node.kind(),
        "type_alias_declaration"
            | "interface_declaration"
            | "class_declaration"
            | "abstract_class_declaration"
            | "enum_declaration"
            | "type_parameter"
    ).then(|| node
        .child_by_field_name("name")
        .and_then(|identifier| identifier.utf8_text(source).ok())).flatten()
}

#[cfg(test)]
#[path = "../tests/ir/typescript_type_import_binding.rs"]
mod tests;
