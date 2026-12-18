//! Field-level Spring annotation parsing.

use super::{AnnotationKind, next_written_annotation};
use crate::meta_util::consume_call_expression;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AnnotatedField<'a> {
    pub(crate) name: &'a str,
    pub(crate) type_name: &'a str,
    pub(crate) kind: AnnotationKind,
}

pub(crate) fn collect_field_annotations(body: &str) -> Vec<AnnotatedField<'_>> {
    let mut fields = Vec::new();
    let bytes = body.as_bytes();
    let mut cursor = 0;

    while let Some(kind) = next_written_annotation(body, &mut cursor) {
        if !matches!(kind, AnnotationKind::Autowired | AnnotationKind::Value) {
            continue;
        }

        cursor = skip_whitespace(bytes, cursor);
        if cursor < bytes.len() && bytes[cursor] == b'(' {
            if let Some((consumed, _)) = consume_call_expression(body, cursor) {
                cursor += consumed;
            } else {
                continue;
            }
        }
        cursor = skip_whitespace(bytes, cursor);

        let declaration_start = cursor;
        while cursor < bytes.len() && !matches!(bytes[cursor], b';' | b'=' | b'\n' | b'\r') {
            cursor += 1;
        }
        let mut tokens = body[declaration_start..cursor].split_whitespace().rev();
        let (Some(name), Some(type_name)) = (tokens.next(), tokens.next()) else {
            continue;
        };
        let name = name.trim_end_matches("[]");
        if !name.is_empty() {
            fields.push(AnnotatedField {
                name,
                type_name,
                kind,
            });
        }
    }

    fields
}

fn skip_whitespace(bytes: &[u8], mut cursor: usize) -> usize {
    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    cursor
}
