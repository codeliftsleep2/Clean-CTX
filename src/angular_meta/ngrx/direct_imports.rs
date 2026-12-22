//! File-local evidence for bounded direct-relative object-dispatch imports.

use super::{DispatchSite, NgRxShape};
use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_value_import_binding::ValueImportIndex;
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};

pub(crate) const REFINEMENT_LAYER: &str = "ngrx-direct-import-refinement";

pub(crate) fn candidates(
    source_id: &str,
    source: &str,
    shape: &NgRxShape,
    tree: Option<&tree_sitter::Tree>,
    shared: Option<&ValueImportIndex<'_, '_>>,
) -> Vec<SemanticEdge> {
    if !shape.dispatch_sites.iter().any(|site| site.object_literal) {
        return Vec::new();
    }
    let fallback = if tree.is_none() {
        crate::compression::language::safe_typescript_language().and_then(|language| {
            let mut parser = tree_sitter::Parser::new();
            parser.set_language(&language).ok()?;
            parser.parse(source, None)
        })
    } else {
        None
    };
    let Some(root) = tree.or(fallback.as_ref()).map(tree_sitter::Tree::root_node) else {
        return Vec::new();
    };
    let local;
    let imports = if let Some(imports) = shared.filter(|index| index.matches_owner(source_id, source, root)) {
        imports
    } else {
        local = ValueImportIndex::new(source_id, source, root);
        &local
    };
    shape
        .dispatch_sites
        .iter()
        .filter(|site| site.object_literal)
        .filter_map(|site| candidate(imports, source, shape, site))
        .collect()
}

fn candidate(
    imports: &ValueImportIndex<'_, '_>,
    source: &str,
    shape: &NgRxShape,
    site: &DispatchSite,
) -> Option<SemanticEdge> {
    let reference_span = reference_span(source, site)?;
    let binding = imports.bind_named(reference_span, true, false)?;
    if binding.local_name != site.action_name {
        return None;
    }
    let subject = shape.component_name.as_ref().map_or_else(
        || EntityRef::new("angular", "DispatchSite", "store"),
        |owner| EntityRef::new("angular", "Component", owner),
    );
    let mut object = EntityRef::new("ngrx", "Action", &site.action_name);
    // The WorkspaceIndex intercepts this carrier before query visibility.
    object.file = Some(binding.module_specifier);
    Some(SemanticEdge {
        relation: SemanticRelation::Dispatches,
        subject,
        object,
        layer: REFINEMENT_LAYER,
        call_evidence: None,
    })
}

fn reference_span(source: &str, site: &DispatchSite) -> Option<SourceSpan> {
    let tail = source.get(site.call_start..)?;
    let type_at = tail.find("type")?;
    let after_type = tail.get(type_at + 4..)?;
    let colon = after_type.find(':')?;
    let value = after_type.get(colon + 1..)?;
    let leading = value.len() - value.trim_start().len();
    let start = site.call_start + type_at + 4 + colon + 1 + leading;
    let end = start.checked_add(site.action_name.len())?;
    if source.get(start..end) != Some(site.action_name.as_str()) {
        return None;
    }
    SourceSpan::new(start, end).ok()
}
