//! Written Angular signal query declarations over current retained member evidence.
use super::identity::ResolvedIdentity;
use super::angular_query_reference::{Syntax, recipe};
use crate::angular_meta::{class_role_authority as roles, decorators::ClassKind};
use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_resolution::member_declarations::MemberLookup;
use crate::ir::typescript_resolution::{DeclarationId, TypeScriptAuthority, string_value::decode};
use crate::layers::meta::semantic::EntityRef;
use crate::workspace::{index::WorkspaceIndex, scope::WorkspaceScope};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use tree_sitter::Node;

pub(super) fn forward(
    index: &WorkspaceIndex,
    identity: &ResolvedIdentity,
    scope: Option<&WorkspaceScope>,
    templates: Option<&super::angular_templates::Catalog>,
) -> (Vec<Value>, bool, Vec<Value>, Vec<Value>) {
    let (kind, owner_type) = match (identity.domain.as_str(), identity.entity_type.as_str()) {
        ("angular", "Component") => (ClassKind::Component, "Component"),
        ("angular", "Directive") => (ClassKind::Directive, "Directive"),
        _ => return (Vec::new(), false, Vec::new(), Vec::new()),
    };
    let files: BTreeSet<_> = index
        .entities_by_identity(&identity.domain, &identity.entity_type, &identity.name)
        .into_iter()
        .filter_map(|entity| entity.file.as_deref())
        .filter(|file| scope.is_none_or(|scope| scope.admits(file)))
        .collect();
    let mut edges = Vec::new();
    let mut composition = Vec::new();
    let mut inheritance = Vec::new();
    let mut has_declaration_evidence = false;
    let mut host_targets = HashMap::new();
    for file in files {
        let Some(authority) = index.retained_typescript_authority(file) else {
            continue;
        };
        let Ok(source) = std::fs::read_to_string(&authority.source) else {
            continue;
        };
        if crate::cache::content_hash(source.as_bytes()) != authority.source_hash {
            continue;
        }
        let Some(language) = crate::compression::language::safe_typescript_language() else {
            return (edges, has_declaration_evidence, composition, inheritance);
        };
        let mut parser = tree_sitter::Parser::new();
        if parser.set_language(&language).is_err() {
            return (edges, has_declaration_evidence, composition, inheritance);
        }
        let Some(tree) = parser
            .parse(&source, None)
            .filter(|tree| !tree.root_node().has_error())
        else {
            continue;
        };
        let root = tree.root_node();
        let mut subject = EntityRef::new("angular", owner_type, &identity.name);
        subject.file = Some(file.to_owned());
        let first_edge = edges.len();
        has_declaration_evidence |= super::angular_host_directives::append(
            index,
            &mut host_targets,
            authority,
            &source,
            root,
            (&subject, scope),
            (&mut edges, &mut composition),
        );
        has_declaration_evidence |= super::angular_decorator_queries::append(
            authority,
            &source,
            root,
            &subject,
            (kind, None),
            &mut edges,
        );
        has_declaration_evidence |=
            append_signals(authority, &source, root, &subject, (kind, None), &mut edges);
        has_declaration_evidence |= super::angular_query_inheritance::append(
            index,
            authority,
            (&source, root),
            (&subject, kind, scope),
            (&mut edges, &mut inheritance),
        );
        if kind == ClassKind::Component {
            super::angular_query_template_refs::refine(
                index,
                authority,
                (&source, root),
                (&subject, scope),
                &mut edges[first_edge..],
            );
            if let Some(templates) = templates {
                templates.associate_queries(authority, scope, &mut edges[first_edge..]);
            }
        }
    }
    (edges, has_declaration_evidence, composition, inheritance)
}

pub(super) fn append_signals(
    authority: &TypeScriptAuthority,
    source: &str,
    root: Node<'_>,
    subject: &EntityRef,
    (kind, exact): (ClassKind, Option<&DeclarationId>),
    edges: &mut Vec<Value>,
) -> bool {
    let mut observed = false;
    let mut members = None;
    let mut owner_roles = std::collections::BTreeMap::new();
    for member in &authority.member_declarations {
        if member.owner.name != subject.name || exact.is_some_and(|owner| *owner != member.owner) {
            continue;
        }
        let Some(field) =
            root.named_descendant_for_byte_range(member.member.start, member.member.end)
        else {
            continue;
        };
        let Some(call) = field.child_by_field_name("value") else {
            continue;
        };
        let Some((relation, required, plural)) = query_api(authority, source, field, call) else {
            continue;
        };
        observed = true;
        if super::angular_decorator_queries::has_query_decorator(authority, field) {
            continue;
        }
        let Some((locator, options)) = query_arguments(
            authority,
            source,
            call,
            relation == "HasContentQuery",
            false,
        ) else {
            continue;
        };
        let Some(admitted) = span(field)
            .zip(span(call))
            .and_then(|(field, call)| {
                members.get_or_insert_with(|| MemberLookup::new(authority)).get(field, call)
            })
        else {
            continue;
        };
        if admitted.owner != member.owner
            || admitted.member != member.member
            || *owner_roles.entry(&admitted.owner)
                .or_insert_with(|| roles::declaration_role(authority, &admitted.owner)) != Some(kind)
        {
            continue;
        }
        let mut object = EntityRef::new("angular", "QueryField", &admitted.member.name);
        object.file = subject.file.clone();
        let mut edge = json!({
            "relation": relation, "subject": subject, "object": object, "layer": "angular",
            "evidence": {
                "claim": "written_signal_query",
                "source_hash": authority.source_hash,
                "owner_span": {"start_byte": admitted.owner.start, "end_byte": admitted.owner.end},
                "member_span": {"start_byte": admitted.member.start, "end_byte": admitted.member.end},
                "initializer_span": {"start_byte": call.start_byte(), "end_byte": call.end_byte()},
                "required": required,
                "query_form": if plural { "plural" } else { "singular" },
                "locator": locator,
            },
        });
        options.append(&mut edge["evidence"]);
        edges.push(edge);
    }
    observed
}

pub(super) fn query_api(
    authority: &TypeScriptAuthority,
    source: &str,
    field: Node<'_>,
    call: Node<'_>,
) -> Option<(&'static str, bool, bool)> {
    if !is_instance_field(field) || call.kind() != "call_expression" {
        return None;
    }
    let callee = call.child_by_field_name("function")?;
    if call.child_by_field_name("optional_chain").is_some()
        || callee.child_by_field_name("optional_chain").is_some()
    {
        return None;
    }
    let required = callee.kind() == "member_expression"
        && callee
            .child_by_field_name("property")?
            .utf8_text(source.as_bytes())
            .ok()?
            == "required";
    let api_site = if required {
        callee.child_by_field_name("object")?
    } else {
        callee
    };
    let api = authority.value_reference_at(span(api_site)?)?;
    let recipe = recipe(authority, api, Syntax::Signal, required)?;
    Some((recipe.relation(), required, recipe.plural()))
}

pub(super) fn is_instance_field(field: Node<'_>) -> bool {
    let mut cursor = field.walk();
    field.kind() == "public_field_definition"
        && !field
            .children(&mut cursor)
            .any(|child| child.kind() == "static")
}

pub(super) fn query_arguments(
    authority: &TypeScriptAuthority,
    source: &str,
    call: Node<'_>,
    content: bool,
    legacy_singular: bool,
) -> Option<(Value, QueryOptions)> {
    let arguments = call.child_by_field_name("arguments")?;
    let mut cursor = arguments.walk();
    let args = arguments
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment");
    let (arg, options) = crate::semantic_intelligence::required_and_optional(args).ok()?;
    if arg.kind() == "spread_element" {
        return None;
    }
    let unresolved_locator = |reason| {
        let mut evidence = unresolved(arg, reason);
        evidence["kind"] = json!("unresolved");
        evidence
    };
    let locator = match arg.kind() {
        "string" => span(arg)
            .and_then(|span| crate::semantic_intelligence::typescript::written_string(source, span))
            .map_or_else(
                || unresolved_locator("locator_string_unresolved"),
                |name| {
                    json!({
                        "kind": "template_reference_name", "name": name,
                        "span": super::angular_host_directives::node_span(arg),
                    })
                },
            ),
        "identifier" | "member_expression"
            if arg.child_by_field_name("optional_chain").is_none() =>
        {
            declaration_reference(authority, arg)
                .unwrap_or_else(|| unresolved_locator("locator_binding_unresolved"))
        }
        _ => unresolved_locator("unsupported_locator_expression"),
    };
    Some((
        locator,
        options.map_or_else(QueryOptions::default, |options| {
            query_options(authority, source, options, content, legacy_singular)
        }),
    ))
}

#[derive(Default)]
pub(super) struct QueryOptions {
    read_token: Option<Value>,
    descendants: Option<Value>,
    static_option: Option<Value>,
}

impl QueryOptions {
    pub(super) fn append(self, evidence: &mut Value) {
        if let Some(read_token) = self.read_token {
            evidence["read_token"] = read_token;
        }
        if let Some(descendants) = self.descendants {
            evidence["descendants"] = descendants;
        }
        if let Some(static_option) = self.static_option {
            evidence["static"] = static_option;
        }
    }
}

fn query_options(
    authority: &TypeScriptAuthority,
    source: &str,
    options: Node<'_>,
    content: bool,
    legacy_singular: bool,
) -> QueryOptions {
    let unsupported = || QueryOptions {
        read_token: Some(unresolved(options, "unsupported_options")),
        descendants: content.then(|| unresolved(options, "unsupported_options")),
        static_option: legacy_singular.then(|| unresolved(options, "unsupported_options")),
    };
    if options.kind() != "object" {
        return unsupported();
    }
    let mut read = crate::semantic_intelligence::WrittenProperty::default();
    let mut descendants = crate::semantic_intelligence::WrittenProperty::default();
    let mut static_option = crate::semantic_intelligence::WrittenProperty::default();
    let mut cursor = options.walk();
    for property in options
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment")
    {
        if property.kind() == "shorthand_property_identifier" {
            let Ok(name) = property.utf8_text(source.as_bytes()) else {
                return unsupported();
            };
            if name.contains('\\')
                || name == "read"
                || (content && name == "descendants")
                || (legacy_singular && name == "static")
            {
                return unsupported();
            }
            continue;
        }
        let name = property
            .child_by_field_name("key")
            .filter(|_| property.kind() == "pair")
            .and_then(|key| {
                let text = key.utf8_text(source.as_bytes()).ok()?;
                match key.kind() {
                    "property_identifier" if !text.contains('\\') => Some(text.to_owned()),
                    "string" => decode(text),
                    _ => None,
                }
            });
        match name.as_deref() {
            Some("read") => read.record(property.child_by_field_name("value")),
            Some("descendants") if content => {
                descendants.record(property.child_by_field_name("value"))
            }
            Some("static") if legacy_singular => {
                static_option.record(property.child_by_field_name("value"))
            }
            Some(_) => {}
            None => return unsupported(),
        }
    }
    let read_token = read.qualify().map(|result| {
        let node = match result {
            Ok(node) => node,
            Err(crate::semantic_intelligence::Refusal::CompetingProof) => {
                return unresolved(options, "duplicate_read");
            }
            Err(_) => return unresolved(options, "read_binding_unresolved"),
        };
        let Some(mut declaration) = declaration_reference(authority, node) else {
            return unresolved(node, "read_binding_unresolved");
        };
        declaration["state"] = json!("established");
        declaration
    });
    let boolean =
        |field: crate::semantic_intelligence::WrittenProperty<Node<'_>>, duplicate, nonliteral| {
            field.qualify().map(|result| {
                let node = match result {
                    Ok(node) => node,
                    Err(crate::semantic_intelligence::Refusal::CompetingProof) => {
                        return unresolved(options, duplicate);
                    }
                    Err(_) => return unresolved(options, nonliteral),
                };
                let value = match node.kind() {
                    "true" => true,
                    "false" => false,
                    _ => return unresolved(node, nonliteral),
                };
                json!({
                    "state": "established", "value": value,
                    "span": super::angular_host_directives::node_span(node),
                })
            })
        };
    QueryOptions {
        read_token,
        descendants: boolean(
            descendants,
            "duplicate_descendants",
            "descendants_value_unresolved",
        ),
        static_option: boolean(static_option, "duplicate_static", "static_value_unresolved"),
    }
}

fn unresolved(node: Node<'_>, reason: &str) -> Value {
    json!({
        "state": "unresolved", "reason": reason,
        "span": super::angular_host_directives::node_span(node),
    })
}

fn declaration_reference(authority: &TypeScriptAuthority, node: Node<'_>) -> Option<Value> {
    if !matches!(node.kind(), "identifier" | "member_expression")
        || node.child_by_field_name("optional_chain").is_some()
    {
        return None;
    }
    let id = crate::semantic_intelligence::established(
        crate::semantic_intelligence::typescript::value_reference(authority, span(node)?),
    )
    .ok()?;
    Some(json!({
        "kind": "declaration", "name": id.name, "file": id.source, "source_hash": id.source_hash,
        "declaration_span": {"start_byte": id.start, "end_byte": id.end},
        "span": super::angular_host_directives::node_span(node),
    }))
}

fn span(node: Node<'_>) -> Option<SourceSpan> {
    SourceSpan::new(node.start_byte(), node.end_byte()).ok()
}
