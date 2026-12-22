//! Only consumer-demanded native call sites enter the existing retained payload.
use super::super::invocation_sites::{ordinary_arguments, ordinary_callee};
use super::{Demand, ExpressionFacet, ExpressionValue, Resolution};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct InvocationFacet {
    pub source: PathBuf,
    pub source_hash: String,
    pub expression: ExpressionFacet,
}
impl Demand<'_> {
    pub(super) fn capture_invocations(&mut self, file: &Path, selected: &[(usize, usize)]) {
        if selected.is_empty() {
            return;
        }
        let Some(file) = self.resolver.host.normalized(file) else {
            return;
        };
        let Some(source) = self.resolver.host.read(&file) else {
            return;
        };
        let Some(tree) = self.resolver.source_tree(&file) else {
            return;
        };
        let selected: HashSet<_> = selected.iter().copied().collect();
        let mut optional_links = HashMap::new();
        let mut nodes = vec![tree.root_node()];
        while let Some(node) = nodes.pop() {
            let mut cursor = node.walk();
            nodes.extend(node.named_children(&mut cursor));
            if node.kind() != "call_expression" || node.has_error() {
                continue;
            }
            let Some(callee) = ordinary_callee(node) else {
                continue;
            };
            if !selected.contains(&(callee.start_byte(), callee.end_byte())) {
                continue;
            }
            let Some(arguments) = ordinary_arguments(node) else {
                continue;
            };
            // A lexical reference can resolve even when the call short circuits.
            // The retained call facet has no field for that execution guard.
            if optional_chain(node, &mut optional_links)
                || optional_chain(callee, &mut optional_links)
            {
                continue;
            }
            self.invocation_sites
                .insert((file.clone(), callee.start_byte(), callee.end_byte()));
            {
                let mut cursor = arguments.walk();
                for argument in arguments
                    .named_children(&mut cursor)
                    .filter(|arg| matches!(arg.kind(), "identifier" | "member_expression"))
                {
                    self.invocation_sites.insert((
                        file.clone(),
                        argument.start_byte(),
                        argument.end_byte(),
                    ));
                }
            }
            let expression = self.expression(node, &file, &source);
            if matches!(&expression.value, ExpressionValue::Call(callee, _)
                if matches!(&callee.value, ExpressionValue::Reference(Resolution::Resolved(api))
                    if api.name == "provideRouter"))
                && !direct_router_argument(arguments, &mut optional_links)
            {
                continue;
            }
            self.invocations.push(InvocationFacet {
                source: file.clone(),
                source_hash: self
                    .source_hashes
                    .entry(file.clone())
                    .or_insert_with(|| crate::cache::content_hash(source.as_bytes()))
                    .clone(),
                expression,
            });
        }
        self.invocations.sort_by_key(|call| call.expression.start);
    }
}

fn has_optional_link(node: tree_sitter::Node<'_>) -> bool {
    node.children(&mut node.walk())
        .any(|child| matches!(child.kind(), "optional_chain" | "?."))
}

/// Follow the receiver spine, without inheriting an optional guard from an
/// argument or across a parenthesized chain boundary. Share suffix results
/// across selected occurrences in the same captured syntax tree.
fn optional_chain(mut node: tree_sitter::Node<'_>, known: &mut HashMap<usize, bool>) -> bool {
    let mut spine = Vec::new();
    let optional = loop {
        if let Some(&optional) = known.get(&node.id()) {
            break optional;
        }
        spine.push(node.id());
        let receiver = match node.kind() {
            "call_expression" => node.child_by_field_name("function"),
            "member_expression" | "subscript_expression" => node.child_by_field_name("object"),
            "non_null_expression" => node.named_child(0),
            _ => break false,
        };
        if has_optional_link(node) {
            break true;
        }
        let Some(receiver) = receiver else {
            break false;
        };
        node = receiver;
    };
    known.extend(spine.into_iter().map(|id| (id, optional)));
    optional
}

fn direct_router_argument(
    arguments: tree_sitter::Node<'_>,
    optional_links: &mut HashMap<usize, bool>,
) -> bool {
    arguments
        .named_children(&mut arguments.walk())
        .find(|arg| arg.kind() != "comment")
        .is_some_and(|arg| {
            matches!(arg.kind(), "identifier" | "member_expression")
                && !optional_chain(arg, optional_links)
        })
}

#[cfg(test)]
#[path = "../../../tests/semantic_intelligence/typescript_optional_chain.rs"]
mod tests;

pub(super) fn selected_merge_initializer(
    resolver: &mut super::Resolver,
    file: &Path,
    value: tree_sitter::Node<'_>,
    selected: &[(usize, usize)],
) -> bool {
    if !super::direct_call(value) {
        return false;
    }
    let Some(callee) = value.child_by_field_name("function") else {
        return false;
    };
    let key = (callee.start_byte(), callee.end_byte());
    if !selected.contains(&key) {
        return false;
    }
    let Some(source) = resolver.host.read(file) else {
        return false;
    };
    let Ok(span) = crate::ir::invocation_evidence::SourceSpan::new(key.0, key.1) else {
        return false;
    };
    matches!(resolver.value_reference_for_invocation(file, &source, span),
        Some(Resolution::Resolved(api)) if api.name == "mergeApplicationConfig")
}
