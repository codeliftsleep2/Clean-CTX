//! Direct written Angular query decorators on exact current instance fields.
use super::angular_host_directives::node_span;
use super::angular_member_queries::{is_instance_field, query_api, query_arguments};
use crate::angular_meta::{class_role_authority as roles, decorators::ClassKind};
use crate::ir::{
    invocation_evidence::SourceSpan,
    typescript_resolution::{DeclarationId, TypeScriptAuthority},
};
use crate::layers::meta::semantic::EntityRef;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tree_sitter::Node;

pub(super) fn append(
    authority: &TypeScriptAuthority,
    source: &str,
    root: Node<'_>,
    owner: &EntityRef,
    (kind, exact): (ClassKind, Option<&DeclarationId>),
    edges: &mut Vec<Value>,
) -> bool {
    let mut observed = false;
    for declaration in authority.declarations.iter().filter(|id| {
        id.source == authority.source
            && id.name == owner.name
            && exact.is_none_or(|exact| exact == *id)
            && matches!(
                id.kind.as_str(),
                "class_declaration" | "abstract_class_declaration"
            )
    }) {
        if roles::declaration_role(authority, declaration) != Some(kind) {
            continue;
        }
        let Some(body) = root
            .named_descendant_for_byte_range(declaration.start, declaration.end)
            .filter(|class| {
                class.start_byte() == declaration.start && class.end_byte() == declaration.end
            })
            .and_then(|class| class.child_by_field_name("body"))
        else {
            continue;
        };
        let mut cursor = body.walk();
        let mut fields = Vec::new();
        let mut names = BTreeMap::new();
        let mut unknown_name = false;
        for member in body.named_children(&mut cursor) {
            if let Some(name) = member.child_by_field_name("name") {
                let name = match name.kind() {
                    "property_identifier" => name
                        .utf8_text(source.as_bytes())
                        .ok()
                        .filter(|name| !name.contains('\\'))
                        .map(str::to_owned),
                    "string" => name
                        .utf8_text(source.as_bytes())
                        .ok()
                        .and_then(crate::ir::typescript_resolution::string_value::decode),
                    "private_property_identifier" | "number" => continue,
                    _ => None,
                };
                if let Some(name) = name {
                    *names.entry(name).or_insert(0usize) += 1;
                } else {
                    unknown_name = true;
                }
            }
            if is_instance_field(member) {
                fields.push(member);
            }
        }
        for field in fields {
            let mut cursor = field.walk();
            let mut queries = field
                .named_children(&mut cursor)
                .filter_map(|node| query_decorator(authority, node));
            let Some((decorator, call, relation, form)) = queries.next() else {
                continue;
            };
            observed = true;
            let mut modifiers = field.walk();
            if unknown_name
                || queries.next().is_some()
                || field
                    .children(&mut modifiers)
                    .any(|node| matches!(node.kind(), "declare" | "abstract" | "accessor"))
                || field
                    .child_by_field_name("value")
                    .is_some_and(|call| query_api(authority, source, field, call).is_some())
            {
                continue;
            }
            let Some(name) = field
                .child_by_field_name("name")
                .filter(|name| name.kind() == "property_identifier")
                .and_then(|name| name.utf8_text(source.as_bytes()).ok())
                .filter(|name| names.get(*name) == Some(&1))
            else {
                continue;
            };
            let Some((locator, options)) = query_arguments(
                authority,
                source,
                call,
                relation == "HasContentQuery",
                form == "singular",
            ) else {
                continue;
            };
            let mut object = EntityRef::new("angular", "QueryField", name);
            object.file = owner.file.clone();
            let mut evidence = json!({
                "claim": "written_decorator_query",
                "source_hash": authority.source_hash,
                "owner_span": {"start_byte": declaration.start, "end_byte": declaration.end},
                "member_span": node_span(field),
                "decorator_span": node_span(decorator),
                "query_form": form,
                "locator": locator,
            });
            options.append(&mut evidence);
            edges.push(json!({
                "relation": relation, "subject": owner, "object": object,
                "layer": "angular", "evidence": evidence,
            }));
        }
    }
    observed
}

pub(super) fn has_query_decorator(authority: &TypeScriptAuthority, field: Node<'_>) -> bool {
    let mut cursor = field.walk();
    field
        .named_children(&mut cursor)
        .any(|node| query_decorator(authority, node).is_some())
}

fn query_decorator<'tree>(
    authority: &TypeScriptAuthority,
    decorator: Node<'tree>,
) -> Option<(Node<'tree>, Node<'tree>, &'static str, &'static str)> {
    if decorator.kind() != "decorator" {
        return None;
    }
    let call = decorator
        .named_child(0)
        .filter(|node| node.kind() == "call_expression")?;
    let callee = call.child_by_field_name("function")?;
    if callee.child_by_field_name("optional_chain").is_some()
        || call.child_by_field_name("optional_chain").is_some()
    {
        return None;
    }
    let span = SourceSpan::new(callee.start_byte(), callee.end_byte()).ok()?;
    let declaration = authority.value_reference_at(span)?;
    let (relation, form) = match declaration.name.as_str() {
        "ViewChild" => ("HasViewQuery", "singular"),
        "ContentChild" => ("HasContentQuery", "singular"),
        "ViewChildren" => ("HasViewQuery", "plural"),
        "ContentChildren" => ("HasContentQuery", "plural"),
        _ => return None,
    };
    roles::public_api(authority, declaration, "@angular/core", &declaration.name)
        .then_some((decorator, call, relation, form))
}
