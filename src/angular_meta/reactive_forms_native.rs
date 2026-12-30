//! Native nested construction and shape selection over the retained source tree.
use super::{
    ConstructionKind, FieldDecl, FieldKind, FormArtifact, FormDecl, GroupFields, ReactiveFormShape,
    bound::{self, ReceiverProofs},
    normalize_artifacts, ordered_group_fields, static_property_name,
    profile::Profile,
    validators::collect_native_validators,
};
use crate::ir::typescript_value_import_binding::ValueImportIndex;
use tree_sitter::Node;

pub(super) fn extract<'source, 'tree>(
    source: &'source str,
    root: Node<'tree>,
    imports: Option<&ValueImportIndex<'source, 'tree>>,
    profile: &Profile,
) -> Option<ReactiveFormShape> {
    let fallback;
    let imports = if let Some(imports) = imports.filter(|imports| imports.matches(source, root)) {
        imports
    } else {
        fallback = ValueImportIndex::new(bound::SOURCE_ID, source, root);
        &fallback
    };
    let mut evaluator = NativeShapes {
        source,
        root,
        imports,
        proofs: ReceiverProofs::new(),
        profile,
    };
    let candidates = bound::candidates(source, root, evaluator.imports, &mut evaluator.proofs, profile);
    let mut artifacts = Vec::new();
    let mut consumed_until = 0;
    for candidate in candidates {
        if candidate.expression.start_byte() < consumed_until {
            continue;
        }
        let Some(name) = root_name(source, candidate.expression) else {
            continue;
        };
        match candidate.kind {
            ConstructionKind::Group => artifacts.push(FormArtifact::Form(FormDecl {
                name,
                fields: evaluator.group(candidate.arguments),
            })),
            kind => {
                let (kind, validators) = evaluator.constructed(kind, candidate.arguments);
                artifacts.push(FormArtifact::Field(FieldDecl {
                    name,
                    kind,
                    validators,
                }));
            }
        }
        consumed_until = candidate.arguments.end_byte();
    }
    normalize_artifacts(&mut artifacts);
    (!artifacts.is_empty()).then_some(ReactiveFormShape { artifacts })
}

fn root_name(source: &str, expression: Node<'_>) -> Option<String> {
    let owner = expression.parent()?;
    let name = match owner.kind() {
        "variable_declarator" | "public_field_definition" => owner.child_by_field_name("name")?,
        "assignment_expression" => {
            let target = owner.child_by_field_name("left")?;
            match target.kind() {
                "identifier" => target,
                "member_expression" => target.child_by_field_name("property")?,
                _ => return None,
            }
        }
        _ => return None,
    };
    static_property_name(source.get(name.byte_range())?)
}

struct NativeShapes<'source, 'tree, 'operation> {
    source: &'source str,
    root: Node<'tree>,
    imports: &'operation ValueImportIndex<'source, 'tree>,
    proofs: ReceiverProofs<'source>,
    profile: &'operation Profile,
}

impl<'tree> NativeShapes<'_, 'tree, '_> {
    fn constructed(
        &mut self,
        kind: ConstructionKind,
        arguments: Node<'tree>,
    ) -> (FieldKind, Vec<String>) {
        match kind {
            ConstructionKind::Group => (FieldKind::Group(self.group(arguments)), Vec::new()),
            ConstructionKind::Array => (FieldKind::Array(self.array(arguments)), Vec::new()),
            ConstructionKind::Control => {
                let mut cursor = arguments.walk();
                let selected = arguments.named_children(&mut cursor)
                    .filter(|node| node.kind() != "comment")
                    .take_while(|node| node.kind() != "spread_element")
                    .skip(self.profile.validator_argument_start);
                (FieldKind::Control, collect_native_validators(self.source, selected, self.profile))
            }
        }
    }

    fn group(&mut self, arguments: Node<'tree>) -> Vec<FieldDecl> {
        let Some(object) = argument_at(arguments, self.profile.group_fields_argument)
            .filter(|node| node.kind() == "object") else {
            return Vec::new();
        };
        let mut selected = GroupFields::new();
        for (position, property) in object.named_children(&mut object.walk()).enumerate() {
            let Some((key, value)) = crate::meta_util::written_object_member(property) else {
                continue;
            };
            let Some(name) = self.source.get(key.byte_range())
                .and_then(static_property_name)
            else {
                continue;
            };
            let value = value.map(|value| (position, value));
            selected.entry(name).or_default().record(value);
        }
        ordered_group_fields(selected)
            .into_iter()
            .map(|(_, name, value)| self.field(name, value))
            .collect()
    }

    fn field(&mut self, name: String, value: Node<'tree>) -> FieldDecl {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| {
            counts.reactive_form_native_field_selections += 1
        });
        let (kind, validators) = if let Some(candidate) = bound::construction(
            self.source,
            self.root,
            value,
            self.imports,
            &mut self.proofs,
            self.profile,
        ) {
            self.constructed(candidate.kind, candidate.arguments)
        } else {
            // Written array shorthand is presentation evidence, independently
            // of whether the value resolves to any native constructor.
            (FieldKind::Control, self.tuple_validators(value))
        };
        FieldDecl {
            name,
            kind,
            validators,
        }
    }

    fn tuple_validators(&self, value: Node<'tree>) -> Vec<String> {
        let Some(array) = bound::unwrapped_expression(value).filter(|node| node.kind() == "array")
        else { return Vec::new() };
        let mut cursor = array.walk();
        let mut slot = 0;
        let start = self.profile.validator_argument_start;
        let operands = array.children(&mut cursor)
            .take_while(|node| node.kind() != "spread_element")
            .filter_map(|node| {
                if node.kind() == "," {
                    slot += 1;
                }
                (slot >= start && node.is_named() && node.kind() != "comment")
                    .then_some(node)
            });
        collect_native_validators(self.source, operands, self.profile)
    }

    fn array(&mut self, arguments: Node<'tree>) -> Vec<FieldDecl> {
        let Some(array) = argument_at(arguments, self.profile.array_elements_argument)
            .filter(|node| node.kind() == "array") else {
            return Vec::new();
        };
        let mut fields = Vec::new();
        for element in array.named_children(&mut array.walk()) {
            let Some(candidate) = bound::construction(
                self.source,
                self.root,
                element,
                self.imports,
                &mut self.proofs,
                self.profile,
            ) else {
                continue;
            };
            if candidate.kind == ConstructionKind::Group {
                super::merge_fields(&mut fields, self.group(candidate.arguments));
            }
        }
        fields
    }
}

fn argument_at(arguments: Node<'_>, index: usize) -> Option<Node<'_>> {
    let mut cursor = arguments.walk();
    let written = arguments.named_children(&mut cursor).filter(|node| node.kind() != "comment");
    crate::ir::invocation_evidence::exact_positional_iter(written, index, |node| {
        node.kind() == "spread_element"
    }).and_then(bound::unwrapped_expression)
}
