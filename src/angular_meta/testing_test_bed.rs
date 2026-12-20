//! Bounded TestBed configuration summaries and symbolic component observations.
use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_value_import_binding::ValueImportIndex;
use std::collections::BTreeSet;
use tree_sitter::Node;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TestBedReference<'a> {
    module: &'a str,
    receiver: &'a str,
    configuration_method: &'a str,
    component_method: &'a str,
    #[serde(borrow)]
    fields: Vec<ConfigurationField<'a>>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigurationField<'a> {
    name: &'a str,
    object_member: Option<&'a str>,
}

fn reference() -> &'static TestBedReference<'static> {
    static REFERENCE: std::sync::OnceLock<TestBedReference<'static>> = std::sync::OnceLock::new();
    REFERENCE.get_or_init(|| {
        serde_json::from_str(include_str!("test-bed-reference.json"))
            .expect("valid embedded TestBed reference")
    })
}

pub(super) fn has_receiver_signal(source: &str) -> bool {
    source.contains(reference().receiver)
}

fn summary(source: &str, args: Node<'_>) -> Option<String> {
    let mut arguments = args
        .named_children(&mut args.walk())
        .filter(|arg| arg.kind() != "comment")
        .collect::<Vec<_>>();
    let object = arguments.pop()?;
    if !arguments.is_empty() || object.kind() != "object" {
        return None;
    }
    let fields = &reference().fields;
    let selected = properties(
        object,
        fields.iter().map(|field| field.name),
        source.as_bytes(),
    )?;
    let parts: Vec<_> = fields
        .iter()
        .zip(selected)
        .filter_map(|(field, array)| {
            let array = array?;
            if array.kind() != "array" {
                return None;
            }
            let mut names = Vec::new();
            for entry in array.named_children(&mut array.walk()) {
                let value = if let Some(member) = field.object_member
                    && entry.kind() == "object"
                {
                    properties(entry, std::iter::once(member), source.as_bytes())
                        .and_then(|values| values.into_iter().next().flatten())
                } else {
                    Some(entry)
                };
                if let Some(token) = value
                    .filter(|node| node.kind() == "identifier")
                    .and_then(|node| node.utf8_text(source.as_bytes()).ok())
                    && !names.contains(&token)
                {
                    names.push(token);
                }
            }
            (!names.is_empty()).then(|| format!("{}=[{}]", field.name, names.join(",")))
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

fn component(source: &str, args: Node<'_>) -> Option<String> {
    let node = args
        .named_children(&mut args.walk())
        .find(|arg| arg.kind() != "comment")?;
    let name = node.utf8_text(source.as_bytes()).ok()?;
    (node.kind() == "identifier"
        && super::identifier_like(name)
        && name.starts_with(|ch: char| ch.is_ascii_uppercase()))
    .then(|| name.to_owned())
}

#[derive(Default)]
pub(super) struct Observations {
    pub(super) summaries: Vec<String>,
    pub(super) components: BTreeSet<String>,
}

pub(super) fn observe<'source, 'tree>(
    source: &'source str,
    captured_tree: Option<&'tree tree_sitter::Tree>,
    shared: Option<&ValueImportIndex<'source, 'tree>>,
    summaries: bool,
    components: bool,
) -> Observations {
    if !has_receiver_signal(source) {
        return Observations::default();
    }
    if let (Some(tree), Some(imports)) = (captured_tree, shared)
        && imports.matches(source, tree.root_node())
    {
        return observe_in_tree(source, tree.root_node(), imports, summaries, components);
    }
    let fallback = if captured_tree.is_none() {
        crate::compression::language::safe_typescript_language().and_then(|language| {
            let mut parser = tree_sitter::Parser::new();
            parser.set_language(&language).ok()?;
            parser.parse(source, None)
        })
    } else {
        None
    };
    let Some(tree) = captured_tree.or(fallback.as_ref()) else {
        return Observations::default();
    };
    let root = tree.root_node();
    let imports = ValueImportIndex::new("angular-testing", source, root);
    observe_in_tree(source, root, &imports, summaries, components)
}

fn observe_in_tree(
    source: &str,
    root: Node<'_>,
    imports: &ValueImportIndex<'_, '_>,
    summaries: bool,
    components: bool,
) -> Observations {
    let reference = reference();
    if root.has_error() {
        return Observations::default();
    }
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| counts.test_bed_observation_scans += 1);
    let bytes = source.as_bytes();
    let explicit_import = root
        .named_children(&mut root.walk())
        .filter(|item| item.kind() == "import_statement")
        .any(|item| claims_test_bed_name(item, bytes));
    let mut pending = vec![root];
    let mut observed = Observations::default();
    while let Some(node) = pending.pop() {
        let children: Vec<_> = node.named_children(&mut node.walk()).collect();
        pending.extend(children.into_iter().rev());
        if node.kind() != "call_expression" || optional(node) {
            continue;
        }
        let Some(callee) = node
            .child_by_field_name("function")
            .filter(|callee| callee.kind() == "member_expression" && !optional(*callee))
        else {
            continue;
        };
        let Some(method) = callee
            .child_by_field_name("property")
            .and_then(|property| property.utf8_text(bytes).ok())
        else {
            continue;
        };
        let summary_demand = summaries && method == reference.configuration_method;
        let component_demand = components && method == reference.component_method;
        if !summary_demand && !component_demand {
            continue;
        }
        let Some(receiver) = callee.child_by_field_name("object") else {
            continue;
        };
        let Ok(span) = SourceSpan::new(receiver.start_byte(), receiver.end_byte()) else {
            continue;
        };
        let imported = imports.bind_callee(span, receiver.kind() == "member_expression");
        let valid = imported.map_or_else(
            || {
                !explicit_import
                    && receiver.kind() == "identifier"
                    && receiver.utf8_text(bytes).ok() == Some(reference.receiver)
                    && imports.unshadowed(span)
            },
            |(module, name)| module == reference.module && name == reference.receiver,
        );
        if valid && let Some(args) = node.child_by_field_name("arguments") {
            if summary_demand && let Some(value) = summary(source, args) {
                observed.summaries.push(value);
            }
            if component_demand && let Some(value) = component(source, args) {
                observed.components.insert(value);
            }
        }
    }
    observed
}

fn claims_test_bed_name(node: Node<'_>, source: &[u8]) -> bool {
    if node.kind() == "import_specifier" {
        return node
            .child_by_field_name("alias")
            .or_else(|| node.child_by_field_name("name"))
            .and_then(|name| name.utf8_text(source).ok())
            == Some(reference().receiver);
    }
    if node.kind() == "identifier" {
        return node.utf8_text(source).ok() == Some(reference().receiver);
    }
    node.named_children(&mut node.walk())
        .any(|child| claims_test_bed_name(child, source))
}

fn properties<'tree, 'key>(
    object: Node<'tree>,
    keys: impl Iterator<Item = &'key str>,
    source: &[u8],
) -> Option<Vec<Option<Node<'tree>>>> {
    // Each field qualifies independently, but a spread or computed key can
    // affect every field. Preserve the requested presentation order.
    let mut values: Vec<_> = keys.map(|key| (key, None, false)).collect();
    for entry in object
        .named_children(&mut object.walk())
        .filter(|entry| entry.kind() != "comment")
    {
        if entry.kind() == "spread_element" {
            return None;
        }
        let name = if entry.kind() == "pair" {
            entry.child_by_field_name("key")?
        } else {
            entry
        };
        if name.kind() == "computed_property_name" {
            return None;
        }
        let written = name.utf8_text(source).ok()?;
        let written = written
            .strip_prefix('\'')
            .and_then(|text| text.strip_suffix('\''))
            .or_else(|| {
                written
                    .strip_prefix('"')
                    .and_then(|text| text.strip_suffix('"'))
            })
            .unwrap_or(written);
        if let Some((_, value, refused)) = values.iter_mut().find(|(key, _, _)| *key == written) {
            if value.is_some() || entry.child_by_field_name("value").is_none() {
                *refused = true;
            }
            *value = entry.child_by_field_name("value");
        }
    }
    Some(
        values
            .into_iter()
            .map(|(_, value, refused)| (!refused).then_some(value).flatten())
            .collect(),
    )
}

fn optional(node: Node<'_>) -> bool {
    node.children(&mut node.walk())
        .any(|child| matches!(child.kind(), "optional_chain" | "?."))
}
