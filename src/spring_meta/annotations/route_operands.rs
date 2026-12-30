//! Written Java annotation operands. Native annotation authority is independent.
use super::{written_route_operands, RequestMappingMapping};
use crate::{
    layers::meta::http::{EndpointRecipe, Method, is_path_member, select_path_alias},
    meta_util::{exact_delimited_body, split_top_level_borrowed},
    semantic_intelligence::WrittenProperty,
};
use std::collections::BTreeMap;

#[cfg(test)]
#[path = "../../tests/spring_meta/route_operands.rs"]
mod tests;

pub(super) fn path_members(endpoint: Option<&EndpointRecipe>) -> &[String] {
    endpoint.map_or_else(
        || written_route_operands().path.as_slice(),
        |recipe| recipe.path_members.as_slice(),
    )
}

pub(super) fn accepts_shorthand(members: &[String]) -> bool {
    // Java's shorthand annotation operand binds to the member named `value`.
    is_path_member(members, "value")
}

/// A named or array-valued Java annotation has a different syntax from the
/// historical written object carrier. Return None for the latter.
pub(super) fn java_mappings(arguments: &str, fixed: Option<Method>, endpoint: Option<&EndpointRecipe>) -> Option<Vec<RequestMappingMapping>> {
    let arguments = arguments.trim();
    let recipe = written_route_operands();
    let aliases = path_members(endpoint);
    let allow_equal_aliases = endpoint.map_or(recipe.allow_equal_path_aliases, |recipe| recipe.allow_equal_path_aliases);
    let mut paths = BTreeMap::new();
    let mut methods = WrittenProperty::default();
    let mut named = false;
    let mut malformed = false;
    for part in split_top_level_borrowed(arguments, ',') {
        let operands = split_top_level_borrowed(part, '=');
        named |= operands.len() > 1;
        let [key, value] = operands.as_slice() else {
            malformed = true;
            continue;
        };
        if is_path_member(aliases, key.trim()) {
            paths.entry(key.trim()).or_insert_with(WrittenProperty::default)
                .record(values(value, literal));
        } else if fixed.is_none() && key.trim() == recipe.method {
            methods.record(values(value, |operand| {
                Method::from_token(operand.trim().strip_prefix(recipe.method_prefix.as_str())?)
            }));
        }
    }
    if !named {
        if !arguments.starts_with('{') {
            return None;
        }
        let paths = literal_array(arguments);
        if paths.is_none() && arguments.contains(':') {
            return None;
        }
        if !accepts_shorthand(aliases) {
            return Some(Vec::new());
        }
        return Some(paths.map_or_else(Vec::new, |paths| mappings(paths, fixed.into_iter().collect())));
    }
    if malformed {
        return Some(Vec::new());
    }
    // Keep unavailable or repeated occurrences in the stream so that a
    // different valid alias cannot hide them.
    let candidates = paths.into_values().map(WrittenProperty::unique);
    let selected = select_path_alias(candidates, allow_equal_aliases, |left, right| {
        left.is_some() && left == right
    });
    let Ok(Some(paths)) = selected else { return Some(Vec::new()) };
    let methods = if let Some(method) = fixed {
        vec![method]
    } else if let Some(methods) = methods.unique() {
        methods
    } else {
        Vec::new()
    };
    Some(mappings(paths, methods))
}

fn values<'a, T>(operand: &'a str, select: impl Fn(&'a str) -> Option<T>) -> Option<Vec<T>> {
    let operand = operand.trim();
    if operand.starts_with('{') {
        let body = exact_delimited_body(operand, '{')?;
        return split_top_level_borrowed(body, ',').into_iter().map(select).collect();
    }
    Some(vec![select(operand)?])
}

fn literal_array(operand: &str) -> Option<Vec<&str>> {
    if !operand.starts_with('{') {
        return None;
    }
    values(operand, literal)
}

fn literal(operand: &str) -> Option<&str> {
    let text = operand.trim();
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    // Escape decoding remains the compiler-backed adapter's responsibility.
    (!inner.contains(['"', '\\', '\n', '\r'])).then_some(inner)
}

fn mappings(paths: Vec<&str>, methods: Vec<Method>) -> Vec<RequestMappingMapping> {
    paths.into_iter().flat_map(|path| {
        if methods.is_empty() {
            vec![RequestMappingMapping { method: None, path: path.to_owned() }]
        } else {
            methods.iter().map(|method| RequestMappingMapping {
                method: Some(method.as_str().to_owned()),
                path: path.to_owned(),
            }).collect()
        }
    }).collect()
}
