//! Exact field declaration and shared written annotation ownership.
use super::Occurrence;
use std::collections::{HashMap, HashSet};

#[cfg(feature = "spring_boot")]
impl Occurrence {
    pub(super) fn qualified_display_type<'a>(
        &self,
        owner: &super::TypeOwner,
        syntax: &crate::ir::java_field_evidence::JavaFieldSyntax,
        source: &'a str,
    ) -> Option<&'a str> {
        let field = self.field_owner()?;
        if field.binary_type != owner.binary_type
            || syntax.annotation != (self.span.0..self.span.1)
            || syntax.owner != (owner.start..owner.end)
            || source.get(syntax.name.clone()) != Some(field.name.as_str())
            || syntax.field.start > field.start || field.end > syntax.field.end
            || field.start > syntax.declarator.start || syntax.declarator.end > field.end
        {
            return None;
        }
        let head = source.get(syntax.type_head.clone())?;
        let written_type = source.get(syntax.declared_type.clone())?;
        crate::semantic_intelligence::catalog::java_descriptor::field_display_matches(
            field.descriptor.as_deref()?, head, syntax.array_rank,
        ).then_some(written_type)
    }
}

pub(super) fn consistent_field_owners(occurrences: &[Occurrence], shared: bool) -> bool {
    let mut by_span = HashMap::new();
    let mut by_identity = HashMap::new();
    let mut annotations = HashMap::new();
    let mut attributed_fields = HashSet::new();
    for occurrence in occurrences {
        if shared
            && let Some(first) = annotations.insert(occurrence.span.0, occurrence)
            && !same_shared_annotation(first, occurrence)
        {
            return false;
        }
        let Some(field) = occurrence.field_owner() else { continue };
        let span = (field.start, field.end);
        let identity = (field.binary_type.as_str(), field.name.as_str());
        if (shared && !attributed_fields.insert((occurrence.span.0, identity)))
            || *by_identity.entry(identity).or_insert(field) != field
        {
            return false;
        }
        if let Some(prior) = by_span.insert(span, field)
            && prior != field
            && (!shared || prior.binary_type != field.binary_type)
        {
            return false;
        }
    }
    true
}

fn same_shared_annotation(first: &Occurrence, next: &Occurrence) -> bool {
    first.span == next.span
        && first.name == next.name
        && first.archive == next.archive
        && first.class_digest == next.class_digest
        && first.members == next.members
        && first.field_owner().zip(next.field_owner()).is_some_and(|(left, right)| {
            left.binary_type == right.binary_type && left.name != right.name
        })
}
