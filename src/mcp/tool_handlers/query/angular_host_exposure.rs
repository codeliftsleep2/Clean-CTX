//! Binding evidence for direct host directive exposure lists.
use super::angular_host_directives::node_span;
use crate::angular_meta::{
    class_role_authority::{decorator_role, public_api},
    decorators::ClassKind,
};
use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_resolution::{
    DeclarationId, TypeScriptAuthority, declaration_facets::ExpressionValue, string_value::decode,
};
use crate::layers::meta::{
    canonical_endpoint::{CanonicalDeclaration, CanonicalEndpoint},
    semantic::SemanticRelation,
};
use crate::workspace::index::WorkspaceIndex;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Default)]
pub(super) struct Bindings {
    inputs: Family,
    outputs: Family,
}

#[derive(Default)]
struct Family {
    incomplete: bool,
    members: BTreeMap<String, Vec<CanonicalDeclaration>>,
}

pub(super) fn bindings(
    index: &WorkspaceIndex,
    proof: &TypeScriptAuthority,
    target: &DeclarationId,
    file: &str,
    owner_source: &str,
    owner_root: Node<'_>,
    owner_proof: &TypeScriptAuthority,
) -> Option<Bindings> {
    if proof.source == owner_proof.source && proof.source_hash == owner_proof.source_hash {
        return Some(collect(
            index,
            proof,
            target,
            file,
            owner_source,
            owner_root,
        ));
    }
    let source = std::fs::read_to_string(&proof.source).ok()?;
    if crate::cache::content_hash(source.as_bytes()) != proof.source_hash {
        return None;
    }
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&crate::compression::language::safe_typescript_language()?)
        .ok()?;
    let tree = parser
        .parse(&source, None)
        .filter(|tree| !tree.root_node().has_error())?;
    Some(collect(
        index,
        proof,
        target,
        file,
        &source,
        tree.root_node(),
    ))
}

fn collect(
    index: &WorkspaceIndex,
    proof: &TypeScriptAuthority,
    target: &DeclarationId,
    file: &str,
    source: &str,
    root: Node<'_>,
) -> Bindings {
    let mut result = Bindings::default();
    let Some((metadata_inputs, metadata_outputs)) = metadata_bindings(proof, target, source, root)
    else {
        result.inputs.incomplete = true;
        result.outputs.incomplete = true;
        return result;
    };
    result.inputs.incomplete = metadata_inputs;
    result.outputs.incomplete = metadata_outputs;
    let owner_id = CanonicalDeclaration::from(target);
    for edge in index.forward_edges_by_identity("angular", "Directive", &target.name) {
        let (family, input) = match edge.relation {
            SemanticRelation::HasInput => (&mut result.inputs, true),
            SemanticRelation::HasOutput => (&mut result.outputs, false),
            _ => continue,
        };
        if edge.subject.file.as_deref() != Some(file) {
            continue;
        }
        let Some(CanonicalEndpoint::Declaration { declaration, .. }) = &edge.subject.canonical
        else {
            family.incomplete = true;
            continue;
        };
        if *declaration != owner_id {
            continue;
        }
        let Some(CanonicalEndpoint::Declaration {
            declaration,
            site: Some(site),
        }) = &edge.object.canonical
        else {
            family.incomplete = true;
            continue;
        };
        let Some(alias) = signal_alias(proof, root, source, *site, input) else {
            family.incomplete = true;
            continue;
        };
        family
            .members
            .entry(alias.unwrap_or_else(|| declaration.name.clone()))
            .or_default()
            .push(declaration.clone());
    }
    result
}

fn metadata_bindings(
    proof: &TypeScriptAuthority,
    target: &DeclarationId,
    source: &str,
    root: Node<'_>,
) -> Option<(bool, bool)> {
    let facet = proof
        .declaration_facets
        .iter()
        .find(|facet| facet.declaration == *target)?;
    let mut directives = facet.decorators.iter().filter(|decorator| {
        matches!(&decorator.callee.value, ExpressionValue::Reference(binding)
            if decorator_role(proof, binding) == Some(ClassKind::Directive))
    });
    let [argument] = directives.next()?.arguments.as_slice() else {
        return None;
    };
    if directives.next().is_some() {
        return None;
    }
    let object = root.named_descendant_for_byte_range(argument.start, argument.end)?;
    if object.kind() != "object"
        || object.start_byte() != argument.start
        || object.end_byte() != argument.end
    {
        return None;
    }
    let mut inputs = false;
    let mut outputs = false;
    let mut cursor = object.walk();
    for member in object
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment")
    {
        let key = ordinary_key(member, source)?;
        inputs |= key == "inputs";
        outputs |= key == "outputs";
    }
    Some((inputs, outputs))
}

fn signal_alias(
    proof: &TypeScriptAuthority,
    root: Node<'_>,
    source: &str,
    site: (usize, usize),
    input: bool,
) -> Option<Option<String>> {
    let call = root
        .named_descendant_for_byte_range(site.0, site.1)
        .filter(|node| {
            node.kind() == "call_expression"
                && node.start_byte() == site.0
                && node.end_byte() == site.1
        })?;
    let callee = call.child_by_field_name("function")?;
    let required = callee
        .child_by_field_name("property")
        .is_some_and(|property| property.utf8_text(source.as_bytes()) == Ok("required"));
    let api_site = if required {
        callee.child_by_field_name("object")
    } else {
        Some(callee)
    };
    let api = api_site
        .and_then(|node| SourceSpan::new(node.start_byte(), node.end_byte()).ok())
        .and_then(|span| proof.value_reference_at(span))?;
    let options_index = match (input, api.name.as_str(), required) {
        (true, "input" | "model", false) => 1,
        (true, "input" | "model", true) | (false, "output", false) => 0,
        _ => return None,
    };
    if !public_api(proof, api, "@angular/core", &api.name) {
        return None;
    }
    let arguments = call.child_by_field_name("arguments")?;
    let mut cursor = arguments.walk();
    let mut options = None;
    for (position, argument) in arguments
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment")
        .enumerate()
    {
        if argument.kind() == "spread_element" || position > options_index {
            return None;
        }
        if position == options_index {
            options = Some(argument);
        }
    }
    match options {
        None => Some(None),
        Some(node) if api.name != "model" => literal_alias(node, source),
        Some(_) => None,
    }
}

fn literal_alias(options: Node<'_>, source: &str) -> Option<Option<String>> {
    if options.kind() != "object" {
        return None;
    }
    let mut cursor = options.walk();
    let mut alias = None;
    for property in options
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment")
    {
        if ordinary_key(property, source)? != "alias" {
            continue;
        }
        let value = property.child_by_field_name("value")?;
        if alias.is_some() || value.kind() != "string" {
            return None;
        }
        alias =
            Some(decode(value.utf8_text(source.as_bytes()).ok()?).filter(|text| !text.is_empty())?);
    }
    Some(alias)
}

fn ordinary_key(member: Node<'_>, source: &str) -> Option<String> {
    let key = member
        .child_by_field_name("key")
        .filter(|_| member.kind() == "pair")?;
    let raw = key.utf8_text(source.as_bytes()).ok()?;
    match key.kind() {
        "property_identifier" if !raw.contains('\\') => Some(raw.to_owned()),
        "string" => decode(raw),
        _ => None,
    }
}

type Written = (String, String);

pub(super) fn project(
    array: Option<Node<'_>>,
    source: &str,
    bindings: &Option<Bindings>,
    key: &str,
) -> Value {
    let Some(array) = array.filter(|node| node.kind() == "array") else {
        return json!({"state": "unresolved", "entries": []});
    };
    let family = bindings.as_ref().map(|bindings| {
        if key == "inputs" {
            &bindings.inputs
        } else {
            &bindings.outputs
        }
    });
    let mut cursor = array.walk();
    let written: Vec<_> = array
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment")
        .map(|node| (node_span(node), names(node, source)))
        .collect();
    let mut counts = BTreeMap::new();
    let has_unknown_entries = written.iter().any(|(_, names)| names.is_none());
    for (_, names) in &written {
        if let Some((_, exposed)) = names {
            *counts.entry(exposed.clone()).or_insert(0usize) += 1;
        }
    }
    let mut unresolved = false;
    let entries: Vec<_> = written
        .into_iter()
        .map(|(span, names)| {
            let Some((original, exposed)) = names else {
                unresolved = true;
                return json!({"span":span,"state":"unresolved","reason":"unsupported_entry"});
            };
            let mut entry =
                json!({"span":span, "original":original, "exposed":exposed, "state":"unresolved"});
            let candidates = family
                .and_then(|family| family.members.get(&original))
                .map_or(&[][..], Vec::as_slice);
            let reason = if counts[&exposed] > 1 {
                "duplicate_exposed_name"
            } else if has_unknown_entries {
                "exposure_list_unresolved"
            } else if family.is_none_or(|family| family.incomplete) {
                "member_binding_unresolved"
            } else if let [member] = candidates {
                entry["state"] = json!("established");
                entry["member"] = json!({
                    "name":member.name, "file":member.source, "source_hash":member.source_hash,
                    "span":{"start_byte":member.start,"end_byte":member.end},
                });
                return entry;
            } else if candidates.len() > 1 {
                "ambiguous_target_binding"
            } else {
                "member_binding_unresolved"
            };
            entry["reason"] = json!(reason);
            unresolved = true;
            entry
        })
        .collect();
    json!({"state": if unresolved {"unresolved"} else {"established"}, "entries": entries})
}

fn names(node: Node<'_>, source: &str) -> Option<Written> {
    if node.kind() != "string" {
        return None;
    }
    let text = decode(node.utf8_text(source.as_bytes()).ok()?)?;
    let (original, exposed) = text.split_once(':').unwrap_or((&text, &text));
    let original = original.trim();
    let exposed = exposed.trim();
    (!original.is_empty() && !exposed.is_empty() && !exposed.contains(':'))
        .then(|| (original.to_owned(), exposed.to_owned()))
}

/// Each slice contains the direct edges of one exact host declaration.
pub(super) fn annotate_shared_names(edges: &mut [Value]) {
    for direction in ["inputs", "outputs"] {
        let mut targets = BTreeMap::<String, BTreeSet<_>>::new();
        for edge in &*edges {
            let Some(entries) = edge["evidence"][direction]["entries"].as_array() else {
                continue;
            };
            for entry in entries
                .iter()
                .filter(|entry| entry["state"] == "established")
            {
                let member = &entry["member"];
                let identity = (
                    member["file"].as_str(),
                    member["source_hash"].as_str(),
                    member["span"]["start_byte"].as_u64(),
                    member["span"]["end_byte"].as_u64(),
                );
                if let (Some(name), (Some(file), Some(hash), Some(start), Some(end))) =
                    (entry["exposed"].as_str(), identity)
                {
                    targets.entry(name.to_owned()).or_default().insert((
                        file.to_owned(),
                        hash.to_owned(),
                        start,
                        end,
                    ));
                }
            }
        }
        for edge in &mut *edges {
            let Some(entries) = edge
                .get_mut("evidence")
                .and_then(|evidence| evidence.get_mut(direction))
                .and_then(|evidence| evidence.get_mut("entries"))
                .and_then(Value::as_array_mut)
            else {
                continue;
            };
            for entry in entries
                .iter_mut()
                .filter(|entry| entry["state"] == "established")
            {
                let Some(count) = entry["exposed"]
                    .as_str()
                    .and_then(|name| targets.get(name))
                    .map(BTreeSet::len)
                else {
                    continue;
                };
                if count > 1 {
                    entry["shared_direct_name"] = json!({"established_member_count": count});
                }
            }
        }
    }
}
