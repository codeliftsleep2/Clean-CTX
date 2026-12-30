//! Shared qualified field selection for native and written Formly shapes.
use super::{
    FormlyField, is_identifier,
    profile::{Profile, Role},
};
use crate::{
    meta_util::{exact_delimited_body, split_top_level_borrowed},
    semantic_intelligence::WrittenProperty,
};
use std::collections::BTreeMap;

pub(super) fn parse_field_array(array: &str, profile: &Profile) -> Vec<FormlyField> {
    split_top_level_borrowed(array, ',')
        .into_iter()
        .filter_map(|object| parse_field_object(object, profile))
        .collect()
}

enum ShapeValue<'source, 'tree> {
    Written(&'source str),
    Native(tree_sitter::Node<'tree>, &'source str),
}

impl ShapeValue<'_, '_> {
    fn text(&self) -> Option<&str> {
        match self {
            Self::Written(value) => Some(value),
            Self::Native(node, source) => source.get(node.byte_range()),
        }
    }

    fn children(self, profile: &Profile) -> Vec<FormlyField> {
        match self {
            Self::Native(node, source) if node.kind() == "array" => {
                native_field_array(node, source, profile)
            }
            Self::Written(value) => parse_array_value(value, profile),
            _ => Vec::new(),
        }
    }

    fn expressions(self, profile: &Profile) -> Vec<String> {
        match self {
            Self::Native(node, source) if node.kind() == "object" => {
                let mut selected = ExpressionTargets::default();
                let qualified = crate::meta_util::visit_static_object_members(node, |position, key, _| {
                    if let Some(target) = source.get(key.byte_range()).and_then(static_property_name) {
                        selected.record(profile, target, position);
                    }
                });
                qualified.map_or_else(Vec::new, |()| selected.into_ordered())
            }
            Self::Written(value) => expression_targets(value, profile),
            _ => Vec::new(),
        }
    }
}

type SelectedProperties<'source, 'tree> =
    BTreeMap<Role, WrittenProperty<(usize, ShapeValue<'source, 'tree>)>>;

pub(super) fn native_field_array(array: tree_sitter::Node<'_>, source: &str, profile: &Profile) -> Vec<FormlyField> {
    array
        .named_children(&mut array.walk())
        .filter(|child| child.kind() == "object")
        .filter_map(|object| {
            let mut selected = SelectedProperties::new();
            crate::meta_util::visit_static_object_members(object, |position, key, value| {
                if let Some(role) = source.get(key.byte_range())
                    .and_then(static_property_name)
                    .and_then(|name| profile.property(&name))
                {
                    let value = value.map(|value| (position, ShapeValue::Native(value, source)));
                    selected.entry(role).or_default().record(value);
                }
            })?;
            materialize_field(selected, profile)
        })
        .collect()
}

fn parse_field_object(object: &str, profile: &Profile) -> Option<FormlyField> {
    let mut selected = SelectedProperties::new();
    crate::meta_util::visit_written_object_members(object, |position, name, value| {
        if let Some(role) = static_property_name(name).and_then(|name| profile.property(&name)) {
            selected.entry(role).or_default()
                .record(value.map(|value| (position, ShapeValue::Written(value))));
        }
    })?;
    materialize_field(selected, profile)
}

fn materialize_field(mut selected: SelectedProperties<'_, '_>, profile: &Profile) -> Option<FormlyField> {
    // The required key qualifies independently of every optional operand.
    let mut take = |role| selected.remove(&role).and_then(WrittenProperty::unique);
    let key = take(Role::Key).and_then(|(_, value)| value.text().and_then(static_literal))?;
    let field_type = take(Role::Type).and_then(|(_, value)| value.text().and_then(static_literal));
    let children = take(Role::Children).map_or_else(Vec::new, |(_, value)| value.children(profile));
    let mut expression_slots = Vec::new();
    if let Some((position, _)) = take(Role::Presence) {
        expression_slots.push((position, vec![profile.presence.to_owned()]));
    }
    if let Some((position, value)) = take(Role::Expressions) {
        expression_slots.push((position, value.expressions(profile)));
    }
    expression_slots.sort_by_key(|(position, _)| *position);
    let expressions = expression_slots
        .into_iter()
        .flat_map(|(_, targets)| targets)
        .collect();

    // A dynamic or absent key has no stable identity. Omitting that entry
    // keeps Low's count aligned with the population Medium can expose.
    Some(FormlyField {
        key: Some(key),
        field_type,
        children,
        expressions,
    })
}

fn parse_array_value(value: &str, profile: &Profile) -> Vec<FormlyField> {
    exact_delimited_body(value, '[').map_or_else(Vec::new, |body| parse_field_array(body, profile))
}

fn expression_targets(value: &str, profile: &Profile) -> Vec<String> {
    let mut selected = ExpressionTargets::default();
    let qualified = crate::meta_util::visit_written_object_members(value, |position, key, _| {
        if let Some(target) = static_property_name(key) {
            selected.record(profile, target, position);
        }
    });
    qualified.map_or_else(Vec::new, |()| selected.into_ordered())
}

#[derive(Default)]
struct ExpressionTargets(BTreeMap<String, WrittenProperty<usize>>);

impl ExpressionTargets {
    fn record(&mut self, profile: &Profile, target: String, position: usize) {
        if profile.expression_target(&target) {
            self.0.entry(target).or_default().record(Some(position));
        }
    }

    fn into_ordered(self) -> Vec<String> {
        let mut targets: Vec<_> = self.0.into_iter()
            .filter_map(|(target, occurrence)| Some((occurrence.unique()?, target)))
            .collect();
        targets.sort_by_key(|(position, _)| *position);
        targets.into_iter().map(|(_, target)| target).collect()
    }
}

fn static_property_name(raw: &str) -> Option<String> {
    static_literal(raw).or_else(|| {
        let value = raw.trim();
        is_identifier(value).then(|| value.to_string())
    })
}

fn static_literal(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.len() < 2 {
        return None;
    }
    let delimiter = value.as_bytes()[0];
    if !matches!(delimiter, b'\'' | b'"' | b'`') || value.as_bytes().last() != Some(&delimiter) {
        return None;
    }
    let mut escaped = false;
    for (index, byte) in value.as_bytes()[1..].iter().enumerate() {
        if escaped {
            escaped = false;
        } else if *byte == b'\\' {
            escaped = true;
        } else if *byte == delimiter && index + 2 != value.len() {
            return None;
        }
    }
    let inner = &value[1..value.len() - 1];
    if inner.is_empty() || delimiter == b'`' && inner.contains("${") {
        return None;
    }
    Some(inner.to_string())
}
