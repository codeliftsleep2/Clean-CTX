//! ngx-formly source-shape detector.
//!
//! This layer compresses statically declared Formly field arrays without
//! evaluating TypeScript or reproducing user-facing configuration text.

use crate::angular_meta::phi::PhiMarker;
use crate::angular_meta::util::find_matching_brace;
use crate::compression::Fidelity;
#[path = "formly_fields.rs"]
mod fields;
#[path = "formly_profile.rs"]
mod profile;
use fields::{native_field_array, parse_field_array};
use profile::profile;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FormlyKind {
    Field,
    Group,
    Expression,
}

impl PhiMarker for FormlyKind {
    fn marker_prefix(self) -> &'static str {
        match self {
            Self::Field => "Φffield:",
            Self::Group => "Φfgroup:",
            Self::Expression => "Φfexpr:",
        }
    }

    fn expansion(self) -> &'static str {
        match self {
            Self::Field => "Formly field",
            Self::Group => "Formly field group",
            Self::Expression => "Formly expression",
        }
    }

    fn all_in_expand_order() -> &'static [Self] {
        &[Self::Expression, Self::Group, Self::Field]
    }

    fn from_token(token: &str) -> Option<Self> {
        match token {
            "Φffield" => Some(Self::Field),
            "Φfgroup" => Some(Self::Group),
            "Φfexpr" => Some(Self::Expression),
            _ => None,
        }
    }

    fn token(self) -> &'static str {
        match self {
            Self::Field => "Φffield",
            Self::Group => "Φfgroup",
            Self::Expression => "Φfexpr",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct FormlyField {
    key: Option<String>,
    field_type: Option<String>,
    children: Vec<FormlyField>,
    expressions: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormlyShape {
    fields: Vec<FormlyField>,
}

impl FormlyShape {
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    pub fn render(&self, fidelity: Fidelity) -> String {
        if self.is_empty() {
            return String::new();
        }

        let mut lines = Vec::new();
        if fidelity == Fidelity::Low {
            lines.push(format!(
                "{}count={}",
                FormlyKind::Field.marker_prefix(),
                self.fields.len()
            ));
        } else {
            lines.extend(self.fields.iter().filter_map(render_top_level_field));
            if is_high_detail(fidelity) {
                collect_groups(&self.fields, &mut lines);
                collect_expressions(&self.fields, &mut lines);
            }
        }

        if lines.is_empty() {
            return String::new();
        }
        format!("// --- Φ Formly Meta ---\n{}\n", lines.join("\n"))
    }
}

fn render_top_level_field(field: &FormlyField) -> Option<String> {
    let key = field.key.as_deref()?;
    let mut line = format!("{}{key}", FormlyKind::Field.marker_prefix());
    if let Some(field_type) = &field.field_type {
        line.push_str(" type=");
        line.push_str(field_type);
    }
    Some(line)
}

fn collect_groups(fields: &[FormlyField], lines: &mut Vec<String>) {
    for field in fields {
        if !field.children.is_empty() {
            if let Some(key) = &field.key {
                let children = field
                    .children
                    .iter()
                    .filter_map(|child| child.key.as_deref())
                    .collect::<Vec<_>>()
                    .join(",");
                lines.push(format!(
                    "{}{key} fields=[{children}]",
                    FormlyKind::Group.marker_prefix()
                ));
            }
            collect_groups(&field.children, lines);
        }
    }
}

fn collect_expressions(fields: &[FormlyField], lines: &mut Vec<String>) {
    for field in fields {
        if let Some(key) = &field.key {
            lines.extend(field.expressions.iter().map(|expression| {
                format!(
                    "{}{key} → {expression}",
                    FormlyKind::Expression.marker_prefix()
                )
            }));
        }
        collect_expressions(&field.children, lines);
    }
}

fn is_high_detail(fidelity: Fidelity) -> bool {
    matches!(
        fidelity,
        Fidelity::High | Fidelity::Edit | Fidelity::Verbatim
    )
}

pub fn has_formly(source: &str) -> bool {
    extract_formly_shape(source, Fidelity::Low).is_some()
}

pub fn extract_formly_shape(source: &str, _fidelity: Fidelity) -> Option<FormlyShape> {
    let lexical_regions = crate::meta_util::LexicalRegions::new(source);
    super::form_shapes::FormShapeEvidence::new(source, &lexical_regions, None).take_formly()
}

pub(super) fn potential_typed_source(source: &str) -> bool {
    source.contains(profile().field_type)
}

pub(super) fn extract_with_root(
    source: &str,
    lexical_regions: &crate::meta_util::LexicalRegions,
    import_gated: bool,
    root: Option<tree_sitter::Node<'_>>,
) -> Option<FormlyShape> {
    if let Some(fields) = root.and_then(|root| structured_fields(source, root)) {
        return (!fields.is_empty()).then_some(FormlyShape { fields });
    }

    let mut fields = Vec::new();
    let mut consumed_until = 0usize;
    for (equals, _) in source.match_indices('=') {
        if equals < consumed_until || lexical_regions.contains(equals) {
            continue;
        }
        let value_start = skip_whitespace(source, equals + 1);
        if source.as_bytes().get(value_start) != Some(&b'[') {
            continue;
        }
        let Some(close_relative) = find_matching_brace(&source[value_start..], '[') else {
            continue;
        };
        let close = value_start + close_relative;
        let lhs = assignment_lhs(source, equals);
        let typed = lhs.contains(profile().field_type) && lhs.contains('[') && lhs.contains(']');
        let plain_fields = import_gated && assignment_name(lhs) == Some(profile().assignment);
        if !typed && !plain_fields {
            continue;
        }

        fields.extend(parse_field_array(&source[value_start + 1..close]));
        consumed_until = close + 1;
    }

    (!fields.is_empty()).then_some(FormlyShape { fields })
}

fn structured_fields(source: &str, root: tree_sitter::Node<'_>) -> Option<Vec<FormlyField>> {
    use tree_sitter::Node;
    if root.has_error() {
        return None;
    }
    let bytes = source.as_bytes();
    let import_gated = root.named_children(&mut root.walk()).any(|node| {
        node.kind() == "import_statement"
            && node
                .child_by_field_name("source")
                .and_then(|value| value.named_child(0))
                .and_then(|value| value.utf8_text(bytes).ok())
                == Some(profile().package)
    });
    let native_array = |ty: Node<'_>| {
        let element = match ty.kind() {
            "array_type" => ty.named_child(0),
            "generic_type"
                if ty
                    .child_by_field_name("name")
                    .and_then(|name| name.utf8_text(bytes).ok())
                    .is_some_and(|name| matches!(name, "Array" | "ReadonlyArray")) =>
            {
                ty.named_children(&mut ty.walk())
                    .find(|child| child.kind() == "type_arguments")
                    .filter(|args| args.named_child_count() == 1)
                    .and_then(|args| args.named_child(0))
            }
            _ => None,
        };
        element
            .and_then(|node| {
                crate::ir::invocation_evidence::SourceSpan::new(node.start_byte(), node.end_byte())
                    .ok()
            })
            .and_then(|span| {
                crate::ir::typescript_type_import_binding::bind_written_type_import_in_tree(
                    "formly-presentation",
                    source,
                    span,
                    root,
                )
            })
            .is_some_and(|binding| {
                binding.module_specifier() == profile().package
                    && binding.imported_symbol_name() == profile().field_type
            })
    };
    let mut fields = Vec::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        let children: Vec<_> = node.named_children(&mut node.walk()).collect();
        pending.extend(children.into_iter().rev());
        let (name, value, annotation) = match node.kind() {
            "public_field_definition" | "variable_declarator" => (
                node.child_by_field_name("name"),
                node.child_by_field_name("value"),
                node.child_by_field_name("type")
                    .and_then(|ty| ty.named_child(0)),
            ),
            "assignment_expression" => (
                node.child_by_field_name("left").and_then(|left| {
                    if left.kind() == "member_expression" {
                        left.child_by_field_name("property")
                    } else {
                        Some(left)
                    }
                }),
                node.child_by_field_name("right"),
                None,
            ),
            _ => continue,
        };
        let Some(mut value) = value else {
            continue;
        };
        let proved = if value.kind() == "satisfies_expression" {
            let Some(array) = value.named_child(0) else {
                continue;
            };
            let proved = value.named_child(1).is_some_and(native_array);
            value = array;
            proved && annotation.is_none_or(native_array)
        } else if let Some(annotation) = annotation {
            native_array(annotation)
        } else {
            import_gated
                && name.and_then(|name| name.utf8_text(bytes).ok()) == Some(profile().assignment)
        };
        if proved && value.kind() == "array" {
            fields.extend(native_field_array(value, source));
        }
    }
    Some(fields)
}

pub(super) fn has_formly_import(
    source: &str,
    lexical_regions: &crate::meta_util::LexicalRegions,
) -> bool {
    let package = profile().package;
    if !source.contains(package) {
        return false;
    }
    let quoted = [format!("'{package}'"), format!("\"{package}\"")];
    for (start, _) in source.match_indices("import") {
        if lexical_regions.contains(start) || !word_boundary(source, start, "import") {
            continue;
        }
        let end = source[start..]
            .find(';')
            .map_or(source.len(), |relative| start + relative + 1);
        let declaration = &source[start..end];
        if quoted
            .iter()
            .any(|identity| declaration.contains(identity.as_str()))
        {
            return true;
        }
    }
    false
}

fn word_boundary(source: &str, start: usize, word: &str) -> bool {
    let before = start == 0 || !is_identifier_byte(source.as_bytes()[start - 1]);
    let after = start + word.len();
    before && (after == source.len() || !is_identifier_byte(source.as_bytes()[after]))
}

fn assignment_lhs(source: &str, equals: usize) -> &str {
    let start = source[..equals]
        .rfind([';', '\n', '{', '}'])
        .map_or(0, |index| index + 1);
    source[start..equals].trim()
}

fn assignment_name(lhs: &str) -> Option<&str> {
    let tail = lhs.split_whitespace().last()?;
    let name = tail.rsplit('.').next()?;
    is_identifier(name).then_some(name)
}

fn skip_whitespace(source: &str, mut index: usize) -> usize {
    while source
        .as_bytes()
        .get(index)
        .is_some_and(u8::is_ascii_whitespace)
    {
        index += 1;
    }
    index
}

fn is_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first == '$' || first.is_ascii_alphabetic())
        && chars.all(|ch| ch == '_' || ch == '$' || ch.is_ascii_alphanumeric())
}

fn is_identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$')
}

pub fn expand_phi_in_line(line: &str) -> String {
    crate::angular_meta::phi::expand_phi_in_line::<FormlyKind>(line)
}

pub fn expand_phi(token: &str) -> Option<&'static str> {
    crate::angular_meta::phi::expand_phi::<FormlyKind>(token)
}

#[cfg(test)]
#[path = "../tests/angular_meta/formly.rs"]
mod tests;
