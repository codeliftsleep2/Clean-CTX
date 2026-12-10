//! Independent top-level NgRx Selector declarations; no reference resolution.
use crate::compression::capture_pipeline::CapturedNode;
use crate::ir::invocation_evidence::SourceSpan;
#[cfg(feature = "angular")]
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SelectorDeclarationEvidence {
    pub file: String,
    pub source_hash: String,
    pub name: String,
    pub declaration_span: SourceSpan,
    pub name_span: SourceSpan,
    pub initializer_span: SourceSpan,
    pub factory_span: SourceSpan,
    pub import_span: SourceSpan,
}

fn span(capture: &CapturedNode) -> SourceSpan {
    SourceSpan::new(capture.start_byte, capture.end_byte).expect("parser span is ordered")
}

pub(crate) fn collect(
    source: &str,
    canonical_path: Option<&str>,
    captures: &[CapturedNode],
) -> Vec<SelectorDeclarationEvidence> {
    let Some(file) = canonical_path.filter(|path| !path.is_empty()) else {
        return Vec::new();
    };
    let mut matches: BTreeMap<usize, BTreeMap<&str, &CapturedNode>> = BTreeMap::new();
    for capture in captures
        .iter()
        .filter(|capture| capture.name.starts_with("ngrx.selector."))
    {
        matches
            .entry(capture.match_index)
            .or_default()
            .insert(&capture.name, capture);
    }
    let Some(tree) = (!matches.is_empty())
        .then(|| crate::compression::language::safe_typescript_language())
        .flatten()
        .and_then(|language| {
            let mut parser = tree_sitter::Parser::new();
            parser.set_language(&language).ok()?;
            parser.parse(source, None)
        })
    else {
        return Vec::new();
    };
    let root = tree.root_node();
    let source_hash = crate::cache::content_hash(source.as_bytes());
    matches
        .values()
        .filter_map(|matched| {
            let name = matched.get("ngrx.selector.name")?;
            let factory = matched.get("ngrx.selector.factory")?;
            let declaration = matched.get("ngrx.selector.declaration")?;
            let initializer = matched.get("ngrx.selector.initializer")?;
            let factory_span = span(factory);
            let callee =
                root.named_descendant_for_byte_range(factory.start_byte, factory.end_byte)?;
            let import_span = factory_import_span(
                file,
                source,
                root,
                callee,
                &["createSelector", "createFeatureSelector"],
            )?;
            Some(SelectorDeclarationEvidence {
                file: file.into(),
                source_hash: source_hash.clone(),
                name: name.raw_text.clone(),
                declaration_span: span(declaration),
                name_span: span(name),
                initializer_span: span(initializer),
                factory_span,
                import_span,
            })
        })
        .collect()
}

pub(super) fn factory_import_span(
    file: &str,
    source: &str,
    root: tree_sitter::Node<'_>,
    callee: tree_sitter::Node<'_>,
    factory_names: &[&str],
) -> Option<SourceSpan> {
    use crate::ir::typescript_value_import_binding::{
        bind_named_value_import_in_tree, bind_namespace_value_import_in_tree,
    };
    let call = callee.parent()?;
    if call
        .children(&mut call.walk())
        .any(|child| matches!(child.kind(), "optional_chain" | "?."))
    {
        return None;
    }
    let span = SourceSpan::new(callee.start_byte(), callee.end_byte()).ok()?;
    let (module, name, import_span) = match callee.kind() {
        "identifier" => {
            let binding = bind_named_value_import_in_tree(file, source, span, false, true, root)?;
            (
                binding.module_specifier,
                binding.imported_name,
                binding.import_span,
            )
        }
        "member_expression" => {
            let binding = bind_namespace_value_import_in_tree(file, source, span, false, root)?;
            (
                binding.module_specifier,
                binding.imported_name,
                binding.import_span,
            )
        }
        _ => return None,
    };
    (module == "@ngrx/store" && factory_names.contains(&name.as_str())).then_some(import_span)
}

impl SelectorDeclarationEvidence {
    #[cfg(feature = "angular")]
    pub(crate) fn edge(&self) -> Option<SemanticEdge> {
        if self.file.is_empty()
            || self.source_hash.is_empty()
            || self.declaration_span.start_byte() > self.name_span.start_byte()
            || self.name_span.end_byte() > self.declaration_span.end_byte()
            || self.declaration_span.start_byte() > self.initializer_span.start_byte()
            || self.initializer_span.end_byte() > self.declaration_span.end_byte()
            || self.initializer_span.start_byte() > self.factory_span.start_byte()
            || self.factory_span.end_byte() > self.initializer_span.end_byte()
            || self.import_span.start_byte() >= self.import_span.end_byte()
        {
            return None;
        }
        let entity = EntityRef::new("ngrx", "Selector", &self.name);
        Some(SemanticEdge {
            relation: SemanticRelation::Defines,
            subject: entity.clone(),
            object: entity,
            layer: "ngrx",
            call_evidence: None,
        })
    }
}
