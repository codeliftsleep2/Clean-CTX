//! Current source evidence for direct exports and bounded named re-exports.
pub(super) fn exports_const(path: &str, name: &str, expected_hash: Option<&str>) -> bool {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.export_reads += 1);
    let Ok(source) = std::fs::read_to_string(path) else {
        return false;
    };
    if expected_hash.is_some_and(|hash| crate::cache::content_hash(source.as_bytes()) != hash) {
        return false;
    }
    let Some(language) = crate::compression::language::safe_typescript_language() else {
        return false;
    };
    let mut parser = tree_sitter::Parser::new();
    if parser.set_language(&language).is_err() {
        return false;
    }
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.export_parses += 1);
    let Some(tree) = parser.parse(&source, None) else {
        return false;
    };
    let root = tree.root_node();
    if root.has_error() {
        return false;
    }
    let mut count = 0;
    for export in root
        .named_children(&mut root.walk())
        .filter(|node| node.kind() == "export_statement")
    {
        if matching_export_specifiers(export, source.as_bytes(), name)
            .next()
            .is_some()
        {
            return false;
        }
        count += exported_const_count(export, source.as_bytes(), name);
    }
    count == 1
}

/// Resolve one explicit named export to its original relative module and name.
pub(super) fn named_reexport(path: &str, name: &str) -> Option<(String, String)> {
    use crate::ir::invocation_evidence::SourceSpan;
    use crate::ir::typescript_value_import_binding::bind_named_value_import_in_tree;

    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.ngrx_reexport_reads += 1);
    let source = std::fs::read_to_string(path).ok()?;
    let language = crate::compression::language::safe_typescript_language()?;
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).ok()?;
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.ngrx_reexport_parses += 1);
    let tree = parser.parse(&source, None)?;
    let root = tree.root_node();
    if root.has_error() {
        return None;
    }
    let bytes = source.as_bytes();
    let mut selected = None;
    for export in root
        .named_children(&mut root.walk())
        .filter(|node| node.kind() == "export_statement")
    {
        if exported_const_count(export, bytes, name) > 0 {
            return None;
        }
        for specifier in matching_export_specifiers(export, bytes, name) {
            let original = specifier.child_by_field_name("name")?;
            if selected.is_some()
                || [export, specifier].iter().any(|node| {
                    node.children(&mut node.walk())
                        .any(|child| child.kind() == "type")
                })
                || original.kind() != "identifier"
            {
                return None;
            }
            selected = Some((export, original));
        }
    }
    let (export, original) = selected?;
    if let Some(module) = export.child_by_field_name("source") {
        let module = module.named_child(0)?.utf8_text(bytes).ok()?;
        if !(module.starts_with("./") || module.starts_with("../")) {
            return None;
        }
        return Some((
            module.to_owned(),
            original.utf8_text(bytes).ok()?.to_owned(),
        ));
    }
    let span = SourceSpan::new(original.start_byte(), original.end_byte()).ok()?;
    let binding = bind_named_value_import_in_tree(path, &source, span, true, true, root)?;
    Some((binding.module_specifier, binding.imported_name))
}

pub(super) fn exports_function(path: &str, name: &str) -> bool {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.export_reads += 1);
    let Ok(source) = std::fs::read_to_string(path) else {
        return false;
    };
    let Some(language) = crate::compression::language::safe_typescript_language() else {
        return false;
    };
    let mut parser = tree_sitter::Parser::new();
    if parser.set_language(&language).is_err() {
        return false;
    }
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.export_parses += 1);
    let Some(tree) = parser
        .parse(&source, None)
        .filter(|tree| !tree.root_node().has_error())
    else {
        return false;
    };
    let root = tree.root_node();
    root.named_children(&mut root.walk())
        .filter(|node| node.kind() == "export_statement")
        .filter_map(|export| export.named_child(0))
        .any(|declaration| {
            declaration.kind() == "function_declaration"
                && declaration
                    .child_by_field_name("name")
                    .and_then(|identifier| identifier.utf8_text(source.as_bytes()).ok())
                    == Some(name)
        })
}

fn matching_export_specifiers<'tree>(
    export: tree_sitter::Node<'tree>,
    source: &[u8],
    name: &str,
) -> impl Iterator<Item = tree_sitter::Node<'tree>> {
    export
        .named_children(&mut export.walk())
        .find(|node| node.kind() == "export_clause")
        .into_iter()
        .flat_map(|clause| {
            (0..clause.named_child_count())
                .filter_map(move |index| clause.named_child(index as u32))
        })
        .filter(move |specifier| {
            specifier.kind() == "export_specifier"
                && specifier
                    .child_by_field_name("alias")
                    .or_else(|| specifier.child_by_field_name("name"))
                    .and_then(|name| name.utf8_text(source).ok())
                    == Some(name)
        })
}

fn exported_const_count(export: tree_sitter::Node<'_>, source: &[u8], name: &str) -> usize {
    let Some(declaration) = export.child_by_field_name("declaration") else {
        return 0;
    };
    if declaration.kind() != "lexical_declaration"
        || !declaration
            .children(&mut declaration.walk())
            .any(|child| child.kind() == "const")
    {
        return 0;
    }
    declaration
        .named_children(&mut declaration.walk())
        .filter(|item| {
            item.kind() == "variable_declarator"
                && item
                    .child_by_field_name("name")
                    .and_then(|name| name.utf8_text(source).ok())
                    == Some(name)
        })
        .count()
}
