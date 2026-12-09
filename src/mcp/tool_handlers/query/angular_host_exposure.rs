//! Binding evidence for direct host directive exposure lists.
use super::angular_host_directives::node_span;
use crate::angular_meta::{
    class_role_authority::{declaration_role, public_api},
    decorators::ClassKind,
};
use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_resolution::{DeclarationId, TypeScriptAuthority, string_value::decode};
use crate::layers::meta::{
    canonical_endpoint::{CanonicalDeclaration, CanonicalEndpoint},
    semantic::SemanticRelation,
};
use crate::workspace::{index::WorkspaceIndex, scope::WorkspaceScope};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tree_sitter::Node;

#[path = "angular_host_binding_inheritance.rs"]
mod inheritance;
#[path = "angular_host_binding_metadata.rs"]
mod metadata;

#[derive(Default)]
pub(super) struct Bindings {
    inputs: Family,
    outputs: Family,
    inheritance_path: Vec<Value>,
}

#[derive(Default)]
struct Family {
    incomplete: bool,
    members: BTreeMap<String, Vec<CanonicalDeclaration>>,
    declarations: HashMap<CanonicalDeclaration, String>,
    shadowed: BTreeSet<String>,
    inherited_depth: HashMap<CanonicalDeclaration, usize>,
    metadata: HashMap<CanonicalDeclaration, Vec<Value>>,
    unresolved_names: BTreeSet<String>,
}

impl Family {
    fn record(&mut self, declaration: CanonicalDeclaration, alias: Option<String>) {
        let public = alias.unwrap_or_else(|| declaration.name.clone());
        if self.declarations.contains_key(&declaration) {
            self.incomplete = true;
            return;
        }
        self.declarations
            .insert(declaration.clone(), public.clone());
        self.members.entry(public).or_default().push(declaration);
    }
}

impl Bindings {
    pub(super) fn resolve_template_name(
        &self,
        input: bool,
        name: &str,
    ) -> Option<Result<&CanonicalDeclaration, &'static str>> {
        let family = if input { &self.inputs } else { &self.outputs };
        if family.incomplete
            || family.unresolved_names.contains(name)
            || family.shadowed.contains(name)
        {
            return Some(Err("member_binding_unresolved"));
        }
        match family.members.get(name)?.as_slice() {
            [member] => Some(Ok(member)),
            _ => Some(Err("ambiguous_target_binding")),
        }
    }
}

pub(super) fn template_bindings(
    index: &WorkspaceIndex,
    candidate: &CanonicalDeclaration,
    file: &str,
    scope: Option<&WorkspaceScope>,
) -> Option<Bindings> {
    let proof = index.retained_typescript_authority(file)?;
    let target = proof
        .declarations
        .iter()
        .find(|id| CanonicalDeclaration::from(*id) == *candidate)?;
    let (source, tree) = super::angular_query_inheritance::read_snapshot(proof)?;
    bindings(
        index,
        (proof, target, file),
        (proof, &source, tree.root_node()),
        scope,
    )
}

pub(super) fn bindings(
    index: &WorkspaceIndex,
    (proof, target, file): (&TypeScriptAuthority, &DeclarationId, &str),
    (owner_proof, owner_source, owner_root): (&TypeScriptAuthority, &str, Node<'_>),
    scope: Option<&WorkspaceScope>,
) -> Option<Bindings> {
    let snapshot;
    let (source, root) =
        if proof.source == owner_proof.source && proof.source_hash == owner_proof.source_hash {
            (owner_source, owner_root)
        } else {
            snapshot = super::angular_query_inheritance::read_snapshot(proof)?;
            (snapshot.0.as_str(), snapshot.1.root_node())
        };
    let mut bindings = collect(
        index,
        proof,
        target,
        file,
        source,
        root,
        scope.is_none_or(|scope| scope.admits(file)),
    );
    inheritance::append(index, proof, target, (source, root), scope, &mut bindings);
    Some(bindings)
}

fn collect(
    index: &WorkspaceIndex,
    proof: &TypeScriptAuthority,
    target: &DeclarationId,
    file: &str,
    source: &str,
    root: Node<'_>,
    include_metadata: bool,
) -> Bindings {
    let mut result = Bindings::default();
    let kind = match declaration_role(proof, target) {
        Some(ClassKind::Component) => Some((ClassKind::Component, "Component")),
        Some(ClassKind::Directive) => Some((ClassKind::Directive, "Directive")),
        _ => None,
    };
    let Some((label, metadata)) = kind.and_then(|(kind, label)| {
        Some((label, metadata::inspect(proof, target, source, root, kind)?))
    }) else {
        result.inputs.incomplete = true;
        result.outputs.incomplete = true;
        return result;
    };
    result.inputs.incomplete = !include_metadata && metadata.inputs.is_some();
    result.outputs.incomplete = !include_metadata && metadata.outputs.is_some();
    let owner_id = CanonicalDeclaration::from(target);
    for edge in index.forward_edges_by_identity("angular", label, &target.name) {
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
            // Component projections also carry legacy name-only I/O rows.
            // The typed lookup uses canonical signal rows and source-proved decorators.
            family.incomplete |= label != "Component";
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
        let Some(alias) = signal_alias(proof, root, source, (*site, &declaration.name), input)
        else {
            family.incomplete = true;
            continue;
        };
        family.record(declaration.clone(), alias);
    }
    if let Some(fields) = collect_decorated_bindings(proof, target, source, root, &mut result)
        && include_metadata
    {
        metadata.append(target, source, &fields, &mut result);
    }
    result
}

#[derive(Default)]
struct Fields<'tree> {
    names: BTreeMap<String, Vec<Node<'tree>>>,
    unknown_name: bool,
}

impl<'tree> Fields<'tree> {
    fn unique(&self, name: &str) -> Option<Node<'tree>> {
        let [field] = self.names.get(name)?.as_slice() else {
            return None;
        };
        (!self.unknown_name).then_some(*field)
    }
}

fn collect_decorated_bindings<'tree>(
    proof: &TypeScriptAuthority,
    target: &DeclarationId,
    source: &str,
    root: Node<'tree>,
    result: &mut Bindings,
) -> Option<Fields<'tree>> {
    let Some(body) = root
        .named_descendant_for_byte_range(target.start, target.end)
        .filter(|class| class.start_byte() == target.start && class.end_byte() == target.end)
        .and_then(|class| class.child_by_field_name("body"))
    else {
        result.inputs.incomplete = true;
        result.outputs.incomplete = true;
        return None;
    };
    let mut fields = Fields::default();
    let mut cursor = body.walk();
    for field in body.named_children(&mut cursor) {
        let Some(name) = field.child_by_field_name("name") else {
            continue;
        };
        let spelling = name.utf8_text(source.as_bytes()).ok();
        let name = match name.kind() {
            "property_identifier" => spelling
                .filter(|name| !name.contains('\\'))
                .map(str::to_owned),
            "string" => spelling.and_then(decode),
            "private_property_identifier" | "number" => continue,
            _ => None,
        };
        if let Some(name) = name {
            fields.names.entry(name).or_default().push(field);
        } else {
            fields.unknown_name = true;
        }
    }
    for field in body.named_children(&mut cursor) {
        let mut decorators = field.walk();
        for (input, call) in field
            .named_children(&mut decorators)
            .filter_map(|node| binding_decorator(proof, node))
        {
            let family = if input {
                &mut result.inputs
            } else {
                &mut result.outputs
            };
            let member = field
                .child_by_field_name("name")
                .filter(|name| name.kind() == "property_identifier")
                .and_then(|name| name.utf8_text(source.as_bytes()).ok())
                .filter(|name| fields.unique(name) == Some(field))
                .map(|name| {
                    crate::ir::typescript_resolution::member_declarations::field_identity(
                        target, field, name,
                    )
                })
                .filter(|member| proof.declarations.binary_search(member).is_ok());
            if !ordinary_instance(field, source) {
                family.incomplete = true;
                continue;
            }
            if let Some((member, alias)) = member.zip(decorator_alias(call, source, input)) {
                family.record((&member).into(), alias);
            } else {
                family.incomplete = true;
            }
        }
    }
    Some(fields)
}

fn ordinary_instance(field: Node<'_>, source: &str) -> bool {
    let mut modifiers = field.walk();
    super::angular_member_queries::is_instance_field(field)
        && !field.children(&mut modifiers).any(|node| {
            matches!(
                node.kind(),
                "declare" | "abstract" | "accessor" | "private" | "protected"
            ) || (node.kind() == "accessibility_modifier"
                && node.utf8_text(source.as_bytes()) != Ok("public"))
        })
}

fn binding_decorator<'tree>(
    proof: &TypeScriptAuthority,
    decorator: Node<'tree>,
) -> Option<(bool, Node<'tree>)> {
    if decorator.kind() != "decorator" {
        return None;
    }
    let call = decorator
        .named_child(0)
        .filter(|node| node.kind() == "call_expression")?;
    let callee = call.child_by_field_name("function")?;
    if call.child_by_field_name("optional_chain").is_some()
        || callee.child_by_field_name("optional_chain").is_some()
    {
        return None;
    }
    let api =
        proof.value_reference_at(SourceSpan::new(callee.start_byte(), callee.end_byte()).ok()?)?;
    let input = match api.name.as_str() {
        "Input" => true,
        "Output" => false,
        _ => return None,
    };
    public_api(proof, api, "@angular/core", &api.name).then_some((input, call))
}

fn decorator_alias(call: Node<'_>, source: &str, input: bool) -> Option<Option<String>> {
    let arguments = call.child_by_field_name("arguments")?;
    let mut cursor = arguments.walk();
    let mut args = arguments
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment");
    let Some(alias) = args.next() else {
        return Some(None);
    };
    if args.next().is_some() {
        return None;
    }
    if input && alias.kind() == "object" {
        return literal_alias(alias, source, true);
    }
    if alias.kind() != "string" {
        return None;
    }
    Some(Some(
        decode(alias.utf8_text(source.as_bytes()).ok()?).filter(|name| !name.is_empty())?,
    ))
}

fn signal_alias(
    proof: &TypeScriptAuthority,
    root: Node<'_>,
    source: &str,
    (site, member_name): ((usize, usize), &str),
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
        (true, "input", false) | (_, "model", false) => 1,
        (true, "input", true) | (_, "model", true) | (false, "output", false) => 0,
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
    let alias = options.map_or(Some(None), |node| literal_alias(node, source, false))?;
    if api.name == "model" && !input {
        return Some(Some(format!(
            "{}Change",
            alias.as_deref().unwrap_or(member_name)
        )));
    }
    Some(alias)
}

fn literal_alias(options: Node<'_>, source: &str, decorator_input: bool) -> Option<Option<String>> {
    if options.kind() != "object" {
        return None;
    }
    let mut cursor = options.walk();
    let mut alias = None;
    let mut required_seen = false;
    for property in options
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment")
    {
        let key = ordinary_key(property, source)?;
        if key != "alias" {
            if decorator_input {
                let value = property.child_by_field_name("value")?;
                if key != "required" || required_seen || !matches!(value.kind(), "true" | "false") {
                    return None;
                }
                required_seen = true;
            }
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
    let key = match member.kind() {
        "shorthand_property_identifier" => member,
        "pair" => member.child_by_field_name("key")?,
        _ => return None,
    };
    let raw = key.utf8_text(source.as_bytes()).ok()?;
    match key.kind() {
        "property_identifier" | "shorthand_property_identifier" if !raw.contains('\\') => {
            Some(raw.to_owned())
        }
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
    (owner, target): (&DeclarationId, &DeclarationId),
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
            } else if family.is_none_or(|family| {
                family.incomplete || family.unresolved_names.contains(&original)
            }) {
                "member_binding_unresolved"
            } else if family.is_some_and(|family| family.shadowed.contains(&original)) {
                "inherited_binding_shadowed"
            } else if let [member] = candidates {
                entry["state"] = json!("established");
                entry["member"] = json!({
                    "name":member.name, "file":member.source, "source_hash":member.source_hash,
                    "span":{"start_byte":member.start,"end_byte":member.end},
                });
                if let Some(metadata) = family.and_then(|family| family.metadata.get(member)) {
                    entry["metadata_binding"] = json!({
                        "host_owner": super::angular_query_inheritance::identity(owner),
                        "target": super::angular_query_inheritance::identity(target),
                        "direction": key,
                        "entries": metadata,
                    });
                }
                if let Some(depth) = family.and_then(|family| family.inherited_depth.get(member))
                    && let Some(bindings) = bindings.as_ref()
                {
                    let path = &bindings.inheritance_path[..*depth];
                    entry["inheritance"] = json!({
                        "host_owner": super::angular_query_inheritance::identity(owner),
                        "target": super::angular_query_inheritance::identity(target),
                        "declared_by": path[*depth - 1]["base"],
                        "direction": key,
                        "path": path,
                    });
                }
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
