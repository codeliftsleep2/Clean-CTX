//! Angular Reactive Forms source-shape detector.
//!
//! Source-shaped presentation independent from template extraction.

use crate::angular_meta::phi::PhiMarker;
use crate::angular_meta::util::extract_decl_name;
use crate::compression::Fidelity;
use crate::meta_util::{
    borrow_call_expression, exact_delimited_body, split_top_level_borrowed, split_top_level_slots,
};
use std::collections::BTreeMap;
use crate::semantic_intelligence::WrittenProperty;

#[path = "reactive_forms_bound.rs"]
mod bound;
#[path = "reactive_forms_native.rs"]
mod native;

#[path = "reactive_forms_validators.rs"]
mod validators;
use validators::{validators_from_control_body, validators_from_value};

#[path = "reactive_forms_imports.rs"]
mod imports;
use imports::{ImportedForms, extract_builder_aliases, extract_forms_imports};
#[path = "reactive_forms_profile.rs"]
pub(crate) mod profile;
use profile::Profile;

#[path = "reactive_forms_normalize.rs"]
mod normalize;
use normalize::{merge_fields, normalize_artifacts};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReactiveFormKind {
    Form,
    Control,
    Array,
    Validator,
}

impl PhiMarker for ReactiveFormKind {
    fn marker_prefix(self) -> &'static str {
        match self {
            Self::Form => "Φform:",
            Self::Control => "Φcontrol:",
            Self::Array => "Φarray:",
            Self::Validator => "Φvalidator:",
        }
    }

    fn expansion(self) -> &'static str {
        match self {
            Self::Form => profile::profile().canonical_constructor(ConstructionKind::Group),
            Self::Control => profile::profile().canonical_constructor(ConstructionKind::Control),
            Self::Array => profile::profile().canonical_constructor(ConstructionKind::Array),
            Self::Validator => "Validator",
        }
    }

    fn all_in_expand_order() -> &'static [Self] {
        &[Self::Validator, Self::Control, Self::Array, Self::Form]
    }

    fn from_token(token: &str) -> Option<Self> {
        match token {
            "Φform" => Some(Self::Form),
            "Φcontrol" => Some(Self::Control),
            "Φarray" => Some(Self::Array),
            "Φvalidator" => Some(Self::Validator),
            _ => None,
        }
    }

    fn token(self) -> &'static str {
        match self {
            Self::Form => "Φform",
            Self::Control => "Φcontrol",
            Self::Array => "Φarray",
            Self::Validator => "Φvalidator",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FieldKind {
    Control,
    Group(Vec<FieldDecl>),
    Array(Vec<FieldDecl>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FieldDecl {
    name: String,
    kind: FieldKind,
    validators: Vec<String>,
}

#[derive(Debug, Clone)]
struct FormDecl {
    name: String,
    fields: Vec<FieldDecl>,
}

#[derive(Debug, Clone)]
enum FormArtifact {
    Form(FormDecl),
    Field(FieldDecl),
}

#[derive(Debug, Clone, Default)]
pub struct ReactiveFormShape {
    artifacts: Vec<FormArtifact>,
}

impl ReactiveFormShape {
    pub fn is_empty(&self) -> bool {
        self.artifacts.is_empty()
    }

    pub fn render(&self, fidelity: Fidelity) -> String {
        let mut lines = Vec::new();
        for artifact in &self.artifacts {
            match artifact {
                FormArtifact::Form(form) => render_form(form, fidelity, &mut lines),
                FormArtifact::Field(field) if fidelity != Fidelity::Low => {
                    render_field(field, fidelity, 1, &mut lines);
                }
                FormArtifact::Field(_) => {}
            }
        }
        if lines.is_empty() {
            return String::new();
        }
        format!("// --- Φ Forms Meta ---\n{}\n", lines.join("\n"))
    }
}

fn render_form(form: &FormDecl, fidelity: Fidelity, lines: &mut Vec<String>) {
    if fidelity == Fidelity::Low {
        lines.push(format!("  Φform:{}", form.name));
        return;
    }
    let controls = form
        .fields
        .iter()
        .map(|field| field.name.as_str())
        .collect::<Vec<_>>()
        .join(",");
    if controls.is_empty() {
        lines.push(format!("  Φform:{}", form.name));
    } else {
        lines.push(format!("  Φform:{} ctrls=[{}]", form.name, controls));
    }
    for field in &form.fields {
        render_field(field, fidelity, 1, lines);
    }
}

fn render_field(field: &FieldDecl, fidelity: Fidelity, depth: usize, lines: &mut Vec<String>) {
    let indent = "  ".repeat(depth);
    match &field.kind {
        FieldKind::Control => lines.push(format!("{indent}Φcontrol:{}", field.name)),
        FieldKind::Group(fields) if is_high_detail(fidelity) => {
            let controls = fields
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>()
                .join(",");
            if controls.is_empty() {
                lines.push(format!("{indent}Φform:{}", field.name));
            } else {
                lines.push(format!("{indent}Φform:{} ctrls=[{controls}]", field.name));
            }
            for child in fields {
                render_field(child, fidelity, depth + 1, lines);
            }
        }
        FieldKind::Group(_) => {}
        FieldKind::Array(fields) if is_high_detail(fidelity) && !fields.is_empty() => {
            lines.push(format!(
                "{indent}Φarray:{} ctrls=[{}]",
                field.name,
                fields
                    .iter()
                    .map(|field| field.name.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            ));
        }
        FieldKind::Array(_) => lines.push(format!("{indent}Φarray:{}", field.name)),
    }
    if is_high_detail(fidelity) && !field.validators.is_empty() {
        lines.push(format!(
            "{indent}Φvalidator:{} → [{}]",
            field.name,
            field.validators.join(",")
        ));
    }
}

fn is_high_detail(fidelity: Fidelity) -> bool {
    matches!(
        fidelity,
        Fidelity::High | Fidelity::Edit | Fidelity::Verbatim
    )
}

pub fn has_reactive_forms(source: &str) -> bool {
    extract_reactive_form_shape(source, Fidelity::Low).is_some()
}

pub fn extract_reactive_form_shape(source: &str, _fidelity: Fidelity) -> Option<ReactiveFormShape> {
    let lexical_regions = crate::meta_util::LexicalRegions::new(source);
    super::form_shapes::FormShapeEvidence::new(source, &lexical_regions, None).take_reactive()
}

pub(super) fn potential_source(source: &str, profile: &Profile) -> bool {
    source.contains(profile.module.as_str())
}

#[cfg(test)]
pub(super) fn extract_with_root<'source, 'tree>(
    source: &'source str,
    lexical_regions: &crate::meta_util::LexicalRegions,
    root: Option<tree_sitter::Node<'tree>>,
    imports: Option<&crate::ir::typescript_value_import_binding::ValueImportIndex<'source, 'tree>>,
) -> Option<ReactiveFormShape> {
    extract_with_profile(source, lexical_regions, root, imports, profile::profile())
}

pub(super) fn extract_with_profile<'source, 'tree>(
    source: &'source str,
    lexical_regions: &crate::meta_util::LexicalRegions,
    root: Option<tree_sitter::Node<'tree>>,
    imports: Option<&crate::ir::typescript_value_import_binding::ValueImportIndex<'source, 'tree>>,
    profile: &Profile,
) -> Option<ReactiveFormShape> {
    if let Some(root) = root.filter(|root| !root.has_error()) {
        return native::extract(source, root, imports, profile);
    }
    let imports = extract_forms_imports(source, lexical_regions, profile);
    let builder_aliases = extract_builder_aliases(source, &imports.builders, lexical_regions);
    let candidates = find_candidates(source, &imports, &builder_aliases, lexical_regions, profile);
    let mut artifacts = Vec::new();
    let mut consumed_until = 0usize;

    for candidate in candidates {
        if candidate.start < consumed_until {
            continue;
        }
        let Some((consumed, body)) = borrow_call_expression(source, candidate.open_paren) else {
            continue;
        };
        let end = candidate.open_paren + consumed;
        let Some(name) = extract_decl_name(&source[..candidate.start]) else {
            continue;
        };
        match candidate.kind {
            ConstructionKind::Group => {
                artifacts.push(FormArtifact::Form(FormDecl {
                    name,
                    fields: extract_group_fields(body, &imports, &builder_aliases, profile),
                }));
            }
            ConstructionKind::Control => artifacts.push(FormArtifact::Field(FieldDecl {
                name,
                kind: FieldKind::Control,
                validators: validators_from_control_body(body, profile),
            })),
            ConstructionKind::Array => artifacts.push(FormArtifact::Field(FieldDecl {
                name,
                kind: FieldKind::Array(nested_array_fields(body, &imports, &builder_aliases, profile)),
                validators: Vec::new(),
            })),
        }
        consumed_until = end;
    }

    normalize_artifacts(&mut artifacts);
    (!artifacts.is_empty()).then_some(ReactiveFormShape { artifacts })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum ConstructionKind {
    Group,
    Control,
    Array,
}

#[derive(Debug, Clone, Copy)]
struct Candidate {
    start: usize,
    open_paren: usize,
    kind: ConstructionKind,
}

fn find_candidates(
    source: &str,
    imports: &ImportedForms,
    builder_aliases: &[String],
    lexical_regions: &crate::meta_util::LexicalRegions,
    profile: &Profile,
) -> Vec<Candidate> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| {
        counts.reactive_form_candidate_selections += 1
    });
    let mut candidates = Vec::new();
    for (names, kind) in [
        (&imports.groups, ConstructionKind::Group),
        (&imports.controls, ConstructionKind::Control),
        (&imports.arrays, ConstructionKind::Array),
    ] {
        collect_explicit_candidates(source, names, kind, &mut candidates, lexical_regions);
    }
    for (method, kind) in profile.methods() {
        collect_builder_candidates(
            source,
            builder_aliases,
            method,
            kind,
            &mut candidates,
            lexical_regions,
        );
    }
    candidates.sort_by_key(|candidate| (candidate.start, candidate.open_paren));
    candidates
}

fn collect_explicit_candidates(
    source: &str,
    names: &[String],
    kind: ConstructionKind,
    candidates: &mut Vec<Candidate>,
    lexical_regions: &crate::meta_util::LexicalRegions,
) {
    for name in names {
        let pattern = format!("new {name}");
        for (start, _) in source.match_indices(&pattern) {
            if lexical_regions.contains(start)
                || (start > 0 && is_identifier_byte(source.as_bytes()[start - 1]))
            {
                continue;
            }
            let after_name = start + pattern.len();
            let whitespace = source[after_name..].len() - source[after_name..].trim_start().len();
            let open = after_name + whitespace;
            if source.as_bytes().get(open) == Some(&b'(') {
                candidates.push(Candidate {
                    start,
                    open_paren: open,
                    kind,
                });
            }
        }
    }
}

fn collect_builder_candidates(
    source: &str,
    aliases: &[String],
    method: &str,
    kind: ConstructionKind,
    candidates: &mut Vec<Candidate>,
    lexical_regions: &crate::meta_util::LexicalRegions,
) {
    let pattern = format!(".{method}");
    for (dot, _) in source.match_indices(&pattern) {
        if lexical_regions.contains(dot) {
            continue;
        }
        let after_method = dot + pattern.len();
        let whitespace = source[after_method..].len() - source[after_method..].trim_start().len();
        let open = after_method + whitespace;
        if source.as_bytes().get(open) != Some(&b'(') {
            continue;
        }
        let Some((receiver_start, receiver)) = receiver_before(source, dot) else {
            continue;
        };
        if !aliases.iter().any(|alias| alias == receiver) {
            continue;
        }
        candidates.push(Candidate {
            start: expression_start(source, receiver_start),
            open_paren: open,
            kind,
        });
    }
}

fn receiver_before(source: &str, dot: usize) -> Option<(usize, &str)> {
    let bytes = source.as_bytes();
    let mut end = dot;
    while end > 0 && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && is_identifier_byte(bytes[start - 1]) {
        start -= 1;
    }
    (start < end).then_some((start, &source[start..end]))
}

fn expression_start(source: &str, receiver_start: usize) -> usize {
    let bytes = source.as_bytes();
    let mut start = receiver_start;
    while start > 0 && bytes[start - 1] == b'.' {
        let mut preceding = start - 1;
        while preceding > 0 && is_identifier_byte(bytes[preceding - 1]) {
            preceding -= 1;
        }
        if preceding == start - 1 {
            break;
        }
        start = preceding;
    }
    start
}

fn is_identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$')
}

fn is_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    chars
        .next()
        .is_some_and(|first| first.is_alphabetic() || matches!(first, '_' | '$'))
        && chars.all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '$'))
}

type GroupFields<T> = BTreeMap<String, WrittenProperty<(usize, T)>>;

fn record_group_field<T>(properties: &mut GroupFields<T>, position: usize, key: &str, value: Option<T>) {
    if let Some(name) = static_property_name(key) {
        properties.entry(name).or_default().record(value.map(|value| (position, value)));
    }
}

fn ordered_group_fields<T>(properties: GroupFields<T>) -> Vec<(usize, String, T)> {
    let mut selected: Vec<_> = properties.into_iter().filter_map(|(name, property)| {
        let (position, value) = property.unique()?;
        Some((position, name, value))
    }).collect();
    selected.sort_unstable_by_key(|(position, ..)| *position);
    selected
}

fn extract_group_fields(
    body: &str,
    imports: &ImportedForms,
    builder_aliases: &[String],
    profile: &Profile,
) -> Vec<FieldDecl> {
    let Some(object) = group_fields_argument(body, profile) else {
        return Vec::new();
    };
    let mut properties = GroupFields::new();
    for (position, entry) in split_top_level_borrowed(object, ',').into_iter().enumerate() {
        let (key, value) = crate::meta_util::split_once_top_level(entry, ':')
            .map_or_else(
                || (entry.split_once('(').map_or(entry, |(key, _)| key), None),
                |(key, value)| (key, (!value.is_empty()).then_some(value)),
            );
        record_group_field(&mut properties, position, key, value);
    }
    let selected = ordered_group_fields(properties);
    let mut fields = Vec::with_capacity(selected.len());
    for (_, name, value) in selected {
        let value_regions = crate::meta_util::LexicalRegions::new(value);
        let candidates = find_candidates(value, imports, builder_aliases, &value_regions, profile);
        let direct = candidates.first().and_then(|candidate| {
            Some((candidate.kind, direct_construction_body(value, candidate)?))
        });
        let (kind, validators) = match direct {
            Some((ConstructionKind::Group, body)) =>
                (FieldKind::Group(extract_group_fields(body, imports, builder_aliases, profile)), Vec::new()),
            Some((ConstructionKind::Array, body)) =>
                (FieldKind::Array(nested_array_fields(body, imports, builder_aliases, profile)), Vec::new()),
            Some((ConstructionKind::Control, body)) =>
                (FieldKind::Control, validators_from_control_body(body, profile)),
            None => (FieldKind::Control, validators_from_value(value, profile)),
        };
        fields.push(FieldDecl {
            name,
            kind,
            validators,
        });
    }
    fields
}

fn group_fields_argument<'a>(body: &'a str, profile: &Profile) -> Option<&'a str> {
    let argument = crate::ir::invocation_evidence::exact_positional_iter(
        split_top_level_slots(body, ',').into_iter(),
        profile.group_fields_argument,
        |operand| operand.trim_start().starts_with("..."),
    )?;
    exact_delimited_body(argument, '{')
}

fn static_property_name(raw: &str) -> Option<String> {
    let key = raw.trim();
    if key.len() >= 2
        && ((key.starts_with('\'') && key.ends_with('\''))
            || (key.starts_with('"') && key.ends_with('"')))
    {
        let unquoted = &key[1..key.len() - 1];
        return is_identifier(unquoted).then(|| unquoted.to_string());
    }
    is_identifier(key).then(|| key.to_string())
}

fn nested_array_fields(
    body: &str,
    imports: &ImportedForms,
    builder_aliases: &[String],
    profile: &Profile,
) -> Vec<FieldDecl> {
    let Some(body) = crate::ir::invocation_evidence::exact_positional_iter(
        split_top_level_slots(body, ',').into_iter(),
        profile.array_elements_argument,
        |operand| operand.trim_start().starts_with("..."),
    )
    .and_then(|operand| exact_delimited_body(operand, '['))
    else {
        return Vec::new();
    };
    let mut fields = Vec::new();
    for element in split_top_level_borrowed(body, ',').into_iter().map(str::trim) {
        let regions = crate::meta_util::LexicalRegions::new(element);
        let candidates = find_candidates(element, imports, builder_aliases, &regions, profile);
        let Some(group) = candidates.first().filter(|candidate| {
            candidate.start == 0 && candidate.kind == ConstructionKind::Group
        }) else { continue };
        let Some(group_body) = direct_construction_body(element, group) else {
            continue;
        };
        merge_fields(
            &mut fields,
            extract_group_fields(group_body, imports, builder_aliases, profile),
        );
    }
    fields
}

fn direct_construction_body<'a>(source: &'a str, candidate: &Candidate) -> Option<&'a str> {
    if candidate.start != 0 {
        return None;
    }
    let (consumed, body) = borrow_call_expression(source, candidate.open_paren)?;
    (candidate.open_paren + consumed == source.len()).then_some(body)
}

pub fn expand_phi_in_line(line: &str) -> String {
    crate::angular_meta::phi::expand_phi_in_line::<ReactiveFormKind>(line)
}

pub fn expand_phi(token: &str) -> Option<&'static str> {
    crate::angular_meta::phi::expand_phi::<ReactiveFormKind>(token)
}

#[cfg(test)]
#[path = "../tests/angular_meta/reactive_forms.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/angular_meta/reactive_forms_structure.rs"]
mod structure_tests;
