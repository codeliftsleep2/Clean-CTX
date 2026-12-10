//! Bounded TestBed configuration summaries and symbolic component observations.
use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_value_import_binding::bind_value_callee_in_tree;
use std::collections::BTreeSet;
use tree_sitter::Node;

pub(super) fn summaries(source: &str) -> Vec<String> {
    arguments(source, "configureTestingModule", |args| {
        let mut arguments = args
            .named_children(&mut args.walk())
            .filter(|arg| arg.kind() != "comment")
            .collect::<Vec<_>>();
        let object = arguments.pop()?;
        if !arguments.is_empty() || object.kind() != "object" {
            return None;
        }
        let parts: Vec<_> = ["providers", "imports", "declarations"]
            .into_iter()
            .filter_map(|name| {
                let array = property(object, name, source.as_bytes())?;
                if array.kind() != "array" {
                    return None;
                }
                let mut names = Vec::new();
                for entry in array.named_children(&mut array.walk()) {
                    let value = if name == "providers" && entry.kind() == "object" {
                        property(entry, "provide", source.as_bytes())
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
                (!names.is_empty()).then(|| format!("{name}=[{}]", names.join(",")))
            })
            .collect();
        (!parts.is_empty()).then(|| parts.join(" "))
    })
}

pub(super) fn components(source: &str) -> BTreeSet<String> {
    arguments(source, "createComponent", |args| {
        let node = args
            .named_children(&mut args.walk())
            .find(|arg| arg.kind() != "comment")?;
        let name = node.utf8_text(source.as_bytes()).ok()?;
        (node.kind() == "identifier"
            && super::identifier_like(name)
            && name.starts_with(|ch: char| ch.is_ascii_uppercase()))
        .then(|| name.to_owned())
    })
    .into_iter()
    .collect()
}

fn arguments<T>(
    source: &str,
    method: &str,
    mut project: impl FnMut(Node<'_>) -> Option<T>,
) -> Vec<T> {
    if !source.contains("TestBed") {
        return Vec::new();
    }
    let Some(tree) =
        crate::compression::language::safe_typescript_language().and_then(|language| {
            let mut parser = tree_sitter::Parser::new();
            parser.set_language(&language).ok()?;
            parser.parse(source, None)
        })
    else {
        return Vec::new();
    };
    let root = tree.root_node();
    if root.has_error() {
        return Vec::new();
    }
    let bytes = source.as_bytes();
    let explicit_import = root
        .named_children(&mut root.walk())
        .filter(|item| item.kind() == "import_statement")
        .any(|item| claims_test_bed_name(item, bytes));
    let mut pending = vec![root];
    let mut values = Vec::new();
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
        if callee
            .child_by_field_name("property")
            .and_then(|property| property.utf8_text(bytes).ok())
            != Some(method)
        {
            continue;
        }
        let Some(receiver) = callee.child_by_field_name("object") else {
            continue;
        };
        let Ok(span) = SourceSpan::new(receiver.start_byte(), receiver.end_byte()) else {
            continue;
        };
        let imported = bind_value_callee_in_tree(
            "angular-testing",
            source,
            root,
            span,
            receiver.kind() == "member_expression",
        );
        let valid = imported.map_or_else(
            || {
                !explicit_import
                    && receiver.kind() == "identifier"
                    && receiver.utf8_text(bytes).ok() == Some("TestBed")
                    && matches!(
                        crate::ir::typescript_identifier_binding::lookup_value_identifier_in_tree(
                            "angular-testing",
                            source,
                            span,
                            root
                        ),
                        Ok(None)
                    )
            },
            |(module, name)| module == "@angular/core/testing" && name == "TestBed",
        );
        if valid && let Some(value) = node.child_by_field_name("arguments").and_then(&mut project) {
            values.push(value);
        }
    }
    values
}

fn claims_test_bed_name(node: Node<'_>, source: &[u8]) -> bool {
    if node.kind() == "import_specifier" {
        return node
            .child_by_field_name("alias")
            .or_else(|| node.child_by_field_name("name"))
            .and_then(|name| name.utf8_text(source).ok())
            == Some("TestBed");
    }
    if node.kind() == "identifier" {
        return node.utf8_text(source).ok() == Some("TestBed");
    }
    node.named_children(&mut node.walk())
        .any(|child| claims_test_bed_name(child, source))
}

fn property<'tree>(object: Node<'tree>, key: &str, source: &[u8]) -> Option<Node<'tree>> {
    let mut value = None;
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
        if written == key {
            if value.is_some() {
                return None;
            }
            value = Some(entry.child_by_field_name("value")?);
        }
    }
    value
}

fn optional(node: Node<'_>) -> bool {
    node.children(&mut node.walk())
        .any(|child| matches!(child.kind(), "optional_chain" | "?."))
}
