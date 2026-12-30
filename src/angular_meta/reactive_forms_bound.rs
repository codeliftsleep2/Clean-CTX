//! Source-scoped Reactive Forms constructors and builder calls.
use super::{
    ConstructionKind,
    profile::{Profile, Role},
};
use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_this_property_binding::{ReceiverDeclaration, receiver_declaration};
use crate::ir::typescript_type_import_binding::bind_type_reference_in_tree;
use crate::ir::typescript_value_import_binding::ValueImportIndex;
use std::collections::HashMap;
use tree_sitter::Node;

pub(super) const SOURCE_ID: &str = "reactive-forms-presentation";

pub(super) struct NativeCandidate<'tree> {
    pub(super) expression: Node<'tree>,
    pub(super) arguments: Node<'tree>,
    pub(super) kind: ConstructionKind,
}

/// Reuses exact receiver qualification only within one source/tree operation.
pub(super) type ReceiverProofs<'source> = HashMap<(usize, usize, &'source str), bool>;

pub(super) fn candidates<'source, 'tree>(
    source: &'source str,
    root: Node<'tree>,
    imports: &ValueImportIndex<'source, 'tree>,
    proofs: &mut ReceiverProofs<'source>,
    profile: &Profile,
) -> Vec<NativeCandidate<'tree>> {
    let mut candidates = Vec::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        pending.extend(node.named_children(&mut node.walk()));
        if !node.parent().is_some_and(|owner| match owner.kind() {
            "variable_declarator" | "public_field_definition" => {
                owner.child_by_field_name("value") == Some(node)
            }
            "assignment_expression" => owner.child_by_field_name("right") == Some(node),
            _ => false,
        }) {
            continue;
        }
        if let Some(candidate) = construction(source, root, node, imports, proofs, profile) {
            candidates.push(candidate);
        }
    }
    candidates.sort_by_key(|candidate| candidate.expression.start_byte());
    candidates
}

pub(super) fn construction<'source, 'tree>(
    source: &'source str,
    root: Node<'tree>,
    expression: Node<'tree>,
    imports: &ValueImportIndex<'source, 'tree>,
    proofs: &mut ReceiverProofs<'source>,
    profile: &Profile,
) -> Option<NativeCandidate<'tree>> {
    let node = unwrapped_expression(expression)?;
    let kind = match node.kind() {
        "new_expression" => constructor_kind(imports, node.child_by_field_name("constructor")?, profile),
        "call_expression" if !optional(node) => builder_kind(
            source,
            root,
            node.child_by_field_name("function")?,
            imports,
            proofs,
            profile,
        ),
        _ => None,
    }?;
    Some(NativeCandidate {
        expression,
        arguments: node.child_by_field_name("arguments")?,
        kind,
    })
}

pub(super) fn unwrapped_expression(mut node: Node<'_>) -> Option<Node<'_>> {
    while matches!(
        node.kind(),
        "parenthesized_expression"
            | "as_expression"
            | "satisfies_expression"
            | "non_null_expression"
    ) {
        node = node
            .named_children(&mut node.walk())
            .find(|child| child.kind() != "comment")?;
    }
    Some(node)
}

fn constructor_kind(
    imports: &ValueImportIndex<'_, '_>,
    callee: Node<'_>,
    profile: &Profile,
) -> Option<ConstructionKind> {
    let (module, name) = binding(imports, callee)?;
    if module != profile.module {
        return None;
    }
    match profile.role(name) {
        Some(Role::Constructor { shape, .. }) => Some(shape),
        _ => None,
    }
}

fn builder_kind<'source>(
    source: &'source str,
    root: Node<'_>,
    callee: Node<'_>,
    imports: &ValueImportIndex<'source, '_>,
    proofs: &mut ReceiverProofs<'source>,
    profile: &Profile,
) -> Option<ConstructionKind> {
    let bytes = source.as_bytes();
    let (mut receiver, method) = member(callee, bytes)?;
    let kind = match profile.role(method) {
        Some(Role::Method { shape }) => shape,
        _ => return None,
    };
    if let Some((object, property)) = member(receiver, bytes)
        && matches!(profile.role(property), Some(Role::BuilderMember))
    {
        receiver = object;
    }
    let (object, name) = member(receiver, bytes)?;
    if object.kind() != "this" {
        return None;
    }
    let mut owner = receiver.parent()?;
    loop {
        match owner.kind() {
            "class_declaration" | "abstract_class_declaration" => break,
            "function_expression"
            | "function_declaration"
            | "generator_function"
            | "generator_function_declaration" => return None,
            "method_definition" | "public_field_definition"
                if owner
                    .children(&mut owner.walk())
                    .any(|child| child.kind() == "static") =>
            {
                return None;
            }
            _ => {}
        }
        owner = owner.parent()?;
    }
    let proved = *proofs
        .entry((owner.start_byte(), owner.end_byte(), name))
        .or_insert_with(|| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| {
                counts.reactive_form_native_receiver_checks += 1
            });
            match receiver_declaration(owner, name, bytes) {
                Some(ReceiverDeclaration::Parameter(ty)) => bind_type_reference_in_tree(
                    SOURCE_ID, source, ty, root, true,
                )
                .is_some_and(|binding| {
                    binding.module_specifier() == profile.module
                        && builder_name(profile, binding.imported_symbol_name())
                }),
                Some(ReceiverDeclaration::Field(field)) => {
                    injected_builder(imports, field, profile).is_some()
                }
                None => false,
            }
        });
    proved.then_some(kind)
}

fn injected_builder(imports: &ValueImportIndex<'_, '_>, field: Node<'_>, profile: &Profile) -> Option<()> {
    if field.kind() != "public_field_definition"
        || field
            .children(&mut field.walk())
            .any(|child| child.kind() == "static")
    {
        return None;
    }
    let initializer = field.child_by_field_name("value")?;
    if initializer.kind() != "call_expression" || optional(initializer) {
        return None;
    }
    let (module, name) = binding(imports, initializer.child_by_field_name("function")?)?;
    let inject = super::inject_reference::identity();
    if module != inject.module || name != inject.name {
        return None;
    }
    let arguments = initializer.child_by_field_name("arguments")?;
    let mut cursor = arguments.walk();
    let mut args = arguments
        .named_children(&mut cursor)
        .filter(|arg| arg.kind() != "comment");
    let (module, name) = binding(imports, args.next()?)?;
    (args.next().is_none() && module == profile.module && builder_name(profile, name)).then_some(())
}

fn builder_name(profile: &Profile, name: &str) -> bool {
    matches!(profile.role(name), Some(Role::Builder { .. }))
}

fn binding<'source>(
    imports: &ValueImportIndex<'source, '_>,
    callee: Node<'_>,
) -> Option<(&'source str, &'source str)> {
    let span = SourceSpan::new(callee.start_byte(), callee.end_byte()).ok()?;
    imports.bind_callee(span, callee.kind() == "member_expression")
}

fn member<'tree, 'source>(
    node: Node<'tree>,
    bytes: &'source [u8],
) -> Option<(Node<'tree>, &'source str)> {
    if node.kind() != "member_expression" || optional(node) {
        return None;
    }
    Some((
        node.child_by_field_name("object")?,
        node.child_by_field_name("property")?
            .utf8_text(bytes)
            .ok()?,
    ))
}

fn optional(node: Node<'_>) -> bool {
    node.children(&mut node.walk())
        .any(|child| matches!(child.kind(), "optional_chain" | "?."))
}
