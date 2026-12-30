//! Candidate refinement for exact direct-relative imported Action references.

use super::factory_profile::{Profile, Role};
use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_value_import_binding::ValueImportIndex;
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};
use std::collections::BTreeMap;
use std::collections::{BTreeSet, HashMap};

#[cfg(feature = "angular")]
#[path = "effect_action_outputs.rs"]
mod effect_outputs;

#[derive(Default)]
struct ActionBindings {
    resolved: Vec<(SemanticRelation, String, String, String)>,
    imported_names: BTreeSet<String>,
    namespaces: BTreeSet<String>,
    declarations: Vec<String>,
    outputs: Vec<SemanticEdge>,
    unresolved: HashMap<SemanticRelation, BTreeSet<String>>,
}

#[cfg(feature = "angular")]
pub(crate) fn refine_candidates(
    source_id: &str,
    source: &str,
    mut edges: Vec<SemanticEdge>,
    class_actions: &[super::legacy::ClassActionEvidence],
    tree: Option<&tree_sitter::Tree>,
    imports: Option<&ValueImportIndex<'_, '_>>,
    profile: &Profile,
) -> Vec<SemanticEdge> {
    let bindings = action_bindings(source_id, source, tree, imports, profile);
    edges.retain(|edge| {
        edge.relation != SemanticRelation::ProducesAction
            && (edge.relation != SemanticRelation::Defines
                || edge.subject.domain != "ngrx"
                || edge.subject.entity_type != "Action"
                || class_actions
                    .iter()
                    .any(|decl| decl.name == edge.subject.name))
    });
    edges.extend(bindings.outputs);
    edges.extend(bindings.declarations.iter().map(|name| {
        let action = EntityRef::new("ngrx", "Action", name);
        SemanticEdge {
            relation: SemanticRelation::Defines,
            subject: action.clone(),
            object: action,
            layer: "ngrx",
            call_evidence: None,
        }
    }));
    edges
        .into_iter()
        .filter_map(|mut edge| {
            let action = match edge.relation {
                SemanticRelation::Dispatches | SemanticRelation::HandlesAction => &mut edge.object,
                SemanticRelation::TriggersReducer => &mut edge.subject,
                _ => return Some(edge),
            };
            if bindings
                .unresolved
                .get(&edge.relation)
                .is_some_and(|names| names.contains(&action.name))
            {
                return None;
            }
            if let Some((_, _, imported_name, module)) =
                bindings
                    .resolved
                    .iter()
                    .find(|(relation, written_name, _, _)| {
                        *relation == edge.relation && *written_name == action.name
                    })
            {
                action.name.clone_from(imported_name);
                action.file = Some(module.clone());
                edge.layer = super::direct_imports::REFINEMENT_LAYER;
            } else if bindings.imported_names.contains(&action.name)
                || action
                    .name
                    .split_once('.')
                    .is_some_and(|(namespace, _)| bindings.namespaces.contains(namespace))
            {
                return None;
            }
            Some(edge)
        })
        .collect()
}

#[cfg(feature = "angular")]
fn action_bindings(
    source_id: &str,
    source: &str,
    tree: Option<&tree_sitter::Tree>,
    shared: Option<&ValueImportIndex<'_, '_>>,
    profile: &Profile,
) -> ActionBindings {
    if let Some(tree) = tree {
        let root = tree.root_node();
        if let Some(imports) =
            shared.filter(|imports| imports.matches_owner(source_id, source, root))
        {
            return bindings_in_tree(source_id, source, root, imports, profile);
        }
        let imports = ValueImportIndex::new(source_id, source, root);
        return bindings_in_tree(source_id, source, root, &imports, profile);
    }
    let Some(language) = crate::compression::language::safe_typescript_language() else {
        return ActionBindings::default();
    };
    let mut parser = tree_sitter::Parser::new();
    if parser.set_language(&language).is_err() {
        return ActionBindings::default();
    }
    let Some(tree) = parser.parse(source, None) else {
        return ActionBindings::default();
    };
    let root = tree.root_node();
    let imports = ValueImportIndex::new(source_id, source, root);
    bindings_in_tree(source_id, source, root, &imports, profile)
}

fn bindings_in_tree(
    source_id: &str,
    source: &str,
    root: tree_sitter::Node<'_>,
    imports: &ValueImportIndex<'_, '_>,
    profile: &Profile,
) -> ActionBindings {
    if root.has_error() {
        return ActionBindings::default();
    }
    let mut occurrences = Vec::new();
    collect_action_occurrences(root, source.as_bytes(), &mut occurrences, profile);
    let mut result = ActionBindings::default();
    result.declarations = action_declarations(source, root, imports, profile);
    result.outputs =
        effect_outputs::project(source_id, source, root, imports, &result.declarations, profile);
    collect_imported_names(
        root,
        source.as_bytes(),
        &mut result.imported_names,
        &mut result.namespaces,
    );
    for (relation, node) in occurrences {
        let Ok(written_name) = node.utf8_text(source.as_bytes()) else {
            continue;
        };
        let imported = result.imported_names.contains(written_name)
            || written_name
                .split_once('.')
                .is_some_and(|(namespace, _)| result.namespaces.contains(namespace.trim()));
        if !imported {
            continue;
        }
        if !proved_action_operator(imports, node, relation, profile) {
            result
                .unresolved
                .entry(relation)
                .or_default()
                .insert(written_name.to_owned());
            continue;
        }
        let Ok(span) = SourceSpan::new(node.start_byte(), node.end_byte()) else {
            continue;
        };
        if let Some(binding) = imports.bind_named(span, true, true) {
            let item = (
                relation,
                binding.local_name,
                binding.imported_name,
                binding.module_specifier,
            );
            if !result.resolved.contains(&item) {
                result.resolved.push(item);
            }
            continue;
        }
        let Some(binding) = imports.bind_namespace(span, true) else {
            result
                .unresolved
                .entry(relation)
                .or_default()
                .insert(written_name.to_owned());
            continue;
        };
        let item = (
            relation,
            format!("{}.{}", binding.namespace_name, binding.imported_name),
            binding.imported_name,
            binding.module_specifier,
        );
        if !result.resolved.contains(&item) {
            result.resolved.push(item);
        }
    }
    result
}

#[cfg(feature = "angular")]
fn proved_action_operator(
    imports: &crate::ir::typescript_value_import_binding::ValueImportIndex<'_, '_>,
    argument: tree_sitter::Node<'_>,
    relation: SemanticRelation,
    profile: &Profile,
) -> bool {
    let (operator_role, factory) = match relation {
        SemanticRelation::HandlesAction => (Role::EffectActionFilter, Role::Effect),
        SemanticRelation::TriggersReducer => (Role::ReducerHandler, Role::Reducer),
        // The existing dispatch producer owns Store receiver eligibility.
        _ => return true,
    };
    let Some(operator_call) = argument.parent().and_then(|args| args.parent()) else {
        return false;
    };
    let Some((operator, _)) = effect_outputs::call(operator_call) else {
        return false;
    };
    if !effect_outputs::has_import_role(imports, operator, operator_role, profile) {
        return false;
    }
    let owner = if relation == SemanticRelation::TriggersReducer {
        first_argument_owner(operator_call, false)
    } else {
        effect_factory_owner(operator_call)
    };
    owner
        .and_then(effect_outputs::call)
        .is_some_and(|(callee, _)| {
            super::selector_declarations::factory_import_with_profile(imports, callee, factory, profile).is_some()
        })
}

#[cfg(feature = "angular")]
fn first_argument_owner(node: tree_sitter::Node<'_>, first: bool) -> Option<tree_sitter::Node<'_>> {
    let arguments = node
        .parent()
        .filter(|parent| parent.kind() == "arguments")?;
    let first_argument = arguments
        .named_children(&mut arguments.walk())
        .find(|child| child.kind() != "comment")?;
    let owner = arguments
        .parent()
        .filter(|owner| owner.kind() == "call_expression")?;
    (owner.child_by_field_name("arguments") == Some(arguments) && first == (first_argument == node))
        .then_some(owner)
}

#[cfg(feature = "angular")]
fn effect_factory_owner(node: tree_sitter::Node<'_>) -> Option<tree_sitter::Node<'_>> {
    let mut current = node.parent();
    while let Some(ancestor) = current {
        match ancestor.kind() {
            "arrow_function" => {
                if let Some(owner) = first_argument_owner(ancestor, true)
                    && owner.parent().is_some_and(|declaration| {
                        matches!(
                            declaration.kind(),
                            "variable_declarator" | "public_field_definition"
                        ) && declaration.child_by_field_name("value") == Some(owner)
                    })
                {
                    return Some(owner);
                }
            }
            "function_expression"
            | "function_declaration"
            | "method_definition"
            | "generator_function"
            | "generator_function_declaration" => return None,
            _ => {}
        }
        current = ancestor.parent();
    }
    None
}

#[cfg(feature = "angular")]
fn action_declarations(
    source: &str,
    root: tree_sitter::Node<'_>,
    imports: &crate::ir::typescript_value_import_binding::ValueImportIndex<'_, '_>,
    profile: &Profile,
) -> Vec<String> {
    let mut declarations = BTreeMap::new();
    for statement in root.named_children(&mut root.walk()) {
        let declaration = if statement.kind() == "export_statement" {
            statement.child_by_field_name("declaration")
        } else {
            Some(statement)
        };
        let Some(declaration) = declaration.filter(|node| node.kind() == "lexical_declaration")
        else {
            continue;
        };
        let is_const = declaration
            .children(&mut declaration.walk())
            .any(|child| child.kind() == "const");
        for variable in declaration.named_children(&mut declaration.walk()) {
            let Some(name) = variable
                .child_by_field_name("name")
                .filter(|node| node.kind() == "identifier")
                .and_then(|node| node.utf8_text(source.as_bytes()).ok())
            else {
                continue;
            };
            let proved = is_const
                && variable
                    .child_by_field_name("value")
                    .filter(|node| node.kind() == "call_expression")
                    .and_then(|call| call.child_by_field_name("function"))
                    .and_then(|callee| {
                        super::selector_declarations::factory_import_with_profile(
                            imports,
                            callee,
                            Role::Action,
                            profile,
                        )
                    })
                    .is_some();
            declarations
                .entry(name)
                .and_modify(|unique| *unique = false)
                .or_insert(proved);
        }
    }
    declarations
        .into_iter()
        .filter(|(_, proved)| *proved)
        .map(|(name, _)| name.to_owned())
        .collect()
}

#[cfg(feature = "angular")]
fn collect_imported_names(
    node: tree_sitter::Node<'_>,
    source: &[u8],
    names: &mut BTreeSet<String>,
    namespaces: &mut BTreeSet<String>,
) {
    if node.kind() == "import_specifier" {
        let local = node
            .child_by_field_name("alias")
            .or_else(|| node.child_by_field_name("name"));
        if let Some(name) = local.and_then(|name| name.utf8_text(source).ok()) {
            names.insert(name.to_owned());
        }
        return;
    }
    if node.kind() == "namespace_import" {
        if let Some(name) = node
            .named_child(0)
            .and_then(|name| name.utf8_text(source).ok())
        {
            namespaces.insert(name.to_owned());
        }
        return;
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_imported_names(child, source, names, namespaces);
    }
}

#[cfg(feature = "angular")]
fn collect_action_occurrences<'tree>(
    node: tree_sitter::Node<'tree>,
    source: &[u8],
    output: &mut Vec<(SemanticRelation, tree_sitter::Node<'tree>)>,
    profile: &Profile,
) {
    if matches!(node.kind(), "identifier" | "member_expression") {
        if let Some(relation) = relation_for(node, source, profile) {
            output.push((relation, node));
        }
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_action_occurrences(child, source, output, profile);
    }
}

#[cfg(feature = "angular")]
fn relation_for(node: tree_sitter::Node<'_>, source: &[u8], profile: &Profile) -> Option<SemanticRelation> {
    let parent = node.parent()?;
    if parent.kind() == "arguments" {
        let call = parent
            .parent()
            .filter(|parent| parent.kind() == "call_expression")?;
        let function = call.child_by_field_name("function")?;
        let written = function.utf8_text(source).ok()?;
        return match profile.written_role(written) {
            Some(Role::EffectActionFilter) => Some(SemanticRelation::HandlesAction),
            Some(Role::ReducerHandler)
                if parent
                    .named_child_count()
                    .checked_sub(1)
                    .and_then(|index| u32::try_from(index).ok())
                    .and_then(|index| parent.named_child(index))
                    != Some(node) =>
            {
                Some(SemanticRelation::TriggersReducer)
            }
            _ => None,
        };
    }
    if parent.kind() == "call_expression" && parent.child_by_field_name("function") == Some(node) {
        let arguments = parent
            .parent()
            .filter(|parent| parent.kind() == "arguments")?;
        if arguments.named_child(0)? != parent {
            return None;
        }
        let outer = arguments
            .parent()
            .filter(|parent| parent.kind() == "call_expression")?;
        let function = outer.child_by_field_name("function")?;
        if function.kind() == "member_expression"
            && function
                .child_by_field_name("property")
                .and_then(|property| property.utf8_text(source).ok())
                == Some(profile.dispatch_method())
        {
            return Some(SemanticRelation::Dispatches);
        }
    }
    None
}
