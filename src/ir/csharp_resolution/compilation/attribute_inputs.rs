//! Index parser-owned attribute captures by their exact declaration.
use super::{AttributeInput, CSharpSourceSpan, WrittenAttributeMember};
use crate::compression::capture_pipeline::{CapEntry, CapturedNode};
use crate::ir::pipeline::CSharpDeclarationInputs;
use std::collections::{BTreeSet, HashMap};

pub(super) type AttributeCaptures =
    HashMap<(usize, usize, &'static str), BTreeSet<(usize, usize)>>;

pub(super) fn index_attribute_captures(
    captures: &[CapEntry],
    property_captures: &[CapturedNode],
    declarations: &CSharpDeclarationInputs,
) -> AttributeCaptures {
    let mut indexed = AttributeCaptures::new();
    let captures = captures.iter().map(|capture| {
        (capture.name.as_str(), capture.start_byte, capture.end_byte)
    });
    let properties = property_captures.iter()
        .filter(|capture| capture.name == "csharp.property_attribute")
        .map(|capture| {
            (capture.name.as_str(), capture.start_byte, capture.end_byte)
        });
    for (name, start_byte, end_byte) in captures.chain(properties) {
        let kind = match name {
            "csharp.class_attribute" => "csharp.class_attribute",
            "csharp.method_attribute" => "csharp.method_attribute",
            "csharp.property_attribute" => "csharp.property_attribute",
            _ => continue,
        };
        if let Some(&(start, end)) = declarations.attribute_owners.get(&(start_byte, end_byte)) {
            indexed.entry((start, end, kind)).or_default()
                .insert((start_byte, end_byte));
        }
    }
    indexed
}

pub(super) fn direct_attributes(
    captures: &AttributeCaptures,
    owner: (usize, usize),
    declarations: &CSharpDeclarationInputs,
    capture_name: &'static str,
    admitted_targets: &std::collections::HashSet<(usize, usize)>,
) -> Vec<AttributeInput> {
    captures
        .get(&(owner.0, owner.1, capture_name))
        .into_iter()
        .flatten()
        .filter_map(|&(start_byte, end_byte)| {
            let key = (start_byte, end_byte);
            let written = declarations.attribute_names.get(&key)?;
            (!written.is_empty()).then(|| AttributeInput {
                written: written.to_string(),
                span: CSharpSourceSpan { start_byte, end_byte },
                explicit_target: declarations
                    .explicitly_targeted_attributes
                    .contains(&key)
                    && !admitted_targets.contains(&key),
                positional_string: declarations
                    .attribute_strings
                    .get(&key)
                    .copied(),
                named_members: named_members(declarations, key),
                without_arguments: declarations
                    .attributes_without_arguments
                    .contains(&key),
                property_identity: None,
                type_operand: declarations.attribute_type_operands.get(&key).copied(),
            })
        })
        .collect()
}

pub(super) fn named_members(
    declarations: &CSharpDeclarationInputs,
    site: (usize, usize),
) -> Vec<WrittenAttributeMember> {
    declarations.attribute_members.get(&site).into_iter().flatten()
        .map(|(value, name)| WrittenAttributeMember {
            name: name.clone(),
            value: *value,
            string: declarations.attribute_member_strings.get(value).copied(),
        }).collect()
}
