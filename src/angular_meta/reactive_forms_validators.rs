//! Conservative validator extraction for Angular Reactive Forms.

use super::{is_identifier, profile::Profile};
use crate::{
    meta_util::{borrow_call_expression, exact_delimited_body, split_top_level_borrowed, split_top_level_slots, written_object_member},
    semantic_intelligence::WrittenProperty,
};

pub(super) fn validators_from_value(value: &str, profile: &Profile) -> Vec<String> {
    exact_delimited_body(value, '[').map_or_else(Vec::new, |body| validators_from_control_body(body, profile))
}

pub(super) fn validators_from_control_body(body: &str, profile: &Profile) -> Vec<String> {
    collect_validator_list(
        split_top_level_slots(body, ',')
            .into_iter()
            .take_while(|operand| !operand.trim_start().starts_with("..."))
            .skip(profile.validator_argument_start),
        profile,
    )
}

fn collect_validator_list<'a>(expressions: impl Iterator<Item = &'a str>, profile: &Profile) -> Vec<String> {
    let mut validators = Vec::new();
    for expression in expressions {
        collect_validator_expression(expression, &mut validators, profile);
    }
    validators
}

/// Walk already captured structured validator operands. Only leaf expressions
/// use the written marker interpretation shared with compatibility recovery.
pub(super) fn collect_native_validators<'tree>(
    source: &str,
    expressions: impl Iterator<Item = tree_sitter::Node<'tree>>,
    profile: &Profile,
) -> Vec<String> {
    let mut validators = Vec::new();
    for expression in expressions {
        collect_native_expression(source, expression, &mut validators, profile);
    }
    validators
}

fn collect_native_expression(source: &str, expression: tree_sitter::Node<'_>, validators: &mut Vec<String>, profile: &Profile) {
    #[cfg(test)]
    if matches!(expression.kind(), "object" | "array") {
        crate::work_observations_af_perf_002::update(|counts| counts.reactive_native_validator_structures += 1);
    }
    match expression.kind() {
        "object" => {
            let mut selected = WrittenProperty::default();
            for property in expression.named_children(&mut expression.walk()) {
                if property.kind() == "spread_element" {
                    return;
                }
                let Some((key, value)) = written_object_member(property) else { continue };
                if key.kind() == "computed_property_name" {
                    return;
                }
                if source.get(key.byte_range()).is_some_and(|key| validator_key(key) == profile.validator_property) {
                    selected.record(value);
                }
            }
            if let Some(value) = selected.unique() {
                collect_native_expression(source, value, validators, profile);
            }
        }
        "array" => {
            for item in expression.named_children(&mut expression.walk()).filter(|node| node.kind() != "comment") {
                collect_native_expression(source, item, validators, profile);
            }
        }
        _ => {
            if let Some(argument) = compose_argument(source, expression, profile) {
                collect_native_expression(source, argument, validators, profile);
                return;
            }
            if let Some(written) = source.get(expression.byte_range()) {
                collect_validator_expression(written, validators, profile);
            }
        }
    }
}

fn compose_argument<'tree>(source: &str, expression: tree_sitter::Node<'tree>, profile: &Profile) -> Option<tree_sitter::Node<'tree>> {
    if expression.kind() != "call_expression" {
        return None;
    }
    let callee = expression.child_by_field_name("function")?;
    let arguments = expression.child_by_field_name("arguments")?;
    if source.get(callee.byte_range())? != profile.compose_prefix.as_str()
        || !source.get(callee.end_byte()..arguments.start_byte())?.trim().is_empty()
        || expression.children(&mut expression.walk()).any(|node| matches!(node.kind(), "optional_chain" | "?."))
    {
        return None;
    }
    let mut cursor = arguments.walk();
    let argument = crate::semantic_intelligence::select_unique(
        arguments.named_children(&mut cursor).filter(|node| node.kind() != "comment"),
    ).ok()?;
    // Preserve the complete written single-operand policy, including trivia.
    let before = source.get(arguments.start_byte() + 1..argument.start_byte())?;
    let after = source.get(argument.end_byte()..arguments.end_byte().saturating_sub(1))?;
    (argument.kind() != "spread_element" && before.trim().is_empty() && after.trim().is_empty())
        .then_some(argument)
}

fn validator_key(key: &str) -> &str {
    let key = key.trim();
    key.strip_prefix('\'')
        .and_then(|value| value.strip_suffix('\''))
        .or_else(|| key.strip_prefix('"').and_then(|value| value.strip_suffix('"')))
        .unwrap_or(key)
}

fn collect_validator_expression(expression: &str, validators: &mut Vec<String>, profile: &Profile) {
    let trimmed = expression.trim();
    if trimmed.is_empty() {
        return;
    }
    #[cfg(test)]
    if trimmed.starts_with(['{', '[']) {
        crate::work_observations_af_perf_002::update(|counts| counts.reactive_written_validator_structures += 1);
    }
    if trimmed.starts_with('{') {
        let Some(body) = exact_delimited_body(trimmed, '{') else {
            return;
        };
        let mut selected = WrittenProperty::default();
        for property in split_top_level_borrowed(body, ',') {
            let property = property.trim();
            if property.starts_with("...") || property.starts_with('[') {
                return;
            }
            let (key, value) = property
                .split_once(':')
                .map_or((property, None), |(key, value)| (key, Some(value)));
            if validator_key(key) == profile.validator_property {
                selected.record(value);
            }
        }
        if let Some(value) = selected.unique() {
            collect_validator_expression(value, validators, profile);
        }
        return;
    }
    if trimmed.starts_with('[') {
        if let Some(body) = exact_delimited_body(trimmed, '[') {
            for item in split_top_level_borrowed(body, ',') {
                collect_validator_expression(item, validators, profile);
            }
        }
        return;
    }
    if let Some(compose) = trimmed
        .strip_prefix(profile.compose_prefix.as_str())
        .map(str::trim_start)
        && compose.starts_with('(')
    {
        if let Some((consumed, body)) = borrow_call_expression(compose, 0)
            && compose[consumed..].trim().is_empty()
        {
            collect_validator_expression(body, validators, profile);
        }
        return;
    }
    if let Some(rest) = trimmed.strip_prefix(profile.validator_prefix.as_str()) {
        let name: String = rest
            .chars()
            .take_while(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '$'))
            .collect();
        push_rule(validators, &name);
        return;
    }
    let callable = trimmed
        .split_once('(')
        .map(|(name, _)| name.trim())
        .unwrap_or(trimmed)
        .rsplit('.')
        .next()
        .unwrap_or(trimmed)
        .trim();
    if is_identifier(callable) && !matches!(callable, "null" | "undefined" | "true" | "false") {
        push_rule(validators, callable);
    }
}

fn push_rule(validators: &mut Vec<String>, rule: &str) {
    if !rule.is_empty() && !validators.iter().any(|existing| existing == rule) {
        validators.push(rule.to_string());
    }
}
