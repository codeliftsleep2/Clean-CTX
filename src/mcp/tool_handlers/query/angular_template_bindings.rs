//! Written element bindings joined to an already established declaration match.
use super::super::angular_host_exposure::{Bindings, template_bindings};
use crate::angular_meta::template_occurrences::patterns::WrittenBinding;
use crate::layers::meta::{
    canonical_endpoint::{CanonicalDeclaration, CanonicalEndpoint},
    semantic::EntityRef,
};
use crate::workspace::{index::WorkspaceIndex, scope::WorkspaceScope};
use serde_json::{Value, json};
use std::collections::HashMap;

pub(super) type Cache = HashMap<CanonicalDeclaration, Option<Bindings>>;

pub(super) fn attach(
    index: &WorkspaceIndex,
    candidate: &EntityRef,
    scope: Option<&WorkspaceScope>,
    (written, source): (&[WrittenBinding], &Value),
    cache: &mut Cache,
    evidence: &mut Value,
) {
    if written.is_empty() {
        return;
    }
    let (Some(CanonicalEndpoint::Declaration { declaration, .. }), Some(file)) =
        (candidate.canonical.as_ref(), candidate.file.as_deref())
    else {
        return;
    };
    let Some(bindings) = cache
        .entry(declaration.clone())
        .or_insert_with(|| template_bindings(index, declaration, file, scope))
        .as_ref()
    else {
        return;
    };
    let mut counts = HashMap::new();
    for binding in written {
        *counts
            .entry((binding.input, binding.name.as_str()))
            .or_insert(0usize) += 1;
    }
    let entries: Vec<_> = written
        .iter()
        .filter_map(|binding| {
            let resolved = bindings.resolve_template_name(binding.input, &binding.name)?;
            let mut item = json!({
                "direction": if binding.input { "input" } else { "output" },
                "public_name": binding.name, "span": binding.span,
            });
            match resolved {
                Ok(member) if counts[&(binding.input, binding.name.as_str())] == 1 => {
                    item["state"] = json!("established");
                    item["member"] = json!(member);
                }
                Ok(_) => {
                    item["state"] = json!("unresolved");
                    item["reason"] = json!("competing_template_bindings");
                }
                Err(reason) => {
                    item["state"] = json!("unresolved");
                    item["reason"] = json!(reason);
                }
            }
            Some(item)
        })
        .collect();
    if !entries.is_empty() {
        evidence["template_bindings"] = json!({
            "declaration": declaration, "source": source, "entries": entries,
        });
    }
}
