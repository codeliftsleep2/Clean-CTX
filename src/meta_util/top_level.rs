//! Borrowed delimiter selection over balanced written operands.

use super::scanner::{skip_string, skip_template};

/// Split into trimmed, non-empty top-level segments, respecting strings and nested groups.
pub fn split_top_level(text: &str, delim: char) -> Vec<String> {
    let parts = split_top_level_borrowed(text, delim);
    parts.into_iter().map(str::to_owned).collect()
}

pub(crate) fn split_top_level_borrowed(text: &str, delim: char) -> Vec<&str> {
    split_top_level_impl(text, delim, false)
}
/// Retain interior empty segments for positional selection.
pub(crate) fn split_top_level_slots(text: &str, delim: char) -> Vec<&str> {
    split_top_level_impl(text, delim, true)
}

fn split_top_level_impl(text: &str, delim: char, retain_empty: bool) -> Vec<&str> {
    let mut segments = Vec::new();
    let mut start = 0usize;
    let mut chars = text.char_indices().peekable();
    while let Some(index) = next_top_level_separator(&mut chars, delim) {
        let segment = text[start..index].trim();
        if retain_empty || !segment.is_empty() {
            segments.push(segment);
        }
        start = index + delim.len_utf8();
    }
    let tail = text[start..].trim();
    if !tail.is_empty() {
        segments.push(tail);
    }
    segments
}

pub(crate) fn split_once_top_level(text: &str, delim: char) -> Option<(&str, &str)> {
    let index = next_top_level_separator(&mut text.char_indices().peekable(), delim)?;
    Some((text[..index].trim(), text[index + delim.len_utf8()..].trim()))
}

fn next_top_level_separator(
    chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>,
    delim: char,
) -> Option<usize> {
    let mut depth = 0usize;
    while let Some((index, ch)) = chars.next() {
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            '\'' | '"' => skip_string(chars, index, ch),
            '`' => skip_template(chars, index),
            ch if ch == delim && depth == 0 => return Some(index),
            _ => {}
        }
    }
    None
}
