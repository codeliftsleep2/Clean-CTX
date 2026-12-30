//! Structured C# declaration identity and Class base-list lowering.

use super::{CapturedNode, CoreOp, PassContext};
use std::collections::{BTreeMap, HashMap, HashSet};

type ByteRange = (usize, usize);
type AttributeMembers = HashMap<ByteRange, BTreeMap<ByteRange, String>>;

/// Compilation-local source declarations, recorded before provenance is projected away.
#[derive(Debug, Default)]
pub(crate) struct CSharpDeclarationInputs {
    pub methods: HashMap<(usize, usize), (String, String)>,
    pub type_arities: HashMap<(usize, usize), usize>,
    pub attribute_strings: HashMap<(usize, usize), (usize, usize)>,
    pub attribute_type_operands: HashMap<ByteRange, ByteRange>,
    pub attribute_members: AttributeMembers,
    pub attribute_member_strings: HashMap<ByteRange, ByteRange>,
    pub attributes_without_arguments: HashSet<(usize, usize)>,
    pub explicitly_targeted_attributes: HashSet<(usize, usize)>,
    pub method_targeted_attributes: HashSet<(usize, usize)>,
    pub type_targeted_attributes: HashSet<(usize, usize)>,
    pub property_targeted_attributes: HashSet<(usize, usize)>,
    pub field_targeted_attributes: HashSet<(usize, usize)>,
    pub attribute_names: HashMap<ByteRange, String>,
    pub attribute_owners: HashMap<(usize, usize), (usize, usize)>,
    pub property_captures: Vec<CapturedNode>,
    #[cfg(feature = "dotnet")]
    pub compilation_unit: Option<crate::ir::csharp_resolution::CSharpCompilationUnit>,
}

impl CSharpDeclarationInputs {
    pub(super) fn prepare_captures(&mut self, captures: &mut Vec<CapturedNode>) {
        #[cfg(feature = "dotnet")]
        {
            self.compilation_unit = None;
        }
        apply_csharp_declaration_names(captures);
        self.collect_type_arities(captures);
        self.collect_attribute_evidence(captures);
        self.property_captures = captures
            .extract_if(.., |capture| {
                capture.name.starts_with("csharp.property_")
                    || capture.name.starts_with("csharp.field_")
                    || matches!(capture.name.as_str(), "csharp.generic_class" | "csharp.class_type_parameter")
            })
            .collect();
        captures.retain(|capture| {
            !capture.name.starts_with("csharp.attribute_string")
                && !capture.name.starts_with("csharp.attribute_type_operand")
                && !capture.name.starts_with("csharp.attribute_member_")
                && capture.name != "csharp.attribute_explicit_target"
                && capture.name != "csharp.attribute_method_target"
                && capture.name != "csharp.attribute_type_target"
                && capture.name != "csharp.attribute_property_target"
                && capture.name != "csharp.attribute_field_target"
                && capture.name != "csharp.attribute_name_owner"
                && capture.name != "csharp.attribute_without_arguments"
                && capture.name != "_attribute_arguments"
                && capture.name != "csharp.method_attribute_owner"
                && capture.name != "csharp.class_attribute_owner"
        });
    }

    pub(super) fn collect_attribute_evidence(&mut self, captures: &[CapturedNode]) {
        self.attribute_owners.clear();
        self.attribute_strings.clear();
        self.attribute_type_operands.clear();
        self.attribute_members.clear();
        self.attribute_member_strings.clear();
        self.attributes_without_arguments.clear();
        self.explicitly_targeted_attributes.clear();
        self.method_targeted_attributes.clear();
        self.type_targeted_attributes.clear();
        self.property_targeted_attributes.clear();
        self.field_targeted_attributes.clear();
        self.attribute_names.clear();

        // Query match identities link each payload to its parser-owned declaration.
        let owners: HashMap<_, _> = captures
            .iter()
            .filter(|cap| {
                matches!(
                    cap.name.as_str(),
                    "csharp.method_attribute_owner"
                        | "csharp.class_attribute_owner"
                        | "csharp.property_attribute_owner"
                        | "csharp.attribute_name_owner"
                        | "csharp.attribute_string_owner"
                        | "csharp.attribute_type_operand_owner"
                        | "csharp.attribute_member_owner"
                        | "csharp.attribute_member_string_owner"
                )
            })
            .map(|cap| (cap.match_index, (cap.start_byte, cap.end_byte)))
            .collect();
        let member_names: HashMap<_, _> = captures.iter()
            .filter(|capture| capture.name == "csharp.attribute_member_name")
            .map(|capture| (capture.match_index, capture.raw_text.as_str()))
            .collect();

        for cap in captures {
            let span = (cap.start_byte, cap.end_byte);
            match cap.name.as_str() {
                "csharp.method_attribute" | "csharp.class_attribute" | "csharp.property_attribute" => {
                    if let Some(&owner) = owners.get(&cap.match_index) {
                        self.attribute_owners.insert(span, owner);
                    }
                }
                "csharp.attribute_name" => {
                    if let Some(&owner) = owners.get(&cap.match_index) {
                        self.attribute_names.insert(owner, cap.raw_text.clone());
                    }
                }
                "csharp.attribute_string" | "csharp.attribute_string_empty" => {
                    if let Some(&owner) = owners.get(&cap.match_index) {
                        let literal = if cap.name == "csharp.attribute_string_empty" {
                            (cap.start_byte + 1, cap.end_byte - 1)
                        } else {
                            span
                        };
                        self.attribute_strings.insert(owner, literal);
                    }
                }
                "csharp.attribute_without_arguments" => {
                    self.attributes_without_arguments.insert(span);
                }
                "csharp.attribute_type_operand" => {
                    if let Some(&owner) = owners.get(&cap.match_index) {
                        self.attribute_type_operands.insert(owner, span);
                    }
                }
                "csharp.attribute_member_value" => {
                    if let (Some(&owner), Some(&name)) =
                        (owners.get(&cap.match_index), member_names.get(&cap.match_index))
                    {
                        self.attribute_members.entry(owner).or_default()
                            .entry(span).or_insert_with(|| name.trim_start_matches('@').to_owned());
                    }
                }
                "csharp.attribute_member_string" => {
                    if let Some(&owner) = owners.get(&cap.match_index) {
                        self.attribute_member_strings.insert(owner, span);
                    }
                }
                "csharp.attribute_member_string_empty" => {
                    self.attribute_member_strings.insert(span, (span.0 + 1, span.1 - 1));
                }
                "csharp.attribute_explicit_target" => {
                    self.explicitly_targeted_attributes.insert(span);
                }
                "csharp.attribute_method_target" => {
                    self.method_targeted_attributes.insert(span);
                }
                "csharp.attribute_type_target" => {
                    self.type_targeted_attributes.insert(span);
                }
                "csharp.attribute_property_target" => {
                    self.property_targeted_attributes.insert(span);
                }
                "csharp.attribute_field_target" => {
                    self.field_targeted_attributes.insert(span);
                }
                _ => {}
            }
        }
    }

    fn collect_type_arities(&mut self, captures: &[CapturedNode]) {
        self.type_arities.clear();
        let owners: HashMap<_, _> = captures
            .iter()
            .filter(|cap| matches!(cap.name.as_str(), "csharp.generic_class" | "csharp.property_scope_owner"))
            .map(|cap| (cap.match_index, (cap.start_byte, cap.end_byte)))
            .collect();
        let mut parameters = std::collections::HashSet::new();
        for parameter in captures
            .iter()
            .filter(|cap| matches!(cap.name.as_str(), "csharp.class_type_parameter" | "csharp.property_scope_parameter"))
        {
            let Some(&span) = owners.get(&parameter.match_index) else {
                continue;
            };
            if parameters.insert((span, parameter.start_byte, parameter.end_byte)) {
                *self.type_arities.entry(span).or_default() += 1;
            }
        }
    }
}

const CSHARP_TYPE_ROOTS: [&str; 5] = [
    "class.root",
    "interface.root",
    "struct.root",
    "enum.root",
    "record.root",
];

pub(super) fn apply_csharp_declaration_names(captures: &mut [CapturedNode]) {
    let names: Vec<(String, String, usize, usize)> = captures
        .iter()
        .filter_map(|capture| {
            csharp_root_for_name_capture(&capture.name).map(|root| {
                (
                    root.to_string(),
                    capture.raw_text.clone(),
                    capture.start_byte,
                    capture.end_byte,
                )
            })
        })
        .collect();

    for root in captures
        .iter_mut()
        .filter(|capture| CSHARP_TYPE_ROOTS.contains(&capture.name.as_str()))
    {
        if let Some((_, name, _, _)) = names
            .iter()
            .filter(|(kind, _, start, end)| {
                kind == &root.name && root.start_byte <= *start && *end <= root.end_byte
            })
            .min_by_key(|(_, _, start, _)| *start)
        {
            root.text = name.clone();
        }
    }
}

fn csharp_root_for_name_capture(capture: &str) -> Option<&'static str> {
    match capture {
        "csharp.class_name" => Some("class.root"),
        "csharp.interface_name" => Some("interface.root"),
        "csharp.struct_name" => Some("struct.root"),
        "csharp.enum_name" => Some("enum.root"),
        "csharp.record_name" => Some("record.root"),
        _ => None,
    }
}

pub(super) fn emit_csharp_class_base_type(
    state: &mut PassContext,
    base_type: &CapturedNode,
    captures: &[CapturedNode],
    class_owners: &HashMap<(usize, usize), String>,
) {
    let Some(owner) = nearest_csharp_type_root(captures, base_type) else {
        return;
    };
    if owner.name != "class.root" {
        return;
    }
    let Some(owner_id) = class_owners.get(&(owner.start_byte, owner.end_byte)) else {
        return;
    };
    let written_type = base_type.raw_text.trim();
    if written_type.is_empty() {
        return;
    }
    let first = captures
        .iter()
        .filter(|candidate| candidate.name == "csharp.base_type")
        .filter(|candidate| {
            nearest_csharp_type_root(captures, candidate).is_some_and(|candidate_owner| {
                candidate_owner.start_byte == owner.start_byte
                    && candidate_owner.end_byte == owner.end_byte
            })
        })
        .min_by_key(|candidate| candidate.start_byte)
        .is_some_and(|candidate| {
            candidate.start_byte == base_type.start_byte && candidate.end_byte == base_type.end_byte
        });

    if first {
        state.instructions.push(CoreOp::BaseTypeRef(
            owner_id.clone(),
            written_type.to_string(),
        ));
        dispatch_synthetic_csharp_base(state, "csharp.class_base_type", written_type);
    } else {
        let target = state
            .layer_context
            .symbol_table
            .alias_for(written_type)
            .map(str::to_string)
            .unwrap_or_else(|| written_type.to_string());
        state
            .instructions
            .push(CoreOp::Implements(owner_id.clone(), target));
        dispatch_synthetic_csharp_base(state, "csharp.class_interface_type", written_type);
    }
}

fn nearest_csharp_type_root<'a>(
    captures: &'a [CapturedNode],
    capture: &CapturedNode,
) -> Option<&'a CapturedNode> {
    captures
        .iter()
        .filter(|candidate| {
            CSHARP_TYPE_ROOTS.contains(&candidate.name.as_str())
                && candidate.start_byte <= capture.start_byte
                && capture.end_byte <= candidate.end_byte
        })
        .min_by_key(|candidate| candidate.end_byte - candidate.start_byte)
}

fn dispatch_synthetic_csharp_base(state: &mut PassContext, capture_name: &str, written: &str) {
    for layer in state.language_layers.iter_mut() {
        state.instructions.extend(layer.process_capture(
            capture_name,
            written,
            &mut state.layer_context,
        ));
    }
}
