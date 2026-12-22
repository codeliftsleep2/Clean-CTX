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
    tree: Option<&tree_sitter::Tree>,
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
    let Some(tree) = tree.filter(|_| !matches.is_empty()) else {
        return Vec::new();
    };
    let root = tree.root_node();
    let imports =
        crate::ir::typescript_value_import_binding::ValueImportIndex::new(file, source, root);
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
            let import_span =
                factory_import_span(&imports, callee, super::factory_profile::Role::Selector)?;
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
    imports: &crate::ir::typescript_value_import_binding::ValueImportIndex<'_, '_>,
    callee: tree_sitter::Node<'_>,
    role: super::factory_profile::Role,
) -> Option<SourceSpan> {
    factory_import(imports, callee, role).map(|(_, span)| span)
}

pub(super) fn factory_import<'source>(
    imports: &crate::ir::typescript_value_import_binding::ValueImportIndex<'source, '_>,
    callee: tree_sitter::Node<'_>,
    role: super::factory_profile::Role,
) -> Option<(&'source str, SourceSpan)> {
    let call = callee.parent()?;
    if call
        .children(&mut call.walk())
        .any(|child| matches!(child.kind(), "optional_chain" | "?."))
    {
        return None;
    }
    let span = SourceSpan::new(callee.start_byte(), callee.end_byte()).ok()?;
    let member = match callee.kind() {
        "identifier" => false,
        "member_expression" => true,
        _ => return None,
    };
    let (module, name, import_span) = imports.callee_import(span, member)?;
    super::factory_profile::matches(module, name, role).then_some((name, import_span))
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
