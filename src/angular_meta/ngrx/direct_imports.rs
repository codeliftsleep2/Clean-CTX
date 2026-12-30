//! File-local evidence for bounded direct-relative object-dispatch imports.

use super::{DispatchSite, NgRxShape, factory_profile::Profile};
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
    profile: &Profile,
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
        .filter_map(|site| candidate(imports, source, root, shape, site, profile))
        .collect()
}

fn candidate(
    imports: &ValueImportIndex<'_, '_>,
    source: &str,
    root: tree_sitter::Node<'_>,
    shape: &NgRxShape,
    site: &DispatchSite,
    profile: &Profile,
) -> Option<SemanticEdge> {
    let reference_span = reference_span(source, root, site, profile)?;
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

fn reference_span(
    source: &str,
    root: tree_sitter::Node<'_>,
    site: &DispatchSite,
    profile: &Profile,
) -> Option<SourceSpan> {
    let start = site.call_start;
    let mut node = root.named_descendant_for_byte_range(start, start.checked_add(1)?)?;
    while node.start_byte() == start {
        if node.kind() == "call_expression" {
            let callee = node.child_by_field_name("function")?;
            if callee.kind() == "member_expression"
                && callee.child_by_field_name("property")?.utf8_text(source.as_bytes()).ok()?
                    == profile.dispatch_method()
            {
                let arguments = node.child_by_field_name("arguments")?;
                let mut cursor = arguments.walk();
                let object = arguments.named_children(&mut cursor)
                    .find(|child| child.kind() != "comment")
                    .filter(|child| child.kind() == "object")?;
                let value = dispatch_property(object, profile.legacy_action().discriminant, source.as_bytes())?;
                return (value.kind() == "identifier")
                    .then(|| SourceSpan::new(value.start_byte(), value.end_byte()).ok())
                    .flatten();
            }
        }
        node = node.parent()?;
    }
    None
}

pub(super) fn dispatch_property<'tree>(
    object: tree_sitter::Node<'tree>,
    name: &str,
    source: &[u8],
) -> Option<tree_sitter::Node<'tree>> {
    let mut cursor = object.walk();
    let mut selected = None;
    for property in object.named_children(&mut cursor).filter(|property| property.kind() != "comment") {
        let (key, value) = crate::meta_util::written_object_member(property)?;
        // A spread or computed key may supply a competing discriminant.
        if key.kind() == "computed_property_name" {
            return None;
        }
        if key.utf8_text(source).ok()?.trim_matches(['\'', '"']) == name {
            if selected.is_some() {
                return None;
            }
            selected = Some(value?);
        }
    }
    selected
}
