//! Borrowed operation-local index for exact TypeScript direct import observations.
#[cfg(any(feature = "angular", test))]
use super::NamespaceValueImportBinding;
use super::{SourceSpan, ValueImportBinding};
use crate::ir::typescript_identifier_binding::lookup_value_identifier_in_tree;
use std::{
    cell::{OnceCell, RefCell},
    collections::BTreeMap,
};
use tree_sitter::Node;

#[derive(Clone, Copy)]
struct Named<'a> {
    module: &'a str,
    imported: &'a str,
    span: SourceSpan,
}

#[derive(Clone, Copy)]
struct Namespace<'a> {
    module: &'a str,
    span: SourceSpan,
}

#[derive(Default)]
struct Imports<'a> {
    named: BTreeMap<&'a str, Vec<Named<'a>>>,
    namespaces: BTreeMap<&'a str, Vec<Namespace<'a>>>,
    #[cfg(feature = "angular")]
    relative_modules: std::collections::BTreeSet<&'a str>,
}

/// Acquisition and revision are pinned to the same source and retained tree.
/// Import uniqueness is operation-local; each consumer still proves its exact
/// lexical occurrence independently, including shadowing and optional access.
pub(crate) struct ValueImportIndex<'source, 'tree> {
    source_id: &'source str,
    source: &'source str,
    root: Node<'tree>,
    imports: OnceCell<Imports<'source>>,
    hash: OnceCell<String>,
    scope: RefCell<BTreeMap<SourceSpan, bool>>,
}

impl<'source, 'tree> ValueImportIndex<'source, 'tree> {
    pub(crate) fn new(source_id: &'source str, source: &'source str, root: Node<'tree>) -> Self {
        Self {
            source_id,
            source,
            root,
            imports: OnceCell::new(),
            hash: OnceCell::new(),
            scope: RefCell::new(BTreeMap::new()),
        }
    }

    pub(super) fn tree_root(&self) -> Node<'tree> {
        self.root
    }

    pub(crate) fn matches(&self, source: &str, root: Node<'_>) -> bool {
        std::ptr::eq(self.source, source) && self.root == root
    }

    pub(crate) fn matches_owner(&self, source_id: &str, source: &str, root: Node<'_>) -> bool {
        self.source_id == source_id && self.matches(source, root)
    }

    fn imports(&self) -> &Imports<'source> {
        self.imports.get_or_init(|| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| {
                counts.typescript_value_import_index_builds += 1
            });
            let mut imports = Imports::default();
            collect_imports(self.root, self.source.as_bytes(), &mut imports);
            imports
        })
    }

    #[cfg(feature = "angular")]
    pub(crate) fn written_relative_modules(&self) -> impl Iterator<Item = &'source str> + '_ {
        self.imports().relative_modules.iter().copied()
    }

    fn reference(&self, span: SourceSpan) -> Option<Node<'tree>> {
        if self.root.has_error() {
            return None;
        }
        let reference = self
            .root
            .named_descendant_for_byte_range(span.start_byte(), span.end_byte())?;
        (reference.start_byte() == span.start_byte() && reference.end_byte() == span.end_byte())
            .then_some(reference)
    }

    /// Establish that this exact value occurrence has no local binding.
    /// Import and framework eligibility are separate checks.
    pub(crate) fn unshadowed(&self, span: SourceSpan) -> bool {
        if let Some(result) = self.scope.borrow().get(&span).copied() {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| {
                counts.typescript_value_import_scope_reuses += 1
            });
            return result;
        }
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| {
            counts.typescript_value_import_scope_checks += 1
        });
        let result = matches!(
            lookup_value_identifier_in_tree(self.source_id, self.source, span, self.root),
            Ok(None)
        );
        self.scope.borrow_mut().insert(span, result);
        result
    }

    fn named(
        &self,
        span: SourceSpan,
        relative_only: bool,
        allow_alias: bool,
    ) -> Option<(&'source str, Named<'source>)> {
        let reference = self.reference(span)?;
        if !matches!(
            reference.kind(),
            "identifier" | "shorthand_property_identifier"
        ) {
            return None;
        }
        let local = reference.utf8_text(self.source.as_bytes()).ok()?;
        let [record] = self.imports().named.get(local)?.as_slice() else {
            return None;
        };
        if (!allow_alias && record.imported != local)
            || (relative_only && !relative_module(record.module))
            || !self.unshadowed(span)
        {
            return None;
        }
        Some((local, *record))
    }

    fn namespace(
        &self,
        span: SourceSpan,
        relative_only: bool,
    ) -> Option<(&'source str, &'source str, Namespace<'source>)> {
        let reference = self.reference(span)?;
        if reference.kind() != "member_expression"
            || reference
                .children(&mut reference.walk())
                .any(|child| matches!(child.kind(), "optional_chain" | "?."))
        {
            return None;
        }
        let namespace = reference.child_by_field_name("object")?;
        let member = reference.child_by_field_name("property")?;
        if namespace.kind() != "identifier" || member.kind() != "property_identifier" {
            return None;
        }
        let local = namespace.utf8_text(self.source.as_bytes()).ok()?;
        let imported = member.utf8_text(self.source.as_bytes()).ok()?;
        let [record] = self.imports().namespaces.get(local)?.as_slice() else {
            return None;
        };
        if (relative_only && !relative_module(record.module))
            || !self.unshadowed(SourceSpan::new(namespace.start_byte(), namespace.end_byte()).ok()?)
        {
            return None;
        }
        Some((local, imported, *record))
    }

    pub(crate) fn bind_named(
        &self,
        span: SourceSpan,
        relative_only: bool,
        allow_alias: bool,
    ) -> Option<ValueImportBinding> {
        let (local, record) = self.named(span, relative_only, allow_alias)?;
        Some(ValueImportBinding {
            source_id: self.source_id.to_owned(),
            source_hash: self.source_hash().to_owned(),
            reference_span: span,
            import_span: record.span,
            imported_name: record.imported.to_owned(),
            local_name: local.to_owned(),
            module_specifier: record.module.to_owned(),
        })
    }

    #[cfg(any(feature = "angular", test))]
    pub(crate) fn bind_namespace(
        &self,
        span: SourceSpan,
        relative_only: bool,
    ) -> Option<NamespaceValueImportBinding> {
        let (local, imported, record) = self.namespace(span, relative_only)?;
        Some(NamespaceValueImportBinding {
            source_id: self.source_id.to_owned(),
            source_hash: self.source_hash().to_owned(),
            reference_span: span,
            import_span: record.span,
            namespace_name: local.to_owned(),
            imported_name: imported.to_owned(),
            module_specifier: record.module.to_owned(),
        })
    }

    /// For consumers operating entirely inside this borrowed source snapshot.
    pub(crate) fn bind_callee(
        &self,
        span: SourceSpan,
        member: bool,
    ) -> Option<(&'source str, &'source str)> {
        self.callee_import(span, member)
            .map(|(module, name, _)| (module, name))
    }

    pub(crate) fn callee_import(
        &self,
        span: SourceSpan,
        member: bool,
    ) -> Option<(&'source str, &'source str, SourceSpan)> {
        if member {
            let (_, imported, record) = self.namespace(span, false)?;
            Some((record.module, imported, record.span))
        } else {
            let (_, record) = self.named(span, false, true)?;
            Some((record.module, record.imported, record.span))
        }
    }

    fn source_hash(&self) -> &str {
        self.hash
            .get_or_init(|| crate::cache::content_hash(self.source.as_bytes()))
    }
}

fn relative_module(module: &str) -> bool {
    module.starts_with("./") || module.starts_with("../")
}

fn collect_imports<'a>(root: Node<'_>, source: &'a [u8], output: &mut Imports<'a>) {
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if node.kind() != "import_statement" {
            pending.extend(node.named_children(&mut node.walk()));
            continue;
        }
        let Some(module) = node
            .child_by_field_name("source")
            .and_then(|string| string.named_child(0))
            .and_then(|fragment| fragment.utf8_text(source).ok())
        else {
            continue;
        };
        #[cfg(feature = "angular")]
        if relative_module(module) {
            output.relative_modules.insert(module);
        }
        if node.children(&mut node.walk()).any(|child| child.kind() == "type") {
            continue;
        }
        let Ok(statement_span) = SourceSpan::new(node.start_byte(), node.end_byte()) else {
            continue;
        };
        collect_specifiers(node, module, statement_span, source, output);
    }
}

fn collect_specifiers<'a>(
    node: Node<'_>,
    module: &'a str,
    statement_span: SourceSpan,
    source: &'a [u8],
    output: &mut Imports<'a>,
) {
    match node.kind() {
        "import_specifier" => {
            if node
                .children(&mut node.walk())
                .any(|child| child.kind() == "type")
            {
                return;
            }
            let Some(imported) = node
                .child_by_field_name("name")
                .and_then(|name| name.utf8_text(source).ok())
            else {
                return;
            };
            let Some(local) = node
                .child_by_field_name("alias")
                .or_else(|| node.child_by_field_name("name"))
                .and_then(|name| name.utf8_text(source).ok())
            else {
                return;
            };
            if let Ok(span) = SourceSpan::new(node.start_byte(), node.end_byte()) {
                output.named.entry(local).or_default().push(Named {
                    module,
                    imported,
                    span,
                });
            }
        }
        "namespace_import" => {
            if let Some(local) = node
                .named_child(0)
                .and_then(|binding| binding.utf8_text(source).ok())
            {
                output.namespaces.entry(local).or_default().push(Namespace {
                    module,
                    span: statement_span,
                });
            }
        }
        _ => {
            for child in node.named_children(&mut node.walk()) {
                collect_specifiers(child, module, statement_span, source, output);
            }
        }
    }
}
