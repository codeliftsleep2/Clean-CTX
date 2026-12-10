//! Source-scoped Reactive Forms constructors and builder calls.
use super::{Candidate, ConstructionKind};
use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_this_property_binding::parameter_properties;
use crate::ir::typescript_type_import_binding::bind_type_reference_in_tree;
use crate::ir::typescript_value_import_binding::bind_value_callee_in_tree;
use tree_sitter::Node;

const SOURCE_ID: &str = "reactive-forms-presentation";

pub(super) fn candidates(source: &str) -> Option<Vec<Candidate>> {
    let tree = crate::compression::language::safe_typescript_language().and_then(|language| {
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&language).ok()?;
        parser.parse(source, None)
    })?;
    let root = tree.root_node();
    if root.has_error() {
        return None;
    }
    let mut candidates = Vec::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        pending.extend(node.named_children(&mut node.walk()));
        if !matches!(node.kind(), "new_expression" | "call_expression")
            || !node.parent().is_some_and(|owner| match owner.kind() {
                "variable_declarator" | "public_field_definition" => {
                    owner.child_by_field_name("value") == Some(node)
                }
                "assignment_expression" => owner.child_by_field_name("right") == Some(node),
                _ => false,
            })
        {
            continue;
        }
        let (Some(callee), Some(arguments)) = (
            node.child_by_field_name(if node.kind() == "new_expression" {
                "constructor"
            } else {
                "function"
            }),
            node.child_by_field_name("arguments"),
        ) else {
            continue;
        };
        let kind = if node.kind() == "new_expression" {
            constructor_kind(source, root, callee)
        } else if !optional(node) {
            builder_kind(source, root, callee)
        } else {
            None
        };
        let Some(kind) = kind else { continue };
        candidates.push(Candidate {
            start: node.start_byte(),
            open_paren: arguments.start_byte(),
            kind,
        });
    }
    Some(candidates)
}

fn constructor_kind(source: &str, root: Node<'_>, callee: Node<'_>) -> Option<ConstructionKind> {
    let (module, name) = binding(source, root, callee)?;
    if module != "@angular/forms" {
        return None;
    }
    match name.as_str() {
        "FormGroup" | "UntypedFormGroup" => Some(ConstructionKind::Group),
        "FormControl" | "UntypedFormControl" => Some(ConstructionKind::Control),
        "FormArray" | "UntypedFormArray" => Some(ConstructionKind::Array),
        _ => None,
    }
}

fn builder_kind(source: &str, root: Node<'_>, callee: Node<'_>) -> Option<ConstructionKind> {
    let bytes = source.as_bytes();
    let (mut receiver, method) = member(callee, bytes)?;
    let kind = match method {
        "group" => ConstructionKind::Group,
        "control" => ConstructionKind::Control,
        "array" => ConstructionKind::Array,
        _ => return None,
    };
    if let Some((object, "nonNullable")) = member(receiver, bytes) {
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
    let body = owner.child_by_field_name("body")?;
    let parameters = parameter_properties(owner, name, bytes);
    let mut matching = body
        .named_children(&mut body.walk())
        .filter(|node| {
            node.child_by_field_name("name")
                .and_then(|child| child.utf8_text(bytes).ok())
                == Some(name)
        })
        .collect::<Vec<_>>();
    let proved = match (parameters.as_slice(), matching.pop(), matching.is_empty()) {
        ([(_, Some(ty))], None, true) => {
            bind_type_reference_in_tree(SOURCE_ID, source, *ty, root, true).is_some_and(|binding| {
                binding.module_specifier() == "@angular/forms"
                    && builder_name(binding.imported_symbol_name())
            })
        }
        ([], Some(field), true) => injected_builder(source, root, field).is_some(),
        _ => false,
    };
    proved.then_some(kind)
}

fn injected_builder(source: &str, root: Node<'_>, field: Node<'_>) -> Option<()> {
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
    let (module, name) = binding(source, root, initializer.child_by_field_name("function")?)?;
    if module != "@angular/core" || name != "inject" {
        return None;
    }
    let arguments = initializer.child_by_field_name("arguments")?;
    let mut cursor = arguments.walk();
    let mut args = arguments
        .named_children(&mut cursor)
        .filter(|arg| arg.kind() != "comment");
    let (module, name) = binding(source, root, args.next()?)?;
    (args.next().is_none() && module == "@angular/forms" && builder_name(&name)).then_some(())
}

fn builder_name(name: &str) -> bool {
    matches!(
        name,
        "FormBuilder" | "UntypedFormBuilder" | "NonNullableFormBuilder"
    )
}

fn binding(source: &str, root: Node<'_>, callee: Node<'_>) -> Option<(String, String)> {
    let span = SourceSpan::new(callee.start_byte(), callee.end_byte()).ok()?;
    bind_value_callee_in_tree(
        SOURCE_ID,
        source,
        root,
        span,
        callee.kind() == "member_expression",
    )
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
