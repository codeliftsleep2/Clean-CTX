//! Field-level Spring annotation parsing.

use super::{
    AnnotationKind, JvmRoleRecipe, classify_annotation, next_code_annotation,
    skip_written_whitespace, take_annotation_arguments,
};
use crate::semantic_intelligence::WrittenProperty;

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

pub(super) fn collect_field_annotations<'a>(body: &'a str, is_non_code: impl Fn(usize) -> bool) -> FieldAnnotations<'a> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| {
        counts.spring_field_annotation_scans += 1;
    });
    let mut fields = FieldAnnotations::default();
    let bytes = body.as_bytes();
    let mut cursor = 0;

    let mut pending: Option<[WrittenProperty<JvmRoleRecipe>; 2]> = None;
    while let Some(annotation) = next_code_annotation(body, &mut cursor, &is_non_code) {
        let Some(_) = take_annotation_arguments(body, &mut cursor) else { break };
        let (recipe, _) = classify_annotation(annotation);
        if let Some(slot) = field_role_slot(recipe.role) {
            pending.get_or_insert_with(Default::default)[slot].record(Some(recipe));
        }
        if pending.is_none() {
            continue;
        }

        skip_written_whitespace(bytes, &mut cursor);
        let declaration_start = cursor;
        while let Some(&byte) = bytes.get(cursor) {
            if matches!(byte, b'@' | b';' | b'=' | b'(' | b'{' | b'}') && !is_non_code(cursor) {
                break;
            }
            cursor += 1;
        }
        match bytes.get(cursor) {
            Some(b'@') => continue,
            Some(b';' | b'=') => {
                if let Some((name, type_name)) = written_field_head(&body[declaration_start..cursor])
                    && let Some([autowired, value]) = pending.take()
                {
                    if let Some(recipe) = autowired.unique() {
                        fields.autowired.push(AutowiredField { name, type_name, recipe });
                    }
                    if value.unique().is_some() {
                        fields.values.push(name);
                    }
                }
            }
            _ => {}
        }
        pending = None;
    }

    fields
}

fn field_role_slot(role: AnnotationKind) -> Option<usize> {
    match role {
        AnnotationKind::Autowired => Some(0),
        AnnotationKind::Value => Some(1),
        _ => None,
    }
}

/// Compatibility presentation selection, independent of native type identity.
fn written_field_head(head: &str) -> Option<(&str, &str)> {
    let mut tokens = head.split_whitespace().rev();
    let name = tokens.next()?.trim_end_matches("[]");
    let type_name = tokens.next()?;
    (!name.is_empty()).then_some((name, type_name))
}

/// Observe written fields from the ordinary Java capture. Compiler identity
/// and runtime injection binding are separate evidence.
#[cfg(feature = "spring_boot")]
struct CapturedField<'a> {
    recipe: JvmRoleRecipe,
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
        let mut roles = [WrittenProperty::default(), WrittenProperty::default()];
        for field in group {
            let Some(name) = source.get(field.annotation_name.clone()) else { continue };
            let (recipe, _) = classify_annotation(name);
            if let Some(slot) = field_role_slot(recipe.role) {
                roles[slot].record(Some((field, recipe)));
            }
        }
        for (field, recipe) in roles.into_iter().filter_map(WrittenProperty::unique) {
            let (Some(owner), Some(name), Some(type_name)) = (
                source.get(field.owner_name.clone()),
                source.get(field.name.clone()),
                source.get(field.declared_type.clone()),
            ) else { continue };
            visit(CapturedField {
                recipe, owner, name, type_name,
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
pub(crate) struct FieldParity<'a> {
    file: &'a str,
    sites: Vec<Option<std::ops::Range<usize>>>,
    by_class: std::collections::HashMap<std::ops::Range<usize>, Vec<CapturedField<'a>>>,
}

#[cfg(feature = "spring_boot")]
impl<'a> FieldParity<'a> {
    pub(crate) fn new(
        file: &'a str,
        source: &'a str,
        fields: &[crate::ir::java_field_evidence::JavaFieldSyntax],
        captures: impl Iterator<Item = &'a crate::compression::capture_pipeline::CapturedNode>,
    ) -> Self {
        let mut by_class = std::collections::HashMap::<_, Vec<_>>::new();
        visit_captured_fields(source, fields, |field| {
            tracing::trace!(target: "clean_ctx::semantic_spring_fields",
                file, recipe = ?field.recipe, owner = field.owner, name = field.name, ty = field.type_name,
                owner_span = ?field.owner_span, declarator_span = ?field.declarator_span,
                annotation_span = ?field.annotation_span, "Parser-owned Spring field operands");
            by_class.entry(field.owner_span.clone()).or_default().push(field);
        });
        let sites = captures.map(|capture| {
            (capture.name == "class.root").then_some(capture.start_byte..capture.end_byte)
        }).collect();
        Self { file, sites, by_class }
    }

    pub(crate) fn compare(&self, ordinal: usize, capture: &super::capture::Capture<'_>) {
        let Some(span) = self.sites.get(ordinal).and_then(Option::as_ref) else { return };
        let observed = self.by_class.get(span).map_or(&[][..], Vec::as_slice);
        let written = capture.fields();
        if observed.is_empty() && written.autowired.is_empty() && written.values.is_empty() {
            return;
        }
        let (autowired_equal, values_equal) = compare_field_operands(written, observed);
        tracing::trace!(target: "clean_ctx::semantic_spring_fields", file = self.file,
            owner_span = ?span, autowired_equal, values_equal,
            "Compared parser and compatibility Spring field operands");
    }
}

#[cfg(all(test, feature = "spring_boot"))]
fn written_field_baseline(class: &str) -> FieldAnnotations<'_> {
    let regions = crate::meta_util::LexicalRegions::new(class);
    super::capture::written_class_body(class, |offset| regions.contains(offset))
        .map_or_else(FieldAnnotations::default, |(start, body)| {
            collect_field_annotations(body, |offset| regions.contains(start + offset))
        })
}

#[cfg(feature = "spring_boot")]
fn compare_field_operands(written: &FieldAnnotations<'_>, observed: &[CapturedField<'_>]) -> (bool, bool) {
    let autowired_equal = observed.iter().filter(|field| field.recipe.role == AnnotationKind::Autowired)
        .map(|field| (field.name, field.type_name, field.recipe))
        .eq(written.autowired.iter().map(|field| (field.name, field.type_name, field.recipe)));
    let values_equal = observed.iter().filter(|field| field.recipe.role == AnnotationKind::Value)
        .map(|field| field.name).eq(written.values.iter().copied());
    (autowired_equal, values_equal)
}
