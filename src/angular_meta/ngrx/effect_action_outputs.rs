//! Written direct RxJS map returns within an exact NgRx effect initializer.
use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_value_import_binding::{
    bind_named_value_import_in_tree, bind_namespace_value_import_in_tree,
};
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};
use std::collections::BTreeMap;
use tree_sitter::Node;

pub(super) fn project(
    file: &str,
    source: &str,
    root: Node<'_>,
    local_actions: &[String],
) -> Vec<SemanticEdge> {
    let mut effects = BTreeMap::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        pending.extend(node.named_children(&mut node.walk()));
        if !matches!(
            node.kind(),
            "public_field_definition" | "variable_declarator"
        ) {
            continue;
        }
        if !is_source_owned(node, root) {
            continue;
        }
        if let Some((owner, operators)) = effect_pipe(file, source, root, node) {
            effects
                .entry(owner)
                .and_modify(|entry| *entry = None)
                .or_insert(Some(operators));
        }
    }
    let mut result = Vec::new();
    for (owner, operators) in effects {
        let Some(operators) = operators else {
            continue;
        };
        for operator in operators.named_children(&mut operators.walk()) {
            let Some(callee) = returned_action(file, source, root, operator) else {
                continue;
            };
            let Some((action, layer)) = target(file, source, root, callee, local_actions) else {
                continue;
            };
            result.push(SemanticEdge {
                relation: SemanticRelation::ProducesAction,
                subject: EntityRef::new("ngrx", "Effect", owner),
                object: action,
                layer,
                call_evidence: None,
            });
        }
    }
    result
}

fn is_source_owned(node: Node<'_>, root: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    let Some(container) = parent.parent() else {
        return false;
    };
    let declaration = match (node.kind(), parent.kind(), container.kind()) {
        (
            "public_field_definition",
            "class_body",
            "class_declaration" | "abstract_class_declaration",
        ) => container,
        ("variable_declarator", "lexical_declaration", _)
            if parent
                .children(&mut parent.walk())
                .any(|child| child.kind() == "const") =>
        {
            parent
        }
        _ => return false,
    };
    declaration.parent().is_some_and(|owner| {
        owner == root || (owner.kind() == "export_statement" && owner.parent() == Some(root))
    })
}

fn effect_pipe<'tree, 'source>(
    file: &str,
    source: &'source str,
    root: Node<'tree>,
    declaration: Node<'tree>,
) -> Option<(&'source str, Node<'tree>)> {
    let owner = declaration.child_by_field_name("name")?;
    if !matches!(owner.kind(), "property_identifier" | "identifier") {
        return None;
    }
    let effect = declaration.child_by_field_name("value")?;
    let (callee, arguments) = call(effect)?;
    if !is_import(
        file,
        source,
        root,
        callee,
        &["@ngrx/effects"],
        "createEffect",
    ) {
        return None;
    }
    let callback = effect_callback(arguments, source)?;
    let (pipe, operators) = call(arrow_body(callback)?)?;
    let member = pipe.child_by_field_name("property")?;
    (pipe.kind() == "member_expression"
        && !has_optional_chain(pipe)
        && member.utf8_text(source.as_bytes()).ok()? == "pipe")
        .then_some((owner.utf8_text(source.as_bytes()).ok()?, operators))
}

fn returned_action<'tree>(
    file: &str,
    source: &str,
    root: Node<'tree>,
    operator: Node<'tree>,
) -> Option<Node<'tree>> {
    let (callee, arguments) = call(operator)?;
    if !is_import(
        file,
        source,
        root,
        callee,
        &["rxjs", "rxjs/operators"],
        "map",
    ) {
        return None;
    }
    let (action, _) = call(arrow_body(single_argument(arguments)?)?)?;
    Some(action)
}

fn target(
    file: &str,
    source: &str,
    root: Node<'_>,
    callee: Node<'_>,
    local_actions: &[String],
) -> Option<(EntityRef, &'static str)> {
    let reference = span(callee)?;
    if let Some(binding) =
        bind_named_value_import_in_tree(file, source, reference, true, true, root)
    {
        return Some((
            EntityRef::new("ngrx", "Action", binding.imported_name)
                .with_file(binding.module_specifier),
            super::super::direct_imports::REFINEMENT_LAYER,
        ));
    }
    if let Some(binding) = bind_namespace_value_import_in_tree(file, source, reference, true, root)
    {
        return Some((
            EntityRef::new("ngrx", "Action", binding.imported_name)
                .with_file(binding.module_specifier),
            super::super::direct_imports::REFINEMENT_LAYER,
        ));
    }
    let binding = crate::ir::typescript_identifier_binding::lookup_value_identifier_in_tree(
        file, source, reference, root,
    )
    .ok()??;
    let name = callee.utf8_text(source.as_bytes()).ok()?;
    let declaration = binding.declaration_span();
    let variable = root
        .named_descendant_for_byte_range(declaration.start_byte(), declaration.end_byte())?
        .parent()?;
    let statement = variable.parent()?;
    let container = statement.parent()?;
    if variable.kind() != "variable_declarator"
        || !(container == root
            || (container.kind() == "export_statement" && container.parent() == Some(root)))
    {
        return None;
    }
    local_actions
        .iter()
        .any(|candidate| candidate == name)
        .then(|| (EntityRef::new("ngrx", "Action", name), "ngrx"))
}

fn arrow_body(node: Node<'_>) -> Option<Node<'_>> {
    if node.kind() != "arrow_function" {
        return None;
    }
    let body = node.child_by_field_name("body")?;
    if body.kind() != "statement_block" {
        return Some(body);
    }
    let statement = single_argument(body)?;
    if statement.kind() != "return_statement" {
        return None;
    }
    single_argument(statement)
}

pub(super) fn is_import(
    file: &str,
    source: &str,
    root: Node<'_>,
    callee: Node<'_>,
    modules: &[&str],
    name: &str,
) -> bool {
    let Some(reference) = span(callee) else {
        return false;
    };
    let binding = if callee.kind() == "member_expression" {
        bind_namespace_value_import_in_tree(file, source, reference, false, root)
            .map(|binding| (binding.module_specifier, binding.imported_name))
    } else {
        bind_named_value_import_in_tree(file, source, reference, false, true, root)
            .map(|binding| (binding.module_specifier, binding.imported_name))
    };
    binding.is_some_and(|(module, imported)| modules.contains(&module.as_str()) && imported == name)
}

fn effect_callback<'tree>(arguments: Node<'tree>, source: &str) -> Option<Node<'tree>> {
    let mut cursor = arguments.walk();
    let mut entries = arguments
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment");
    let callback = entries.next()?;
    if let Some(options) = entries.next() {
        if options.kind() != "object" || entries.next().is_some() {
            return None;
        }
        let mut keys = std::collections::BTreeSet::new();
        for option in options
            .named_children(&mut options.walk())
            .filter(|node| node.kind() != "comment")
        {
            let key = option.child_by_field_name("key")?;
            let value = option.child_by_field_name("value")?;
            let key = key.utf8_text(source.as_bytes()).ok()?;
            if !keys.insert(key)
                || !match key {
                    "dispatch" => value.kind() == "true",
                    "functional" | "useEffectsErrorHandler" => {
                        matches!(value.kind(), "true" | "false")
                    }
                    _ => false,
                }
            {
                return None;
            }
        }
    }
    Some(callback)
}

fn single_argument(arguments: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = arguments.walk();
    let mut entries = arguments
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment");
    let entry = entries.next()?;
    entries.next().is_none().then_some(entry)
}

pub(super) fn call(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    if node.kind() != "call_expression" || has_optional_chain(node) {
        return None;
    }
    Some((
        node.child_by_field_name("function")?,
        node.child_by_field_name("arguments")?,
    ))
}

fn has_optional_chain(node: Node<'_>) -> bool {
    node.children(&mut node.walk())
        .any(|child| matches!(child.kind(), "optional_chain" | "?."))
}

fn span(node: Node<'_>) -> Option<SourceSpan> {
    SourceSpan::new(node.start_byte(), node.end_byte()).ok()
}
