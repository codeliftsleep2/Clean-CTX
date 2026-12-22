//! Direct written host directive relationships over admitted declaration evidence.
use crate::angular_meta::{
    class_role_authority as roles, decorators::ClassKind, module_metadata::metadata_fields,
};
use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_resolution::{
    DeclarationId, TypeScriptAuthority, declaration_facets::ExpressionValue, string_value::decode,
};
use crate::layers::meta::semantic::EntityRef;
use crate::workspace::{index::WorkspaceIndex, scope::WorkspaceScope};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use tree_sitter::Node;

pub(super) fn append<'a>(
    index: &'a WorkspaceIndex,
    targets: &mut HashMap<String, Option<&'a TypeScriptAuthority>>,
    authority: &'a TypeScriptAuthority,
    source: &str,
    root: Node<'_>,
    (owner, scope): (&EntityRef, Option<&WorkspaceScope>),
    (edges, composition): (&mut Vec<Value>, &mut Vec<Value>),
) -> bool {
    let kind = match owner.entity_type {
        "Component" => ClassKind::Component,
        "Directive" => ClassKind::Directive,
        _ => return false,
    };
    let mut observed = false;
    let mut binding_names = BindingCache::new();
    for facet in authority.declaration_facets.iter().filter(|facet| {
        facet.declaration.source == authority.source && facet.declaration.name == owner.name
    }) {
        if roles::declaration_role(authority, &facet.declaration) != Some(kind) {
            continue;
        }
        let scan = scan(
            index,
            targets,
            authority,
            source,
            root,
            &facet.declaration,
            kind,
        );
        if !scan.observed {
            continue;
        }
        observed = true;
        let first_edge = edges.len();
        for hop in &scan.hops {
            let Hop {
                target,
                file,
                entry,
                reference,
                ..
            } = hop;
            let (entry, reference) = (*entry, *reference);
            let form = if entry.kind() == "object" {
                "object"
            } else {
                "direct"
            };
            let mut object = EntityRef::new("angular", "Directive", &target.name);
            object.file = Some(file.clone());
            let mut edge = json!({
                "relation": "UsesHostDirective", "subject": owner, "object": object, "layer": "angular",
                "evidence": {
                    "claim": "written_host_directive_target",
                    "form": form,
                    "source_hash": authority.source_hash,
                    "owner_span": {"start_byte": facet.declaration.start, "end_byte": facet.declaration.end},
                    "entry_span": node_span(entry),
                    "reference_span": node_span(reference),
                    "target_source_hash": target.source_hash,
                    "target_span": {"start_byte": target.start, "end_byte": target.end},
                },
            });
            for (key, value) in exposures(
                index,
                &mut binding_names,
                hop,
                scope,
                (authority, source, root),
            ) {
                edge["evidence"][key] = value;
            }
            edges.push(edge);
        }
        super::angular_host_exposure::annotate_shared_names(&mut edges[first_edge..]);
        composition.push(super::angular_host_composition::trace(
            index,
            (targets, &mut binding_names),
            scope,
            &facet.declaration,
            &scan,
            (authority, source, root),
        ));
    }
    observed
}

pub(super) type BindingCache =
    BTreeMap<DeclarationId, Option<super::angular_host_exposure::Bindings>>;

pub(super) fn exposures(
    index: &WorkspaceIndex,
    bindings: &mut BindingCache,
    hop: &Hop<'_, '_>,
    scope: Option<&WorkspaceScope>,
    (authority, source, root): (&TypeScriptAuthority, &str, Node<'_>),
) -> Vec<(&'static str, Value)> {
    let mut result = Vec::new();
    if hop.entry.kind() != "object" {
        return result;
    }
    let fields = &metadata_fields().host_directives;
    let selections = properties(hop.entry, source, [fields.inputs, fields.outputs]);
    for (selection, key) in selections.into_iter().zip(["inputs", "outputs"]) {
        if selection.observed {
            let array = selection.value();
            let members = bindings.entry(hop.target.clone()).or_insert_with(|| {
                super::angular_host_exposure::bindings(
                    index,
                    (hop.proof, hop.target, &hop.file),
                    (authority, source, root),
                    scope,
                )
            });
            result.push((
                key,
                super::angular_host_exposure::project(
                    array,
                    source,
                    members,
                    key,
                    (hop.owner, hop.target),
                ),
            ));
        }
    }
    result
}

pub(super) struct Hop<'a, 'tree> {
    pub owner: &'a DeclarationId,
    pub target: &'a DeclarationId,
    pub file: String,
    pub proof: &'a TypeScriptAuthority,
    pub entry: Node<'tree>,
    pub reference: Node<'tree>,
}

#[derive(Default)]
pub(super) struct Scan<'a, 'tree> {
    observed: bool,
    pub hops: Vec<Hop<'a, 'tree>>,
    pub unresolved: bool,
}

pub(super) fn scan<'a, 'tree>(
    index: &'a WorkspaceIndex,
    targets: &mut HashMap<String, Option<&'a TypeScriptAuthority>>,
    authority: &'a TypeScriptAuthority,
    source: &str,
    root: Node<'tree>,
    owner: &'a DeclarationId,
    kind: ClassKind,
) -> Scan<'a, 'tree> {
    let mut result = Scan::default();
    let object = authority
        .declaration_facets
        .binary_search_by(|facet| facet.declaration.cmp(owner))
        .ok()
        .map(|index| &authority.declaration_facets[index])
        .and_then(|facet| {
            let mut decorators = facet.decorators.iter().filter(|decorator| {
                matches!(&decorator.callee.value, ExpressionValue::Reference(binding)
                    if roles::decorator_role(authority, binding) == Some(kind))
            });
            let [argument] = decorators.next()?.arguments.as_slice() else {
                return None;
            };
            if decorators.next().is_some() {
                return None;
            }
            root.named_descendant_for_byte_range(argument.start, argument.end)
                .filter(|node| {
                    node.kind() == "object"
                        && node.start_byte() == argument.start
                        && node.end_byte() == argument.end
                })
        });
    let Some(object) = object else {
        result.unresolved = true;
        return result;
    };
    let mut unsupported = false;
    let entries = property_status(
        object,
        source,
        metadata_fields().host_directives.field,
        &mut result.observed,
        &mut unsupported,
    );
    let Some(entries) = entries.filter(|node| node.kind() == "array") else {
        result.unresolved = unsupported || result.observed;
        return result;
    };
    let mut target_roles = HashMap::new();
    let mut cursor = entries.walk();
    for entry in entries
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment")
    {
        let Some(hop) = resolve(index, targets, authority, source, entry, owner, &mut target_roles) else {
            result.unresolved = true;
            continue;
        };
        result.hops.push(hop);
    }
    result
}

fn resolve<'a, 'tree>(
    index: &'a WorkspaceIndex,
    targets: &mut HashMap<String, Option<&'a TypeScriptAuthority>>,
    authority: &'a TypeScriptAuthority,
    source: &str,
    entry: Node<'tree>,
    owner: &'a DeclarationId,
    target_roles: &mut HashMap<*const TypeScriptAuthority, roles::RoleEvidence<'a>>,
) -> Option<Hop<'a, 'tree>> {
    let reference = if entry.kind() == "object" {
        property(entry, source, metadata_fields().host_directives.directive, &mut false)?
    } else {
        entry
    };
    let target = target(authority, reference).filter(|target| *target != owner)?;
    let file = crate::dictionary::path::canonical_identity_key(target.source.to_str()?);
    let proof = if target.source == authority.source {
        authority
    } else {
        (*targets
            .entry(file.clone())
            .or_insert_with(|| index.retained_typescript_authority(&file)))?
    };
    if proof.source != target.source || proof.source_hash != target.source_hash {
        return None;
    }
    let roles = target_roles.entry(std::ptr::from_ref(proof))
        .or_insert_with(|| roles::RoleEvidence::new(proof));
    if roles.declaration(target) != Some(ClassKind::Directive)
        || roles.standalone(target) != Some(true)
    {
        return None;
    }
    Some(Hop {
        owner,
        target,
        file,
        proof,
        entry,
        reference,
    })
}

fn property<'tree>(
    object: Node<'tree>,
    source: &str,
    name: &str,
    observed: &mut bool,
) -> Option<Node<'tree>> {
    property_status(object, source, name, observed, &mut false)
}

fn property_status<'tree>(
    object: Node<'tree>,
    source: &str,
    name: &str,
    observed: &mut bool,
    unsupported: &mut bool,
) -> Option<Node<'tree>> {
    let [selection] = properties(object, source, [name]);
    *observed |= selection.observed;
    *unsupported |= selection.unsupported;
    selection.value()
}

#[derive(Clone, Copy, Default)]
struct PropertySelection<'tree> {
    selected: Option<Node<'tree>>,
    observed: bool,
    unsupported: bool,
}

impl<'tree> PropertySelection<'tree> {
    fn value(self) -> Option<Node<'tree>> {
        (!self.unsupported).then_some(self.selected).flatten()
    }
}

fn properties<'tree, const N: usize>(
    object: Node<'tree>,
    source: &str,
    names: [&str; N],
) -> [PropertySelection<'tree>; N] {
    let mut slots = [PropertySelection::default(); N];
    if object.kind() != "object" {
        return slots;
    }
    let mut cursor = object.walk();
    for member in object.named_children(&mut cursor).filter(|node| node.kind() != "comment") {
        let shorthand = member.kind() == "shorthand_property_identifier";
        let key = if shorthand {
            Some(member)
        } else if member.kind() == "pair" {
            member.child_by_field_name("key")
        } else {
            None
        };
        let Some(key) = key else {
            slots.iter_mut().for_each(|slot| slot.unsupported = true);
            continue;
        };
        let Ok(raw) = key.utf8_text(source.as_bytes()) else {
            slots.iter_mut().for_each(|slot| slot.selected = None);
            return slots;
        };
        let decoded;
        let name = match key.kind() {
            "property_identifier" | "shorthand_property_identifier" if !raw.contains('\\') => raw,
            "string" => {
                let Some(value) = decode(raw) else {
                    slots.iter_mut().for_each(|slot| slot.unsupported = true);
                    continue;
                };
                decoded = value;
                &decoded
            }
            _ => {
                slots.iter_mut().for_each(|slot| slot.unsupported = true);
                continue;
            }
        };
        for (slot, wanted) in slots.iter_mut().zip(names) {
            if name == wanted {
                slot.observed = true;
                slot.unsupported |= shorthand || slot.selected.is_some();
                if !shorthand {
                    slot.selected = member.child_by_field_name("value");
                }
            }
        }
    }
    slots
}

fn target<'a>(
    authority: &'a TypeScriptAuthority,
    reference: Node<'_>,
) -> Option<&'a DeclarationId> {
    if !matches!(reference.kind(), "identifier" | "member_expression")
        || reference.child_by_field_name("optional_chain").is_some()
    {
        return None;
    }
    authority
        .value_reference_at(SourceSpan::new(reference.start_byte(), reference.end_byte()).ok()?)
}

pub(super) fn node_span(node: Node<'_>) -> Value {
    json!({"start_byte": node.start_byte(), "end_byte": node.end_byte()})
}
