//! Layer-agnostic parsing utilities shared across ALL meta-layers
//! (Angular, Spring, .NET).
//!
//! All scanners across the meta-layers MUST use these primitives instead of
//! hand-rolling their own string/depth awareness. This eliminates the defect
//! class where a fix in one layer is not propagated to duplicated logic in
//! another (Round-8 structural audit).
//!
//! This module is deliberately free of any Angular/Spring/.NET-specific
//! vocabulary so every meta-layer can depend on it without a layering
//! violation. `angular_meta::util` re-exports these for backward
//! compatibility with the Angular sub-layers.

mod class_source;
mod declaration;
mod lexical_regions;
#[cfg(test)]
mod scan_metrics;
mod scanner;

pub use class_source::{
    class_source_from_capture, find_class_source_start, find_decorator_inclusive_start,
};
pub use declaration::{extract_decl_name, extract_entity_type, extract_first_quoted};
pub use lexical_regions::LexicalRegions;
#[cfg(all(test, feature = "angular"))]
pub(crate) use lexical_regions::{construction_count, reset_construction_count};
#[cfg(test)]
pub(crate) use scan_metrics::{legacy_membership_call_count, reset_legacy_membership_call_count};
pub use scanner::{
    collect_call_body, consume_call_expression, extract_quoted_value, find_enclosing_brace,
    find_first_top_level, find_matching_brace, is_inside_comment_or_string, skip_string,
    skip_template, split_top_level,
};
pub(crate) use scanner::{borrow_call_expression, split_top_level_borrowed, split_top_level_slots};

/// Return a written object member's key and optional explicit value from an
/// existing syntax tree. Shorthand and methods still occupy a written key.
pub(crate) fn written_object_member(
    property: tree_sitter::Node<'_>,
) -> Option<(tree_sitter::Node<'_>, Option<tree_sitter::Node<'_>>)> {
    match property.kind() {
        "pair" => Some((
            property.child_by_field_name("key")?,
            property.child_by_field_name("value"),
        )),
        "shorthand_property_identifier" => Some((property, None)),
        "method_definition" => Some((property.child_by_field_name("name")?, None)),
        _ => None,
    }
}

/// Borrow the contents of a written operand enclosed by one complete delimiter pair.
pub(crate) fn exact_delimited_body(operand: &str, open: char) -> Option<&str> {
    let operand = operand.trim();
    if !operand.starts_with(open) {
        return None;
    }
    let close = find_matching_brace(operand, open)?;
    operand[close + 1..]
        .trim()
        .is_empty()
        .then(|| &operand[open.len_utf8()..close])
}

#[cfg(test)]
#[path = "tests/meta_util.rs"]
mod tests;
