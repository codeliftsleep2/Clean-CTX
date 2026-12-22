//! Operand selection for the existing written compatibility grammar.

/// Select a class name in the historical modifier precedence order.
pub(super) fn class_name(source: &str) -> Option<&str> {
    [
        "public class ",
        "internal class ",
        "private class ",
        "protected class ",
        "class ",
    ]
    .into_iter()
    .find_map(|pattern| {
        let (_, rest) = source.split_once(pattern)?;
        let end = rest
            .find(|c: char| c == ':' || c == '<' || c.is_whitespace() || c == '{')
            .unwrap_or(rest.len());
        let name = rest[..end].trim();
        (!name.is_empty()).then_some(name)
    })
}

/// Select a written type list and its trailing source. The first closing angle
/// bracket is the compatibility boundary. Native generic binding belongs to
/// the C# resolver.
pub(super) fn type_lists<'a>(
    source: &'a str,
    prefix: &'static str,
) -> impl Iterator<Item = (&'a str, &'a str)> {
    source
        .match_indices(prefix)
        .filter_map(move |(start, _)| type_list_tail(&source[start + prefix.len()..]))
}

pub(super) fn type_lists_for_prefixes<'a>(
    source: &'a str,
    prefixes: &'a [String],
) -> impl Iterator<Item = (&'a str, &'a str)> {
    source.match_indices('<').filter_map(move |(start, _)| {
        let after_open = start + 1;
        if prefixes.iter().any(|prefix| source[..after_open].ends_with(prefix)) {
            type_list_tail(&source[after_open..])
        } else {
            None
        }
    })
}

pub(super) fn type_list_tail(source: &str) -> Option<(&str, &str)> {
    let (types, trailing) = source.split_once('>')?;
    Some((types.trim(), trailing))
}
