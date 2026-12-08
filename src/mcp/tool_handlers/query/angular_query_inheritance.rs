//! Angular query inheritance using current source-owned class identities.
use super::{
    angular_decorator_queries, angular_host_directives::node_span, angular_member_queries,
};
use crate::angular_meta::{class_role_authority as roles, decorators::ClassKind};
use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_resolution::{
    DeclarationId, TypeScriptAuthority, declaration_facets::ExpressionValue, string_value::decode,
};
use crate::layers::meta::semantic::EntityRef;
use crate::workspace::{index::WorkspaceIndex, scope::WorkspaceScope};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

pub(super) fn append(
    index: &WorkspaceIndex,
    authority: &TypeScriptAuthority,
    (source, root): (&str, Node<'_>),
    (owner, kind, scope): (&EntityRef, ClassKind, Option<&WorkspaceScope>),
    (edges, diagnostics): (&mut Vec<Value>, &mut Vec<Value>),
) -> bool {
    let mut observed = false;
    let mut snapshots = BTreeMap::new();
    for derived in authority.declarations.iter().filter(|id| {
        id.source == authority.source
            && id.name == owner.name
            && matches!(
                id.kind.as_str(),
                "class_declaration" | "abstract_class_declaration"
            )
    }) {
        if roles::declaration_role(authority, derived) == Some(kind) {
            observed |= walk(
                index,
                (authority, source, root),
                (owner, derived, kind, scope),
                &mut snapshots,
                (edges, diagnostics),
            );
        }
    }
    observed
}

pub(super) type Snapshots<'a> =
    BTreeMap<(&'a std::path::Path, &'a str), Option<(String, tree_sitter::Tree)>>;

fn walk<'a>(
    index: &'a WorkspaceIndex,
    (origin, source, root): (&'a TypeScriptAuthority, &str, Node<'_>),
    (owner, derived, kind, scope): (
        &EntityRef,
        &'a DeclarationId,
        ClassKind,
        Option<&WorkspaceScope>,
    ),
    snapshots: &mut Snapshots<'a>,
    (edges, diagnostics): (&mut Vec<Value>, &mut Vec<Value>),
) -> bool {
    let mut current = (origin, derived, kind);
    let mut visited = BTreeSet::from([derived]);
    let mut shadowed = BTreeSet::new();
    let mut path = Vec::new();
    let derived_identity = identity(derived);
    let mut observed = false;
    loop {
        let (authority, class_id, kind) = current;
        let Some((text, tree_root)) = snapshot(origin, (source, root), authority, snapshots) else {
            diagnostics.push(json!({
                "code": "base_snapshot_unavailable", "owner": derived_identity, "at": identity(class_id),
            }));
            break;
        };
        let Some(class) = tree_root
            .named_descendant_for_byte_range(class_id.start, class_id.end)
            .filter(|node| node.start_byte() == class_id.start && node.end_byte() == class_id.end)
        else {
            break;
        };
        let Some(extends) = child_of_kind(class, "class_heritage")
            .and_then(|heritage| child_of_kind(heritage, "extends_clause"))
        else {
            break;
        };
        observed = true;
        let extends_span = node_span(extends);
        let issue = |code| {
            json!({
                "code": code, "owner": derived_identity, "at": identity(class_id),
                "extends_span": extends_span,
            })
        };
        if !closed_query_metadata(authority, class_id, kind, text, tree_root) {
            diagnostics.push(issue("derived_query_metadata_unresolved"));
            break;
        }
        let Some(names) = shadow_names(class, text) else {
            diagnostics.push(issue("derived_member_scope_unresolved"));
            break;
        };
        shadowed.extend(names);
        let Some((base, site)) = base_reference(authority, extends) else {
            diagnostics.push(issue("base_identity_unresolved"));
            break;
        };
        if !visited.insert(base) {
            diagnostics.push(issue("base_cycle"));
            break;
        }
        let (proof, base_kind, base_owner) =
            match admitted_base(index, authority, base, kind, scope) {
                Ok(base) => base,
                Err(code) => {
                    diagnostics.push(issue(code));
                    break;
                }
            };
        let hop = json!({
            "owner": identity(class_id), "base": identity(base), "base_reference_span": node_span(site),
        });
        let Some((base_source, base_root)) = snapshot(origin, (source, root), proof, snapshots)
        else {
            diagnostics.push(issue("base_snapshot_unavailable"));
            break;
        };
        path.push(hop);
        let exact = (base_kind, Some(base));
        let mut inherited = Vec::new();
        angular_decorator_queries::append(
            proof,
            base_source,
            base_root,
            &base_owner,
            exact,
            &mut inherited,
        );
        angular_member_queries::append_signals(
            proof,
            base_source,
            base_root,
            &base_owner,
            exact,
            &mut inherited,
        );
        let base_identity = identity(base);
        for mut edge in inherited {
            let name = edge["object"]["name"].as_str().unwrap_or_default();
            if shadowed.contains(name) {
                diagnostics.push(json!({
                    "code": "derived_member_shadows_query",
                    "owner": derived_identity, "declared_by": base_identity, "member": name,
                }));
                continue;
            }
            edge["subject"] = json!(owner);
            edge["evidence"]["inheritance"] = json!({
                "owner": derived_identity, "declared_by": base_identity,
                "base_reference_span": path[0]["base_reference_span"], "path": path,
            });
            edges.push(edge);
        }
        current = (proof, base, base_kind);
    }
    observed
}

pub(super) fn admitted_base<'a>(
    index: &'a WorkspaceIndex,
    authority: &'a TypeScriptAuthority,
    base: &DeclarationId,
    kind: ClassKind,
    scope: Option<&WorkspaceScope>,
) -> Result<(&'a TypeScriptAuthority, ClassKind, EntityRef), &'static str> {
    let file = base
        .source
        .to_str()
        .map(crate::dictionary::path::canonical_identity_key)
        .ok_or("base_identity_unresolved")?;
    if scope.is_some_and(|scope| !scope.admits(&file)) {
        return Err("base_outside_scope");
    }
    let proof = if base.source == authority.source {
        Some(authority)
    } else {
        index.retained_typescript_authority(&file)
    };
    let proof = proof
        .filter(|proof| proof.source == base.source && proof.source_hash == base.source_hash)
        .ok_or("base_authority_unavailable")?;
    let (kind, label) = match roles::declaration_role(proof, base) {
        Some(ClassKind::Component) if kind == ClassKind::Component => {
            (ClassKind::Component, "Component")
        }
        Some(ClassKind::Directive) => (ClassKind::Directive, "Directive"),
        _ => return Err("base_angular_role_unresolved"),
    };
    let mut subject = EntityRef::new("angular", label, &base.name);
    subject.file = Some(file);
    Ok((proof, kind, subject))
}

pub(super) fn snapshot<'a, 'text>(
    origin: &TypeScriptAuthority,
    (source, root): (&'text str, Node<'text>),
    authority: &'a TypeScriptAuthority,
    snapshots: &'text mut Snapshots<'a>,
) -> Option<(&'text str, Node<'text>)> {
    if authority.source == origin.source && authority.source_hash == origin.source_hash {
        return Some((source, root));
    }
    snapshots
        .entry((authority.source.as_path(), authority.source_hash.as_str()))
        .or_insert_with(|| read_snapshot(authority))
        .as_ref()
        .map(|(source, tree)| (source.as_str(), tree.root_node()))
}

pub(super) fn child_of_kind<'tree>(node: Node<'tree>, kind: &str) -> Option<Node<'tree>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .find(|child| child.kind() == kind)
}

pub(super) fn base_reference<'a, 'tree>(
    authority: &'a TypeScriptAuthority,
    extends: Node<'tree>,
) -> Option<(&'a DeclarationId, Node<'tree>)> {
    let mut cursor = extends.walk();
    let mut values = extends.children_by_field_name("value", &mut cursor);
    let site = values.next()?;
    if values.next().is_some()
        || !matches!(site.kind(), "identifier" | "member_expression")
        || site.child_by_field_name("optional_chain").is_some()
    {
        return None;
    }
    let base =
        authority.value_reference_at(SourceSpan::new(site.start_byte(), site.end_byte()).ok()?)?;
    matches!(
        base.kind.as_str(),
        "class_declaration" | "abstract_class_declaration"
    )
    .then_some((base, site))
}

pub(super) fn shadow_names(class: Node<'_>, source: &str) -> Option<BTreeSet<String>> {
    let body = class.child_by_field_name("body")?;
    let mut cursor = body.walk();
    let mut names = BTreeSet::new();
    for member in body.named_children(&mut cursor) {
        let Some(name) = member.child_by_field_name("name") else {
            continue;
        };
        let spelling = name.utf8_text(source.as_bytes()).ok()?;
        if spelling == "constructor"
            && member
                .child_by_field_name("parameters")
                .is_some_and(|parameters| parameters.named_child_count() != 0)
        {
            return None;
        }
        let name = match name.kind() {
            "property_identifier" if !spelling.contains('\\') => spelling.to_owned(),
            "string" => decode(spelling)?,
            "private_property_identifier" | "number" => continue,
            _ => return None,
        };
        names.insert(name);
    }
    Some(names)
}

fn closed_query_metadata(
    authority: &TypeScriptAuthority,
    owner: &DeclarationId,
    kind: ClassKind,
    source: &str,
    root: Node<'_>,
) -> bool {
    let Some(facet) = authority
        .declaration_facets
        .iter()
        .find(|facet| facet.declaration == *owner)
    else {
        return false;
    };
    let mut decorators = facet.decorators.iter().filter(|decorator| {
        matches!(&decorator.callee.value, ExpressionValue::Reference(binding)
            if roles::decorator_role(authority, binding) == Some(kind))
    });
    let Some(decorator) = decorators.next() else {
        return false;
    };
    let [argument] = decorator.arguments.as_slice() else {
        return false;
    };
    if decorators.next().is_some() {
        return false;
    }
    let Some(object) = root
        .named_descendant_for_byte_range(argument.start, argument.end)
        .filter(|node| {
            node.kind() == "object"
                && node.start_byte() == argument.start
                && node.end_byte() == argument.end
        })
    else {
        return false;
    };
    let mut cursor = object.walk();
    object
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment")
        .all(|node| {
            node.child_by_field_name("key")
                .filter(|_| node.kind() == "pair")
                .is_some_and(|key| {
                    key.utf8_text(source.as_bytes())
                        .ok()
                        .is_some_and(|text| match key.kind() {
                            "property_identifier" => !text.contains('\\') && text != "queries",
                            "string" => decode(text).is_some_and(|name| name != "queries"),
                            _ => false,
                        })
                })
        })
}

pub(super) fn read_snapshot(
    authority: &TypeScriptAuthority,
) -> Option<(String, tree_sitter::Tree)> {
    let source = std::fs::read_to_string(&authority.source).ok()?;
    if crate::cache::content_hash(source.as_bytes()) != authority.source_hash {
        return None;
    }
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&crate::compression::language::safe_typescript_language()?)
        .ok()?;
    let tree = parser
        .parse(&source, None)
        .filter(|tree| !tree.root_node().has_error())?;
    Some((source, tree))
}

pub(super) fn identity(id: &DeclarationId) -> Value {
    json!({"name":id.name, "file":id.source, "source_hash":id.source_hash,
        "span":{"start_byte":id.start,"end_byte":id.end}})
}
