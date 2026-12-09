//! Written top-level pipe operators in supported template expressions.

use super::{
    ModernRegion, PipeOccurrence, SourceSpan, is_non_bindable_tag, markup_position,
    push_legacy_frames, simple_attribute_name,
};
use tree_sitter::Node;

pub(super) fn extract(
    source: &str,
    root: Node<'_>,
    modern: &[ModernRegion],
    interpolations: &[SourceSpan],
) -> Vec<PipeOccurrence> {
    let mut expressions = Vec::new();
    for span in interpolations {
        if markup_position(span.start_byte, modern, &[])
            && source
                .get(span.start_byte..span.end_byte)
                .is_some_and(|text| {
                    text.starts_with("{{") && text.ends_with("}}") && text.len() >= 4
                })
        {
            expressions.push(SourceSpan {
                start_byte: span.start_byte + 2,
                end_byte: span.end_byte - 2,
            });
        }
    }
    collect_property_expressions(source, root, modern, interpolations, &mut expressions);
    expressions.sort_by_key(|span| span.start_byte);
    let mut result = Vec::new();
    for span in expressions {
        let Some(expression) = source.get(span.start_byte..span.end_byte) else {
            continue;
        };
        let Some(names) = pipe_names(expression) else {
            continue;
        };
        if names.is_empty() {
            continue;
        }
        let mut owners = Vec::new();
        let mut current =
            root.named_descendant_for_byte_range(span.start_byte, span.start_byte + 1);
        while let Some(node) = current {
            if node.kind() == "element"
                && let Some(tag) = node.named_child(0).filter(|tag| tag.kind() == "start_tag")
            {
                owners.push((node, tag));
            }
            current = node.parent();
        }
        if owners
            .iter()
            .any(|(_, tag)| is_non_bindable_tag(*tag, source))
        {
            continue;
        }
        let mut control_ancestry = Vec::new();
        for (element, tag) in owners.into_iter().rev() {
            push_legacy_frames(tag, element, source, &mut control_ancestry);
        }
        control_ancestry.extend(
            modern
                .iter()
                .filter(|region| {
                    span.start_byte >= region.body_start && span.end_byte <= region.body_end
                })
                .map(|region| region.frame.clone()),
        );
        control_ancestry.sort_by_key(|frame| {
            (
                frame.span.start_byte,
                std::cmp::Reverse(frame.span.end_byte),
            )
        });
        result.extend(names.into_iter().map(|(name, start)| PipeOccurrence {
            name: name.to_owned(),
            span: SourceSpan {
                start_byte: span.start_byte + start,
                end_byte: span.start_byte + start + name.len(),
            },
            control_ancestry: control_ancestry.clone(),
        }));
    }
    result
}

fn collect_property_expressions(
    source: &str,
    root: Node<'_>,
    modern: &[ModernRegion],
    interpolations: &[SourceSpan],
    expressions: &mut Vec<SourceSpan>,
) {
    if !source.contains('|') {
        return;
    }
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        let mut cursor = node.walk();
        if node.kind() != "attribute" {
            pending.extend(node.named_children(&mut cursor));
            continue;
        }
        let Some(tag) = node
            .parent()
            .filter(|tag| matches!(tag.kind(), "start_tag" | "self_closing_tag"))
        else {
            continue;
        };
        if !markup_position(tag.start_byte(), modern, interpolations)
            || is_non_bindable_tag(tag, source)
        {
            continue;
        }
        let mut parts = node.named_children(&mut cursor);
        let Some(name) = parts
            .find(|part| part.kind() == "attribute_name")
            .and_then(|name| name.utf8_text(source.as_bytes()).ok())
        else {
            continue;
        };
        let property = name
            .strip_prefix('[')
            .and_then(|name| name.strip_suffix(']'))
            .or_else(|| name.strip_prefix("bind-"));
        if !property.is_some_and(simple_attribute_name) {
            continue;
        }
        let Some(value) = parts.find(|node| node.kind() == "quoted_attribute_value") else {
            continue;
        };
        let Some(text) = value.utf8_text(source.as_bytes()).ok() else {
            continue;
        };
        let bytes = text.as_bytes();
        if bytes.len() < 2
            || !matches!(bytes[0], b'\'' | b'"')
            || bytes.first() != bytes.last()
            || !text.contains('|')
            || text.contains('&')
        {
            continue;
        }
        expressions.push(SourceSpan {
            start_byte: value.start_byte() + 1,
            end_byte: value.end_byte() - 1,
        });
    }
}

fn pipe_names(expression: &str) -> Option<Vec<(&str, usize)>> {
    let bytes = expression.as_bytes();
    let mut delimiters = Vec::new();
    let mut quote = None;
    let mut escaped = false;
    let mut operators = Vec::new();
    for (index, byte) in bytes.iter().copied().enumerate() {
        if let Some(active) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == active {
                quote = None;
            }
            continue;
        }
        match byte {
            b'\'' | b'"' | b'`' => quote = Some(byte),
            b'(' => delimiters.push(b')'),
            b'[' => delimiters.push(b']'),
            b'{' => delimiters.push(b'}'),
            b')' | b']' | b'}' => {
                if delimiters.pop() != Some(byte) {
                    return None;
                }
            }
            b'|' if delimiters.is_empty()
                && index.checked_sub(1).and_then(|at| bytes.get(at)) != Some(&b'|')
                && bytes.get(index + 1) != Some(&b'|') =>
            {
                operators.push(index)
            }
            _ => {}
        }
    }
    if quote.is_some() || !delimiters.is_empty() {
        return None;
    }
    let mut names = Vec::new();
    if operators
        .first()
        .is_some_and(|first| expression[..*first].trim().is_empty())
    {
        return None;
    }
    for (index, start) in operators.iter().enumerate() {
        let segment =
            &expression[start + 1..operators.get(index + 1).copied().unwrap_or(bytes.len())];
        let text = segment.trim_start();
        let length = text
            .bytes()
            .take_while(|&byte| byte.is_ascii_alphanumeric() || byte == b'_')
            .count();
        let name = &text[..length];
        if !name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) {
            return None;
        }
        let rest = text[length..].trim_start();
        if !rest.is_empty() && !rest.starts_with(':') {
            return None;
        }
        names.push((name, start + 1 + segment.len() - text.len()));
    }
    Some(names)
}
