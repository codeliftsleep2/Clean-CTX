//! Shared qualified field selection for native and written Formly shapes.
use super::{
    FormlyField, is_identifier,
    profile::{Profile, Role},
};
use crate::{
    meta_util::{exact_delimited_body, split_top_level_borrowed},
    semantic_intelligence::WrittenProperty,
};
use std::{borrow::Cow, collections::BTreeMap};

pub(super) fn parse_field_array(array: &str, profile: &Profile) -> Vec<FormlyField> {
    split_top_level_borrowed(array, ',')
        .into_iter()
        .filter_map(|object| parse_field_object(object, profile))
        .collect()
}

enum ShapeValue<'source, 'tree> {
    Written(Cow<'source, str>),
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
            Self::Written(value) => parse_array_value(&value, profile),
            _ => Vec::new(),
        }
    }

    fn expressions(self, profile: &Profile) -> Vec<String> {
        match self {
            Self::Native(node, source) if node.kind() == "object" => unique_expression_targets(
                profile,
                node.named_children(&mut node.walk())
                    .filter_map(|property| {
                        let key = native_property_name(property)?;
                        static_property_name(source.get(key.byte_range())?)
                    }),
            ),
            Self::Written(value) => expression_targets(&value, profile),
            _ => Vec::new(),
        }
    }
}

type SelectedProperties<'source, 'tree> =
    BTreeMap<Role, WrittenProperty<(usize, ShapeValue<'source, 'tree>)>>;

fn native_property_name(property: tree_sitter::Node<'_>) -> Option<tree_sitter::Node<'_>> {
    match property.kind() {
        "pair" => property.child_by_field_name("key"),
        "shorthand_property_identifier" => Some(property),
        "method_definition" => property.child_by_field_name("name"),
        _ => None,
    }
}

pub(super) fn native_field_array(array: tree_sitter::Node<'_>, source: &str, profile: &Profile) -> Vec<FormlyField> {
    array
        .named_children(&mut array.walk())
        .filter(|child| child.kind() == "object")
        .filter_map(|object| {
            let mut selected = SelectedProperties::new();
            for (position, property) in object.named_children(&mut object.walk()).enumerate() {
                if property.kind() == "spread_element" {
                    return None;
                }
                let Some(key) = native_property_name(property) else {
                    continue;
                };
                if key.kind() == "computed_property_name" {
                    return None;
                }
                let Some(role) = source
                    .get(key.byte_range())
                    .and_then(static_property_name)
                    .and_then(|name| profile.property(&name))
                else {
                    continue;
                };
                let value = (property.kind() == "pair")
                    .then(|| property.child_by_field_name("value"))
                    .flatten()
                    .map(|value| (position, ShapeValue::Native(value, source)));
                selected.entry(role).or_default().record(value);
            }
            materialize_field(selected, profile)
        })
        .collect()
}

fn parse_field_object(object: &str, profile: &Profile) -> Option<FormlyField> {
    let body = exact_delimited_body(object, '{')?;

    let mut selected = SelectedProperties::new();
    for (position, property) in split_top_level_borrowed(body, ',')
        .into_iter()
        .enumerate()
    {
        if property.trim_start().starts_with("...") || property.trim_start().starts_with('[') {
            return None;
        }
        let parts = split_top_level_borrowed(property, ':');
        let Some(name) = parts.first().and_then(|name| static_property_name(name)) else {
            continue;
        };
        let Some(role) = profile.property(&name) else {
            continue;
        };
        let value = match parts.get(1..) {
            Some([value]) => Some(Cow::Borrowed(*value)),
            Some(values) if !values.is_empty() => Some(Cow::Owned(values.join(":"))),
            _ => None,
        };
        selected
            .entry(role)
            .or_default()
            .record(value.map(|value| (position, ShapeValue::Written(value))));
    }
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
    let Some(body) = exact_delimited_body(value, '{') else {
        return Vec::new();
    };
    unique_expression_targets(
        profile,
        split_top_level_borrowed(body, ',')
            .into_iter()
            .filter_map(|property| {
                let parts = split_top_level_borrowed(property, ':');
                static_property_name(parts.first()?)
            }),
    )
}

fn unique_expression_targets(profile: &Profile, targets: impl Iterator<Item = String>) -> Vec<String> {
    let mut selected = BTreeMap::<String, WrittenProperty<usize>>::new();
    for (position, target) in targets.enumerate() {
        if profile.expression_target(&target) {
            selected.entry(target).or_default().record(Some(position));
        }
    }
    let mut targets: Vec<_> = selected
        .into_iter()
        .filter_map(|(target, occurrence)| Some((occurrence.unique()?, target)))
        .collect();
    targets.sort_by_key(|(position, _)| *position);
    targets.into_iter().map(|(_, target)| target).collect()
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
