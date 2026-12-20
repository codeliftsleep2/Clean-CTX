//! Exact NgRx reducer registration evidence.

use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_value_import_binding::ValueImportIndex;
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};

pub(crate) const MAP_LAYER: &str = "ngrx-reducer-map-registration-evidence";
pub(crate) const MAP_ENTITY_TYPE: &str = "ObjectMap";

pub(crate) fn evidence(source_id: &str, source: &str) -> Vec<SemanticEdge> {
    parse(source).map_or_else(Vec::new, |tree| {
        evidence_in_tree(source_id, source, tree.root_node(), None)
    })
}

pub(super) fn evidence_in_tree(
    source_id: &str,
    source: &str,
    root: tree_sitter::Node<'_>,
    shared: Option<&ValueImportIndex<'_, '_>>,
) -> Vec<SemanticEdge> {
    let local = ValueImportIndex::new(source_id, source, root);
    let imports = shared
        .filter(|imports| imports.matches_owner(source_id, source, root))
        .unwrap_or(&local);
    let mut output = Vec::new();
    walk_calls(root, &mut |call| {
        output.extend(registration(call, source_id, source, root, imports));
    });
    output
}

pub(crate) fn hydration_terms(source_id: &str, source: &str) -> Vec<String> {
    let mut terms = vec![super::factory_profile::store_registration().to_owned()];
    if let Some(tree) = parse(source) {
        let root = tree.root_node();
        let imports = ValueImportIndex::new(source_id, source, root);
        walk_calls(root, &mut |call| {
            if let Some((_, _, argument)) = registration_call(call, source, &imports)
                && let Some(resolved) = resolve_value(source_id, source, root, argument, &imports)
            {
                terms.push(resolved.name.clone());
                if let Some(path) = resolve_relative_path(source_id, &resolved.module)
                    && let Ok(map_source) = std::fs::read_to_string(path)
                {
                    terms.extend(
                        crate::ir::typescript_object_members::referenced_value_names(&map_source),
                    );
                }
            }
        });
    }
    terms.sort();
    terms.dedup();
    terms
}

pub(crate) fn has_registration(source_id: &str, source: &str) -> bool {
    evidence(source_id, source).into_iter().next().is_some()
}

fn registration(
    call: tree_sitter::Node<'_>,
    source_id: &str,
    source: &str,
    root: tree_sitter::Node<'_>,
    imports: &ValueImportIndex<'_, '_>,
) -> Vec<SemanticEdge> {
    let Some((api, recipe, argument)) = registration_call(call, source, imports) else {
        return Vec::new();
    };
    let Some(resolved) = resolve_value(source_id, source, root, argument, imports) else {
        return Vec::new();
    };
    let mut kinds = vec![(MAP_ENTITY_TYPE, MAP_LAYER, "typescript")];
    if recipe.project_reducer
        && !resolved.declaration.is_some_and(|span| {
            super::object_actions::object_declaration_exported_in_tree(root, span).is_some()
        })
    {
        kinds.push(("Reducer", super::object_actions::REGISTRATION_LAYER, "ngrx"));
    }
    kinds
        .into_iter()
        .map(|(entity_type, layer, domain)| SemanticEdge {
            relation: SemanticRelation::RegistersReducer,
            subject: EntityRef::new(
                "ngrx",
                "StoreRegistration",
                format!("{}.{api}", super::factory_profile::store_registration()),
            ),
            object: EntityRef::new(domain, entity_type, resolved.name.clone())
                .with_file(resolved.module.clone()),
            layer,
            call_evidence: None,
        })
        .collect()
}

fn registration_call<'tree, 'source>(
    call: tree_sitter::Node<'tree>,
    source: &'source str,
    imports: &ValueImportIndex<'_, '_>,
) -> Option<(
    &'source str,
    super::factory_profile::Registration,
    tree_sitter::Node<'tree>,
)> {
    let function = call.child_by_field_name("function")?;
    if function.kind() != "member_expression" {
        return None;
    }
    let api = function
        .child_by_field_name("property")?
        .utf8_text(source.as_bytes())
        .ok()?;
    let recipe = super::factory_profile::registration(api)?;
    let receiver = function.child_by_field_name("object")?;
    let (module, name) = imports.bind_callee(
        SourceSpan::new(receiver.start_byte(), receiver.end_byte()).ok()?,
        false,
    )?;
    if !super::factory_profile::matches(
        module,
        name,
        super::factory_profile::Role::StoreRegistration,
    ) || !super::factory_profile::matches(
        module,
        api,
        super::factory_profile::Role::RegistrationMethod,
    ) {
        return None;
    }
    let arguments = call.child_by_field_name("arguments")?;
    let argument = arguments.named_child(recipe.argument)?;
    (argument.kind() == "identifier").then_some((api, recipe, argument))
}

struct ResolvedValue {
    name: String,
    module: String,
    declaration: Option<SourceSpan>,
}

fn resolve_value(
    source_id: &str,
    source: &str,
    root: tree_sitter::Node<'_>,
    node: tree_sitter::Node<'_>,
    imports: &ValueImportIndex<'_, '_>,
) -> Option<ResolvedValue> {
    let span = SourceSpan::new(node.start_byte(), node.end_byte()).ok()?;
    if let Some(binding) = imports.bind_named(span, true, true) {
        return Some(ResolvedValue {
            name: binding.imported_name,
            module: binding.module_specifier,
            declaration: None,
        });
    }
    let binding = crate::ir::typescript_identifier_binding::bind_direct_value_identifier_in_tree(
        source_id, source, span, root,
    )?;
    Some(ResolvedValue {
        name: node.utf8_text(source.as_bytes()).ok()?.to_owned(),
        module: source_id.to_owned(),
        declaration: Some(binding.declaration_span()),
    })
}

fn parse(source: &str) -> Option<tree_sitter::Tree> {
    let language = crate::compression::language::safe_typescript_language()?;
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).ok()?;
    parser
        .parse(source, None)
        .filter(|tree| !tree.root_node().has_error())
}

fn walk_calls<'a>(node: tree_sitter::Node<'a>, callback: &mut impl FnMut(tree_sitter::Node<'a>)) {
    if node.kind() == "call_expression" {
        callback(node);
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        walk_calls(child, callback);
    }
}

fn resolve_relative_path(source_id: &str, module: &str) -> Option<std::path::PathBuf> {
    if !(module.starts_with("./") || module.starts_with("../")) {
        return None;
    }
    let target = std::path::Path::new(source_id).parent()?.join(module);
    let target = if target.extension().is_some() {
        target
    } else {
        std::path::PathBuf::from(format!("{}.ts", target.to_string_lossy()))
    };
    target.canonicalize().ok()
}
