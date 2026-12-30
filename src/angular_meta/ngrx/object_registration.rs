//! Exact NgRx reducer registration evidence.

use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_value_import_binding::ValueImportIndex;
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};
use super::factory_profile::{Profile, Role};

pub(crate) const MAP_LAYER: &str = "ngrx-reducer-map-registration-evidence";
pub(crate) const MAP_ENTITY_TYPE: &str = "ObjectMap";

#[cfg(all(test, feature = "angular"))]
pub(crate) fn evidence(source_id: &str, source: &str) -> Vec<SemanticEdge> {
    parse(source).map_or_else(Vec::new, |tree| {
        let root = tree.root_node();
        let imports = ValueImportIndex::new(source_id, source, root);
        registrations(source_id, source, root, &imports)
    })
}

#[cfg(all(test, feature = "angular"))]
fn registrations(source_id: &str, source: &str, root: tree_sitter::Node<'_>, imports: &ValueImportIndex<'_, '_>) -> Vec<SemanticEdge> {
    let mut output = Vec::new();
    walk_calls(root, &mut |call| {
        output.extend(registration(call, source_id, source, root, imports, super::factory_profile::profile()));
    });
    output
}

pub(crate) fn collect_registrations(
    source_id: &str,
    source: &str,
    root: tree_sitter::Node<'_>,
    imports: &ValueImportIndex<'_, '_>,
    profile: &Profile,
) -> Vec<ResolvedValue> {
    // A named import (including an alias) must contain the exported receiver
    // spelling. This only nominates work; each call still proves its binding.
    if !source.contains(profile.store_registration()) {
        return Vec::new();
    }
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| {
        counts.ngrx_registration_candidate_walks += 1;
    });
    let mut registrations = Vec::new();
    walk_calls(root, &mut |call| {
        registrations.extend(
            resolve_registration(call, source_id, source, root, imports, profile)
                .map(|(_, _, value)| value),
        );
    });
    registrations
}

pub(super) fn hydration_terms(source_id: &str, registrations: &[ResolvedValue], profile: &Profile) -> Vec<String> {
    let mut terms = vec![profile.store_registration().to_owned()];
    let mut paths = std::collections::HashSet::new();
    for resolved in registrations {
        terms.push(resolved.name.clone());
        if let Some(path) = resolve_relative_path(source_id, &resolved.module)
            && paths.insert(path.clone())
            && let Ok(map_source) = std::fs::read_to_string(path)
        {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| {
                counts.ngrx_hydration_map_scans += 1;
            });
            terms.extend(crate::ir::typescript_object_members::referenced_value_names(&map_source));
        }
    }
    terms
}

pub(super) fn registration(
    call: tree_sitter::Node<'_>,
    source_id: &str,
    source: &str,
    root: tree_sitter::Node<'_>,
    imports: &ValueImportIndex<'_, '_>,
    profile: &Profile,
) -> Vec<SemanticEdge> {
    let Some((api, recipe, resolved)) = resolve_registration(call, source_id, source, root, imports, profile)
    else {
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
                format!("{}.{api}", profile.store_registration()),
            ),
            object: EntityRef::new(domain, entity_type, resolved.name.clone())
                .with_file(resolved.module.clone()),
            layer,
            call_evidence: None,
        })
        .collect()
}

fn resolve_registration<'source>(
    call: tree_sitter::Node<'_>,
    source_id: &str,
    source: &'source str,
    root: tree_sitter::Node<'_>,
    imports: &ValueImportIndex<'_, '_>,
    profile: &Profile,
) -> Option<(&'source str, super::factory_profile::Registration, ResolvedValue)> {
    let (api, recipe, argument) = registration_call(call, source, imports, profile)?;
    Some((api, recipe, resolve_value(source_id, source, root, argument, imports)?))
}

fn registration_call<'tree, 'source>(
    call: tree_sitter::Node<'tree>,
    source: &'source str,
    imports: &ValueImportIndex<'_, '_>,
    profile: &Profile,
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
    let recipe = profile.registration(api)?;
    let receiver = function.child_by_field_name("object")?;
    let (module, name) = imports.bind_callee(
        SourceSpan::new(receiver.start_byte(), receiver.end_byte()).ok()?,
        false,
    )?;
    if !profile.matches(module, name, Role::StoreRegistration)
        || !profile.matches(module, api, Role::RegistrationMethod) {
        return None;
    }
    let arguments = call.child_by_field_name("arguments")?;
    let mut cursor = arguments.walk();
    let written = arguments.named_children(&mut cursor).filter(|node| node.kind() != "comment");
    let argument = crate::ir::invocation_evidence::exact_positional_iter(
        written,
        usize::try_from(recipe.argument).ok()?,
        |node| node.kind() == "spread_element",
    )?;
    (argument.kind() == "identifier").then_some((api, recipe, argument))
}

#[cfg(all(test, feature = "angular"))]
#[path = "../../tests/angular_meta/ngrx_registration_profile.rs"]
mod profile_tests;

pub(crate) struct ResolvedValue {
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

pub(crate) fn parse(source: &str) -> Option<tree_sitter::Tree> {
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
