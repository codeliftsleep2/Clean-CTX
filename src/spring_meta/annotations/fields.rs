//! Field-level Spring annotation parsing.

use super::{AnnotationKind, JvmRoleRecipe, classify_annotation, next_written_annotation};
use crate::meta_util::borrow_call_expression;

pub(crate) struct AutowiredField<'a> {
    pub(crate) name: &'a str,
    pub(crate) type_name: &'a str,
    pub(crate) recipe: JvmRoleRecipe,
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

    while let Some(annotation) = next_written_annotation(body, &mut cursor) {
        let (recipe, _) = classify_annotation(annotation);
        let role @ (AnnotationKind::Autowired | AnnotationKind::Value) = recipe.role
        else {
            continue;
        };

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
        if let Some((name, type_name)) = written_field_head(&body[declaration_start..cursor]) {
            if role == AnnotationKind::Autowired {
                fields.autowired.push(AutowiredField { name, type_name, recipe });
            } else {
                fields.values.push(name);
            }
        }
    }

    fields
}

/// Compatibility presentation selection, independent of native type identity.
fn written_field_head(head: &str) -> Option<(&str, &str)> {
    let mut tokens = head.split_whitespace().rev();
    let name = tokens.next()?.trim_end_matches("[]");
    let type_name = tokens.next()?;
    (!name.is_empty()).then_some((name, type_name))
}

fn skip_whitespace(bytes: &[u8], mut cursor: usize) -> usize {
    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    cursor
}

/// Observe written fields from the ordinary Java capture. Compiler identity
/// and runtime injection binding are separate evidence.
#[cfg(feature = "spring_boot")]
struct CapturedField<'a> {
    role: AnnotationKind,
    owner: &'a str,
    name: &'a str,
    type_name: &'a str,
    owner_span: std::ops::Range<usize>,
    declarator_span: std::ops::Range<usize>,
    annotation_span: std::ops::Range<usize>,
}

#[cfg(feature = "spring_boot")]
fn visit_captured_fields<'a>(
    source: &'a str,
    fields: &[crate::ir::java_field_evidence::JavaFieldSyntax],
    mut visit: impl FnMut(CapturedField<'a>),
) {
    for group in fields.chunk_by(|left, right| left.declarator == right.declarator) {
        let mut roles = [
            crate::semantic_intelligence::WrittenProperty::default(),
            crate::semantic_intelligence::WrittenProperty::default(),
        ];
        for field in group {
            let Some(name) = source.get(field.annotation_name.clone()) else { continue };
            let slot = match classify_annotation(name).0.role {
                AnnotationKind::Autowired => &mut roles[0],
                AnnotationKind::Value => &mut roles[1],
                _ => continue,
            };
            slot.record(Some(field));
        }
        for (role, selected) in [AnnotationKind::Autowired, AnnotationKind::Value].into_iter()
            .zip(roles.map(crate::semantic_intelligence::WrittenProperty::unique))
        {
            let Some(field) = selected else { continue };
            let (Some(owner), Some(name), Some(type_name)) = (
                source.get(field.owner_name.clone()),
                source.get(field.name.clone()),
                source.get(field.declared_type.clone()),
            ) else { continue };
            visit(CapturedField {
                role, owner, name, type_name,
                owner_span: field.owner.clone(), declarator_span: field.declarator.clone(),
                annotation_span: field.annotation.clone(),
            });
        }
    }
}
#[cfg(all(test, feature = "spring_boot"))]
#[path = "../../tests/spring_meta/field_evidence.rs"]
mod tests;

#[cfg(feature = "spring_boot")]
pub(crate) fn trace_captured_fields(
    file: &str,
    source: &str,
    fields: &[crate::ir::java_field_evidence::JavaFieldSyntax],
    captures: &[crate::compression::capture_pipeline::CapturedNode],
) {
    if tracing::enabled!(target: "clean_ctx::semantic_spring_fields", tracing::Level::TRACE) {
        let mut by_class = std::collections::HashMap::<_, Vec<_>>::new();
        visit_captured_fields(source, fields, |field| {
            tracing::trace!(target: "clean_ctx::semantic_spring_fields",
                file, role = ?field.role, owner = field.owner, name = field.name, ty = field.type_name,
                owner_span = ?field.owner_span, declarator_span = ?field.declarator_span,
                annotation_span = ?field.annotation_span, "Parser-owned Spring field operands");
            by_class.entry(field.owner_span.clone()).or_default().push(field);
        });
        for class in captures.iter().filter(|capture| capture.name == "class.root") {
            let span = class.start_byte..class.end_byte;
            let Some(raw) = source.get(span.clone()) else { continue };
            let observed = by_class.remove(&span).unwrap_or_default();
            let written = written_field_baseline(raw);
            if observed.is_empty() && written.autowired.is_empty() && written.values.is_empty() {
                continue;
            }
            let (autowired_equal, values_equal) = compare_field_operands(&written, &observed);
            tracing::trace!(target: "clean_ctx::semantic_spring_fields", file,
                owner_span = ?span, autowired_equal, values_equal,
                "Compared parser and compatibility Spring field operands");
        }
    }
}

#[cfg(feature = "spring_boot")]
fn written_field_baseline(class: &str) -> FieldAnnotations<'_> {
    super::capture::written_class_body(class).map_or_else(FieldAnnotations::default, collect_field_annotations)
}

#[cfg(feature = "spring_boot")]
fn compare_field_operands(written: &FieldAnnotations<'_>, observed: &[CapturedField<'_>]) -> (bool, bool) {
    let autowired_equal = observed.iter().filter(|field| field.role == AnnotationKind::Autowired)
        .map(|field| (field.name, field.type_name))
        .eq(written.autowired.iter().map(|field| (field.name, field.type_name)));
    let values_equal = observed.iter().filter(|field| field.role == AnnotationKind::Value)
        .map(|field| field.name).eq(written.values.iter().copied());
    (autowired_equal, values_equal)
}
