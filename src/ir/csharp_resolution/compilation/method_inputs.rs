//! Parser-owned method attributes associated with their direct class member.

use super::{MethodInput, attribute_inputs::{AttributeCaptures, direct_attributes}};
use crate::compression::capture_pipeline::CapEntry;
use crate::ir::csharp_resolution::CSharpSourceSpan;
use crate::ir::pipeline::CSharpDeclarationInputs;
use std::collections::HashMap;

type OwnerSpan = (usize, usize);

pub(super) fn index_methods(
    captures: &[CapEntry],
    declarations: &CSharpDeclarationInputs,
    attributes: &AttributeCaptures,
) -> HashMap<OwnerSpan, Vec<MethodInput>> {
    let mut roots = captures.iter().filter(|capture| {
        matches!(capture.name.as_str(),
            "class.root" | "struct.root" | "record.root" | "interface.root" | "method.root")
    })
        .collect::<Vec<_>>();
    roots.sort_by_key(|capture| (capture.start_byte, std::cmp::Reverse(capture.end_byte)));
    let mut owners: Vec<&CapEntry> = Vec::new();
    let mut methods = HashMap::<_, Vec<_>>::new();
    #[cfg(test)]
    let mut method_visits = 0;
    for root in roots {
        while owners.last().is_some_and(|owner| !contains(owner, root)) {
            owners.pop();
        }
        if root.name != "method.root" {
            owners.push(root);
            continue;
        }
        #[cfg(test)]
        {
            method_visits += 1;
        }
        let Some(owner) = owners.last().filter(|owner| owner.name == "class.root") else { continue };
        let key = (root.start_byte, root.end_byte);
        if let Some((_, name)) = declarations.methods.get(&key) {
            methods.entry((owner.start_byte, owner.end_byte)).or_default().push(MethodInput {
                name: name.clone(),
                span: CSharpSourceSpan {
                    start_byte: key.0,
                    end_byte: key.1,
                },
                attributes: direct_attributes(
                    attributes,
                    key,
                    declarations,
                    "csharp.method_attribute",
                    &declarations.method_targeted_attributes,
                ),
            });
        }
    }
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| {
        counts.csharp_method_owner_visits += method_visits;
    });
    methods
}

fn contains(owner: &CapEntry, nested: &CapEntry) -> bool {
    owner.start_byte <= nested.start_byte && nested.end_byte <= owner.end_byte
}
