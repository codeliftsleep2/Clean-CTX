//! Field-level Spring annotation parsing.

use super::{AnnotationKind, next_written_annotation};
use crate::meta_util::borrow_call_expression;

pub(crate) struct AutowiredField<'a> {
    pub(crate) name: &'a str,
    pub(crate) type_name: &'a str,
}

#[derive(Default)]
pub(crate) struct FieldAnnotations<'a> {
    pub(crate) autowired: Vec<AutowiredField<'a>>,
    pub(crate) values: Vec<&'a str>,
}

pub(super) fn collect_field_annotations(body: &str) -> FieldAnnotations<'_> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| {
        counts.spring_field_annotation_scans += 1;
    });
    let mut fields = FieldAnnotations::default();
    let bytes = body.as_bytes();
    let mut cursor = 0;

    while let Some(recipe) = next_written_annotation(body, &mut cursor) {
        let kind = recipe.role;
        if !matches!(kind, AnnotationKind::Autowired | AnnotationKind::Value) {
            continue;
        }

        cursor = skip_whitespace(bytes, cursor);
        if cursor < bytes.len() && bytes[cursor] == b'(' {
            if let Some((consumed, _)) = borrow_call_expression(body, cursor) {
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
            match kind {
                AnnotationKind::Autowired => {
                    fields.autowired.push(AutowiredField { name, type_name });
                }
                AnnotationKind::Value => fields.values.push(name),
                _ => unreachable!("field annotation was selected above"),
            }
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
