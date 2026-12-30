//! Bounded TestBed configuration summaries and symbolic component observations.
use crate::ir::invocation_evidence::{InvocationEvidenceView, InvocationOccurrence, SourceSpan, WrittenCallee, exact_positional_iter};
use crate::ir::typescript_value_import_binding::ValueImportIndex;
use crate::semantic_intelligence::WrittenProperty;
use std::collections::BTreeSet;
use tree_sitter::Node;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TestBedReference<'a> {
    module: &'a str,
    receiver: &'a str,
    #[serde(borrow)]
    configuration: CallOperand<'a>,
    #[serde(borrow)]
    component: CallOperand<'a>,
    #[serde(borrow)]
    fields: Vec<ConfigurationField<'a>>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CallOperand<'a> {
    method: &'a str,
    argument: usize,
    allow_trailing: bool,
}

impl CallOperand<'_> {
    fn select<'tree>(&self, args: Node<'tree>) -> Option<Node<'tree>> {
        let mut cursor = args.walk();
        let mut arguments = args.named_children(&mut cursor).filter(|arg| arg.kind() != "comment");
        let operand = exact_positional_iter(arguments.by_ref(), self.argument, |arg| arg.kind() == "spread_element")?;
        (self.allow_trailing || arguments.next().is_none()).then_some(operand)
    }
}

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigurationField<'a> {
    name: &'a str,
    object_member: Option<&'a str>,
}

impl<'a> TestBedReference<'a> {
    fn compile(source: &'a str) -> Option<Self> {
        let reference: Self = serde_json::from_str(source).ok()?;
        if reference.module.is_empty()
            || reference.module.chars().any(char::is_whitespace)
            || !super::identifier_like(reference.receiver)
            || !super::identifier_like(reference.configuration.method)
            || !super::identifier_like(reference.component.method)
            || reference.configuration.method == reference.component.method
        {
            return None;
        }
        crate::semantic_intelligence::compile_reference_rows(reference.fields.clone(), |field| {
            let valid = super::identifier_like(field.name)
                && field.object_member.is_none_or(super::identifier_like);
            valid.then_some((field.name, ()))
        })?;
        Some(reference)
    }
}

fn reference() -> &'static TestBedReference<'static> {
    static REFERENCE: std::sync::OnceLock<TestBedReference<'static>> = std::sync::OnceLock::new();
    REFERENCE.get_or_init(|| {
        TestBedReference::compile(include_str!("test-bed-reference.json"))
            .expect("valid embedded TestBed reference")
    })
}

pub(super) fn has_receiver_signal(source: &str) -> bool {
    source.contains(reference().receiver)
}

fn summary(source: &str, object: Node<'_>, fields: &[ConfigurationField<'_>]) -> Option<String> {
    if object.kind() != "object" {
        return None;
    }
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

fn component(source: &str, node: Node<'_>) -> Option<String> {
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
    invocations: Option<&[SourceSpan]>,
    summaries: bool,
    components: bool,
) -> Observations {
    if !has_receiver_signal(source) {
        return Observations::default();
    }
    if let (Some(tree), Some(imports)) = (captured_tree, shared)
        && imports.matches(source, tree.root_node())
    {
        return observe_in_tree(source, tree.root_node(), imports, invocations, summaries, components, reference());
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
    observe_in_tree(source, root, &imports, invocations, summaries, components, reference())
}

fn observe_in_tree(
    source: &str,
    root: Node<'_>,
    imports: &ValueImportIndex<'_, '_>,
    invocations: Option<&[SourceSpan]>,
    summaries: bool,
    components: bool,
    reference: &TestBedReference<'_>,
) -> Observations {
    if root.has_error() {
        return Observations::default();
    }
    let bytes = source.as_bytes();
    let explicit_import = std::cell::OnceCell::new();
    let mut observed = Observations::default();
    let mut visit = |node: Node<'_>| {
        if node.kind() != "call_expression" || optional(node) {
            return;
        }
        let Some(callee) = node
            .child_by_field_name("function")
            .filter(|callee| callee.kind() == "member_expression" && !optional(*callee))
        else {
            return;
        };
        let Some(method) = callee
            .child_by_field_name("property")
            .and_then(|property| property.utf8_text(bytes).ok())
        else {
            return;
        };
        let summary_demand = summaries && method == reference.configuration.method;
        let component_demand = components && method == reference.component.method;
        if !summary_demand && !component_demand {
            return;
        }
        let Some(receiver) = callee.child_by_field_name("object") else {
            return;
        };
        let Ok(span) = SourceSpan::new(receiver.start_byte(), receiver.end_byte()) else {
            return;
        };
        let imported = imports.bind_callee(span, receiver.kind() == "member_expression");
        let valid = imported.map_or_else(
            || {
                !*explicit_import.get_or_init(|| {
                    root.named_children(&mut root.walk())
                        .filter(|item| item.kind() == "import_statement")
                        .any(|item| claims_test_bed_name(item, bytes, reference.receiver))
                })
                    && receiver.kind() == "identifier"
                    && receiver.utf8_text(bytes).ok() == Some(reference.receiver)
                    && imports.unshadowed(span)
            },
            |(module, name)| module == reference.module && name == reference.receiver,
        );
        if valid && let Some(args) = node.child_by_field_name("arguments") {
            if summary_demand
                && let Some(operand) = reference.configuration.select(args)
                && let Some(value) = summary(source, operand, &reference.fields)
            {
                observed.summaries.push(value);
            }
            if component_demand
                && let Some(operand) = reference.component.select(args)
                && let Some(value) = component(source, operand)
            {
                observed.components.insert(value);
            }
        }
    };

    if let Some(invocations) = invocations {
        for span in invocations {
            if let Some(node) = root.named_descendant_for_byte_range(span.start_byte(), span.end_byte())
                && node.start_byte() == span.start_byte()
                && node.end_byte() == span.end_byte()
            {
                visit(node);
            }
        }
    } else {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| counts.test_bed_observation_scans += 1);
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            let children: Vec<_> = node.named_children(&mut node.walk()).collect();
            pending.extend(children.into_iter().rev());
            visit(node);
        }
    }
    observed
}

pub(super) fn candidate(view: &InvocationEvidenceView<'_>, call: &InvocationOccurrence) -> Option<SourceSpan> {
    let WrittenCallee::Member { terminal, .. } = call.callee() else { return None };
    let method = view.slice(*terminal).ok()?;
    let reference = reference();
    (method == reference.configuration.method || method == reference.component.method).then(|| call.span())
}

fn claims_test_bed_name(node: Node<'_>, source: &[u8], receiver: &str) -> bool {
    if node.kind() == "import_specifier" {
        return node
            .child_by_field_name("alias")
            .or_else(|| node.child_by_field_name("name"))
            .and_then(|name| name.utf8_text(source).ok())
            == Some(receiver);
    }
    if node.kind() == "identifier" {
        return node.utf8_text(source).ok() == Some(receiver);
    }
    node.named_children(&mut node.walk())
        .any(|child| claims_test_bed_name(child, source, receiver))
}

fn properties<'tree, 'key>(
    object: Node<'tree>,
    keys: impl Iterator<Item = &'key str>,
    source: &[u8],
) -> Option<Vec<Option<Node<'tree>>>> {
    // Each field qualifies independently, but a spread or computed key can
    // affect every field. Preserve the requested presentation order.
    let mut values: Vec<_> = keys.map(|key| (key, WrittenProperty::default())).collect();
    crate::meta_util::visit_static_object_members(object, |_, key, value| {
        let Ok(written) = key.utf8_text(source) else { return };
        let written = written
            .strip_prefix('\'')
            .and_then(|text| text.strip_suffix('\''))
            .or_else(|| written.strip_prefix('"').and_then(|text| text.strip_suffix('"')))
            .unwrap_or(written);
        if let Some((_, selection)) = values.iter_mut().find(|(key, _)| *key == written) {
            selection.record(value);
        }
    })?;
    Some(values.into_iter().map(|(_, selection)| selection.unique()).collect())
}

fn optional(node: Node<'_>) -> bool {
    node.children(&mut node.walk())
        .any(|child| matches!(child.kind(), "optional_chain" | "?."))
}

#[cfg(all(test, feature = "typescript"))]
#[path = "../tests/angular_meta/test_bed_profile.rs"]
mod tests;
