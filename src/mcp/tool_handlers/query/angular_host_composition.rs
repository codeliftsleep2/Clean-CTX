//! Request-local reachability over the same proof used by direct host edges.
use super::angular_host_directives::{BindingCache, Hop, Scan, exposures, node_span, scan};
use crate::angular_meta::decorators::ClassKind;
use crate::ir::typescript_resolution::{DeclarationId, TypeScriptAuthority};
use crate::workspace::{index::WorkspaceIndex, scope::WorkspaceScope};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

struct Step<'a> {
    target: &'a DeclarationId,
    file: String,
    proof: &'a TypeScriptAuthority,
    reference: Value,
    exposures: Vec<(&'static str, Value)>,
}

enum Visit<'a> {
    Enter(Step<'a>),
    Exit(&'a DeclarationId),
}

pub(super) fn trace<'a>(
    index: &'a WorkspaceIndex,
    (authorities, bindings): (
        &mut HashMap<String, Option<&'a TypeScriptAuthority>>,
        &mut BindingCache,
    ),
    scope: Option<&WorkspaceScope>,
    owner: &'a DeclarationId,
    initial: &Scan<'a, '_>,
    (authority, source, root): (&'a TypeScriptAuthority, &str, tree_sitter::Node<'_>),
) -> Value {
    let direct: BTreeSet<_> = initial.hops.iter().map(|hop| hop.target).collect();
    let mut active = BTreeSet::from([owner]);
    let mut done = BTreeSet::new();
    let mut pending: Vec<_> = initial
        .hops
        .iter()
        .rev()
        .map(|hop| visit(index, bindings, hop, scope, (authority, source, root)))
        .collect();
    let mut path = Vec::<Step<'a>>::new();
    let mut snapshots = HashMap::new();
    let mut reached = Vec::new();
    let mut limitations = Vec::new();
    let mut aliases = Aliases::default();
    if initial.unresolved {
        limitations.push(issue("unresolved_direct_entries", owner));
    }
    while let Some(event) = pending.pop() {
        let step = match event {
            Visit::Exit(id) => {
                let _ = path.pop();
                active.remove(id);
                done.insert(id);
                continue;
            }
            Visit::Enter(step) => step,
        };
        let id = step.target;
        if scope.is_some_and(|scope| !scope.admits(&step.file)) {
            limitations.push(issue("target_outside_scope", id));
            continue;
        }
        if active.contains(id) {
            limitations.push(issue("cycle", id));
            continue;
        }
        aliases.observe(owner, &path, &step);
        if done.contains(id) {
            continue;
        }
        let proof = step.proof;
        active.insert(id);
        path.push(step);
        pending.push(Visit::Exit(id));
        if path.len() > 1 && !direct.contains(id) {
            reached.push(json!({
                "target": identity(id),
                "path": path_evidence(owner, path.iter()),
            }));
        }
        let snapshot = if id.source == owner.source {
            Some((source, root))
        } else {
            snapshots
                .entry(&proof.source)
                .or_insert_with(|| read_snapshot(proof))
                .as_ref()
                .map(|(source, tree)| (source.as_str(), tree.root_node()))
        };
        let Some((source, root)) = snapshot else {
            limitations.push(issue("target_snapshot_unavailable", id));
            continue;
        };
        let next = scan(
            index,
            authorities,
            proof,
            source,
            root,
            id,
            ClassKind::Directive,
        );
        if next.unresolved {
            limitations.push(issue("unresolved_direct_entries", id));
        }
        pending.extend(
            next.hops
                .iter()
                .rev()
                .map(|hop| visit(index, bindings, hop, scope, (proof, source, root))),
        );
    }
    let mut result = json!({
        "owner": identity(owner),
        "state": if limitations.is_empty() {"observed"} else {"partial"},
        "indirect_targets": reached,
        "limitations": limitations,
    });
    aliases.finish(&mut result);
    result
}

fn visit<'a>(
    index: &WorkspaceIndex,
    bindings: &mut BindingCache,
    hop: &Hop<'a, '_>,
    scope: Option<&WorkspaceScope>,
    snapshot: (&TypeScriptAuthority, &str, tree_sitter::Node<'_>),
) -> Visit<'a> {
    Visit::Enter(Step {
        target: hop.target,
        file: hop.file.clone(),
        proof: hop.proof,
        reference: node_span(hop.reference),
        exposures: if scope.is_none_or(|scope| scope.admits(&hop.file)) {
            exposures(index, bindings, hop, scope, snapshot)
        } else {
            Vec::new()
        },
    })
}

fn path_evidence<'a, 'step>(
    owner: &'a DeclarationId,
    path: impl Iterator<Item = &'step Step<'a>>,
) -> Vec<Value>
where
    'a: 'step,
{
    path.scan(owner, |from, step| {
        let hop = json!({
            "owner": identity(from),
            "target": identity(step.target),
            "reference_span": step.reference,
        });
        *from = step.target;
        Some(hop)
    })
    .collect()
}

#[derive(Default)]
struct Aliases {
    indirect: Vec<Value>,
    bindings: BTreeMap<(&'static str, String), AliasGroup>,
}

struct AliasGroup {
    member: Value,
    names: BTreeSet<String>,
    indirect: bool,
}

impl Aliases {
    fn observe<'a>(&mut self, owner: &'a DeclarationId, path: &[Step<'a>], step: &Step<'a>) {
        for (direction, exposure) in &step.exposures {
            let indirect = !path.is_empty();
            if indirect {
                self.indirect.push(json!({
                    "direction": direction,
                    "path": path_evidence(owner, path.iter().chain(std::iter::once(step))),
                    "exposure": exposure,
                }));
            }
            if let Some(entries) = exposure["entries"].as_array() {
                for entry in entries
                    .iter()
                    .filter(|entry| entry["state"] == "established")
                {
                    let member = &entry["member"];
                    let Some(alias) = entry["exposed"].as_str() else {
                        continue;
                    };
                    let group = self
                        .bindings
                        .entry((*direction, member.to_string()))
                        .or_insert_with(|| AliasGroup {
                            member: member.clone(),
                            names: BTreeSet::new(),
                            indirect: false,
                        });
                    group.names.insert(alias.to_owned());
                    group.indirect |= indirect;
                }
            }
        }
    }

    fn finish(self, result: &mut Value) {
        if self.indirect.is_empty() {
            return;
        }
        result["indirect_exposures"] = json!(self.indirect);
        let conflicts: Vec<_> = self.bindings.into_iter()
            .filter(|(_, group)| group.indirect && group.names.len() > 1)
            .map(|((direction, _), group)| {
                json!({"direction": direction, "member": group.member, "exposed_names": group.names})
            })
            .collect();
        if !conflicts.is_empty() {
            result["alias_conflicts"] = json!(conflicts);
        }
    }
}

fn read_snapshot(proof: &TypeScriptAuthority) -> Option<(String, tree_sitter::Tree)> {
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
    Some((source, tree))
}

fn identity(id: &DeclarationId) -> Value {
    json!({
        "name":id.name, "file":id.source, "source_hash":id.source_hash,
        "span":{"start_byte":id.start,"end_byte":id.end},
    })
}

fn issue(code: &str, owner: &DeclarationId) -> Value {
    json!({"code": code, "declaration": identity(owner)})
}
