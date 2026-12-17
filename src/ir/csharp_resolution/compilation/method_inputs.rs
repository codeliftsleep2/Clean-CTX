//! Parser-owned method attributes associated with their direct class member.

use super::{AttributeInput, MethodInput};
use crate::compression::capture_pipeline::CapEntry;
use crate::ir::csharp_resolution::CSharpSourceSpan;
use crate::ir::pipeline::CSharpDeclarationInputs;

pub(super) fn direct_methods(
    captures: &[CapEntry],
    owner: &CapEntry,
    declarations: &CSharpDeclarationInputs,
) -> Vec<MethodInput> {
    let mut roots = captures
        .iter()
        .filter(|capture| capture.name == "method.root" && contains(owner, capture))
        .filter(|capture| {
            !captures.iter().any(|nested| {
                matches!(
                    nested.name.as_str(),
                    "class.root" | "struct.root" | "record.root" | "interface.root"
                )
                    && nested.start_byte > owner.start_byte
                    && nested.end_byte < owner.end_byte
                    && contains(nested, capture)
            })
        })
        .collect::<Vec<_>>();
    roots.sort_by_key(|capture| capture.start_byte);
    roots
        .into_iter()
        .filter_map(|method| {
            let (_, name) = declarations
                .methods
                .get(&(method.start_byte, method.end_byte))?;
            Some(MethodInput {
                name: name.clone(),
                span: CSharpSourceSpan {
                    start_byte: method.start_byte,
                    end_byte: method.end_byte,
                },
                attributes: direct_method_attributes(captures, method, declarations),
            })
        })
        .collect()
}

fn direct_method_attributes(
    captures: &[CapEntry],
    method: &CapEntry,
    declarations: &CSharpDeclarationInputs,
) -> Vec<AttributeInput> {
    captures
        .iter()
        .filter(|capture| {
            capture.name == "csharp.method_attribute"
                && declarations
                    .attribute_owners
                    .get(&(capture.start_byte, capture.end_byte))
                    == Some(&(method.start_byte, method.end_byte))
        })
        .filter_map(|capture| {
            let raw = capture.raw_text.trim();
            let written = raw.split_once('(').map_or(raw, |(name, _)| name).trim();
            (!written.is_empty()).then(|| AttributeInput {
                written: written.to_string(),
                span: CSharpSourceSpan {
                    start_byte: capture.start_byte,
                    end_byte: capture.end_byte,
                },
                positional_string: declarations
                    .attribute_strings
                    .get(&(capture.start_byte, capture.end_byte))
                    .copied(),
                without_arguments: declarations
                    .attributes_without_arguments
                    .contains(&(capture.start_byte, capture.end_byte)),
                explicit_target: declarations
                    .explicitly_targeted_attributes
                    .contains(&(capture.start_byte, capture.end_byte))
                    && !declarations
                    .method_targeted_attributes
                    .contains(&(capture.start_byte, capture.end_byte)),
            })
        })
        .collect()
}

fn contains(owner: &CapEntry, nested: &CapEntry) -> bool {
    owner.start_byte <= nested.start_byte && nested.end_byte <= owner.end_byte
}
