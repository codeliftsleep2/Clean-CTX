//! Conservative validator extraction for Angular Reactive Forms.

use super::{Candidate, ConstructionKind, is_identifier, profile::profile};
use crate::{
    angular_meta::util::find_matching_brace,
    meta_util::{borrow_call_expression, split_top_level_borrowed},
    semantic_intelligence::WrittenProperty,
};

pub(super) fn validators_from_value(value: &str, candidates: &[Candidate]) -> Vec<String> {
    let trimmed = value.trim();
    if trimmed.starts_with('[') {
        let Some(close) = find_matching_brace(trimmed, '[') else {
            return Vec::new();
        };
        return collect_validator_list(
            split_top_level_borrowed(&trimmed[1..close], ',')
                .into_iter()
                .skip(profile().validator_argument_start),
        );
    }
    let Some(control) = candidates
        .iter()
        .find(|candidate| candidate.kind == ConstructionKind::Control)
    else {
        return Vec::new();
    };
    let Some((_, body)) = borrow_call_expression(value, control.open_paren) else {
        return Vec::new();
    };
    validators_from_control_body(body)
}

pub(super) fn validators_from_control_body(body: &str) -> Vec<String> {
    collect_validator_list(
        split_top_level_borrowed(body, ',')
            .into_iter()
            .skip(profile().validator_argument_start),
    )
}

fn collect_validator_list<'a>(expressions: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut validators = Vec::new();
    for expression in expressions {
        collect_validator_expression(expression, &mut validators);
    }
    validators
}

fn collect_validator_expression(expression: &str, validators: &mut Vec<String>) {
    let trimmed = expression.trim();
    if trimmed.is_empty() {
        return;
    }
    if trimmed.starts_with('{') {
        let Some(close) = find_matching_brace(trimmed, '{') else {
            return;
        };
        if !trimmed[close + 1..].trim().is_empty() {
            return;
        }
        let mut selected = WrittenProperty::default();
        for property in split_top_level_borrowed(&trimmed[1..close], ',') {
            let property = property.trim();
            if property.starts_with("...") || property.starts_with('[') {
                return;
            }
            let (key, value) = property
                .split_once(':')
                .map_or((property, None), |(key, value)| (key, Some(value)));
            let key = key.trim();
            let key = key
                .strip_prefix('\'')
                .and_then(|value| value.strip_suffix('\''))
                .or_else(|| {
                    key.strip_prefix('"')
                        .and_then(|value| value.strip_suffix('"'))
                })
                .unwrap_or(key);
            if key == profile().validator_property {
                selected.record(value);
            }
        }
        if let Some(value) = selected.unique() {
            collect_validator_expression(value, validators);
        }
        return;
    }
    if trimmed.starts_with('[') {
        if let Some(close) = find_matching_brace(trimmed, '[') {
            for item in split_top_level_borrowed(&trimmed[1..close], ',') {
                collect_validator_expression(item, validators);
            }
        }
        return;
    }
    if let Some(compose) = trimmed
        .strip_prefix(profile().compose_prefix.as_str())
        .map(str::trim_start)
        && compose.starts_with('(')
    {
        if let Some((_, body)) = borrow_call_expression(compose, 0) {
            collect_validator_expression(body, validators);
        }
        return;
    }
    if let Some(rest) = trimmed.strip_prefix(profile().validator_prefix.as_str()) {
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
