//! Request-local, fully proved directive base chains for written host exposure.

use super::{Bindings, Family, collect};
use crate::angular_meta::decorators::ClassKind;
use crate::ir::typescript_resolution::{DeclarationId, TypeScriptAuthority};
use crate::mcp::tool_handlers::query::{
    angular_host_directives::node_span,
    angular_query_inheritance::{
        Snapshots, admitted_base, base_reference, child_of_kind, identity, shadow_names, snapshot,
    },
};
use crate::workspace::{index::WorkspaceIndex, scope::WorkspaceScope};
use serde_json::json;
use std::collections::BTreeSet;
use tree_sitter::Node;

pub(super) fn append(
    index: &WorkspaceIndex,
    proof: &TypeScriptAuthority,
    target: &DeclarationId,
    source: (&str, Node<'_>),
    scope: Option<&WorkspaceScope>,
    bindings: &mut Bindings,
) {
    let Some(inherited) = collect_chain(index, proof, target, source, scope) else {
        return;
    };
    add_family(&mut bindings.inputs, inherited.inputs);
    add_family(&mut bindings.outputs, inherited.outputs);
    bindings.inheritance_path = inherited.inheritance_path;
}

fn collect_chain<'a>(
    index: &'a WorkspaceIndex,
    origin: &'a TypeScriptAuthority,
    target: &'a DeclarationId,
    source: (&str, Node<'_>),
    scope: Option<&WorkspaceScope>,
) -> Option<Bindings> {
    if scope.is_some_and(|scope| {
        !target
            .source
            .to_str()
            .is_some_and(|file| scope.admits(file))
    }) {
        return None;
    }
    let mut staged = Bindings::default();
    let mut snapshots = Snapshots::new();
    let mut visited = BTreeSet::from([target]);
    let mut shadowed = BTreeSet::new();
    let mut current = (origin, target);
    let mut file = None;
    loop {
        let (proof, id) = current;
        let (text, root) = snapshot(origin, source, proof, &mut snapshots)?;
        let class = root
            .named_descendant_for_byte_range(id.start, id.end)
            .filter(|class| class.start_byte() == id.start && class.end_byte() == id.end)?;
        let names = shadow_names(class, text)?;
        if let Some(file) = file.as_deref() {
            let level = staged.inheritance_path.len();
            let direct = collect(index, proof, id, file, text, root, true);
            stage_family(&mut staged.inputs, direct.inputs, &shadowed, level);
            stage_family(&mut staged.outputs, direct.outputs, &shadowed, level);
        }
        let Some(extends) = child_of_kind(class, "class_heritage")
            .and_then(|heritage| child_of_kind(heritage, "extends_clause"))
        else {
            return Some(staged);
        };
        shadowed.extend(names);
        let (base, site) = base_reference(proof, extends)?;
        if !visited.insert(base) {
            return None;
        }
        let (base_proof, _, base_owner) =
            admitted_base(index, proof, base, ClassKind::Directive, scope).ok()?;
        file = Some(base_owner.file?);
        staged.inheritance_path.push(json!({
            "owner": identity(id), "base": identity(base), "base_reference_span": node_span(site),
        }));
        current = (base_proof, base);
    }
}

fn stage_family(staged: &mut Family, mut level: Family, shadowed: &BTreeSet<String>, depth: usize) {
    staged.incomplete |= level.incomplete;
    if staged.incomplete {
        return;
    }
    staged.unresolved_names.extend(level.unresolved_names);
    for (public, members) in level.members {
        for member in members {
            if shadowed.contains(&member.name) {
                staged.shadowed.insert(public.clone());
            } else {
                if let Some(metadata) = level.metadata.remove(&member) {
                    staged.metadata.insert(member.clone(), metadata);
                }
                staged.inherited_depth.insert(member.clone(), depth);
                staged.record(member, Some(public.clone()));
            }
        }
    }
}

fn add_family(direct: &mut Family, inherited: Family) {
    if inherited.incomplete {
        return;
    }
    direct.shadowed.extend(inherited.shadowed);
    direct.unresolved_names.extend(inherited.unresolved_names);
    direct.metadata.extend(inherited.metadata);
    direct.inherited_depth.extend(inherited.inherited_depth);
    for (public, members) in inherited.members {
        for member in members {
            direct.record(member, Some(public.clone()));
        }
    }
}
