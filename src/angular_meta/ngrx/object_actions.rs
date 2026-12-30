//! Structured evidence carriers for object-member actions and switch reducers.
//! Carriers are intercepted by `WorkspaceIndex`; none is query-visible until
//! the independent framework authorities have been reconciled.

use crate::ir::invocation_evidence::SourceSpan;
#[cfg(feature = "angular")]
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};
#[cfg(feature = "angular")]
use std::path::{Path, PathBuf};

pub(crate) const DISPATCH_LAYER: &str = "ngrx-object-dispatch-evidence";
pub(crate) const REGISTRATION_LAYER: &str = "ngrx-reducer-registration-evidence";
pub(crate) const SWITCH_LAYER: &str = "ngrx-object-switch-evidence";
pub(crate) const SWITCH_VALUE_LAYER: &str = "ngrx-object-switch-value-evidence";

#[cfg(all(test, feature = "angular"))]
pub(crate) fn evidence(
    source_id: &str,
    source: &str,
    tree: Option<&tree_sitter::Tree>,
    imports: Option<&crate::ir::typescript_value_import_binding::ValueImportIndex<'_, '_>>,
) -> Vec<SemanticEdge> {
    evidence_with_profile(source_id, source, tree, imports, super::factory_profile::profile())
}

#[cfg(all(test, feature = "angular"))]
pub(crate) fn evidence_with_profile(
    source_id: &str,
    source: &str,
    tree: Option<&tree_sitter::Tree>,
    imports: Option<&crate::ir::typescript_value_import_binding::ValueImportIndex<'_, '_>>,
    profile: &super::factory_profile::Profile,
) -> Vec<SemanticEdge> {
    with_object_evidence(source_id, source, tree, imports, profile, |edges, _| edges)
        .unwrap_or_default()
}

#[cfg(feature = "angular")]
pub(crate) fn evaluate_with_profile(
    source_id: &str,
    source: &str,
    tree: Option<&tree_sitter::Tree>,
    imports: Option<&crate::ir::typescript_value_import_binding::ValueImportIndex<'_, '_>>,
    profile: &super::factory_profile::Profile,
    (dependency_owner, needs_existing_dependencies): (&str, bool),
) -> (Vec<SemanticEdge>, Vec<crate::layers::meta::semantic::SemanticDependency>) {
    with_object_evidence(source_id, source, tree, imports, profile, |edges, imports| {
        let dependencies = if needs_existing_dependencies || edges.iter().any(|edge| is_evidence_layer(edge.layer)) {
            import_dependencies(dependency_owner, imports)
        } else {
            Vec::new()
        };
        (edges, dependencies)
    }).unwrap_or_default()
}

#[cfg(feature = "angular")]
fn with_object_evidence<T>(
    source_id: &str,
    source: &str,
    tree: Option<&tree_sitter::Tree>,
    imports: Option<&crate::ir::typescript_value_import_binding::ValueImportIndex<'_, '_>>,
    profile: &super::factory_profile::Profile,
    project: impl FnOnce(Vec<SemanticEdge>, &crate::ir::typescript_value_import_binding::ValueImportIndex<'_, '_>) -> T,
) -> Option<T> {
    let fallback = if tree.is_none() {
        parse_evidence_tree(source)
    } else {
        None
    };
    let Some(root) = tree
        .or(fallback.as_ref())
        .map(tree_sitter::Tree::root_node)
        .filter(|root| !root.has_error())
    else {
        return None;
    };
    let mut output = Vec::new();
    let local;
    let imports = if let Some(index) = imports.filter(|index| index.matches_owner(source_id, source, root)) {
        index
    } else {
        local = crate::ir::typescript_value_import_binding::ValueImportIndex::new(source_id, source, root);
        &local
    };
    let evidence = ObjectEvidence {
        source_id,
        source,
        root,
        imports,
        profile,
    };
    let mut registrations = Vec::new();
    walk(root, &evidence, &mut output, &mut registrations);
    output.extend(registrations);
    Some(project(output, imports))
}

#[cfg(feature = "angular")]
fn parse_evidence_tree(source: &str) -> Option<tree_sitter::Tree> {
    let language = crate::compression::language::safe_typescript_language()?;
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).ok()?;
    parser.parse(source, None)
}

/// Current direct-relative imports are semantic dependencies for the
/// cross-file action/reducer evidence carried by this source file.
#[cfg(feature = "angular")]
fn import_dependencies(
    source_id: &str,
    imports: &crate::ir::typescript_value_import_binding::ValueImportIndex<'_, '_>,
) -> Vec<crate::layers::meta::semantic::SemanticDependency> {
    let paths: std::collections::BTreeSet<_> = imports.written_relative_modules()
        .filter_map(|module| resolve_module_path(source_id, module)).collect();
    paths
        .into_iter()
        .map(crate::layers::meta::semantic::SemanticDependency::current)
        .collect()
}

#[cfg(feature = "angular")]
fn resolve_module_path(source_id: &str, module: &str) -> Option<String> {
    let parent = Path::new(source_id).parent()?;
    let target = parent.join(module);
    let target = if target.extension().and_then(|suffix| suffix.to_str()) == Some("ts") {
        target
    } else {
        PathBuf::from(format!("{}.ts", target.to_string_lossy()))
    };
    target
        .canonicalize()
        .ok()
        .map(|path| crate::dictionary::path::canonical_identity_key(&path.to_string_lossy()))
}

pub(crate) fn is_evidence_layer(layer: &str) -> bool {
    matches!(
        layer,
        DISPATCH_LAYER
            | REGISTRATION_LAYER
            | SWITCH_LAYER
            | SWITCH_VALUE_LAYER
            | super::object_registration::MAP_LAYER
    )
}

/// Search terms sufficient to acquire the bounded evidence neighborhood from
/// the existing provider-neutral hydration path. Imported aliases normalize
/// to their exported object name before becoming discovery terms.
pub(crate) fn hydration_terms(
    source_id: &str,
    source: &str,
    root: tree_sitter::Node<'_>,
    imports: &crate::ir::typescript_value_import_binding::ValueImportIndex<'_, '_>,
    registrations: &[super::object_registration::ResolvedValue],
    profile: &super::factory_profile::Profile,
) -> Vec<String> {
    let mut terms = Vec::new();
    collect_hydration_terms(root, source, imports, &mut terms);
    terms.extend(super::object_registration::hydration_terms(
        source_id, registrations, profile,
    ));
    terms.sort();
    terms.dedup();
    terms
}

fn collect_hydration_terms(
    node: tree_sitter::Node<'_>,
    source: &str,
    imports: &crate::ir::typescript_value_import_binding::ValueImportIndex<'_, '_>,
    output: &mut Vec<String>,
) {
    if node.kind() == "variable_declarator"
        && let Some(name) = node
            .child_by_field_name("name")
            .filter(|name| name.kind() == "identifier")
        && node
            .child_by_field_name("value")
            .is_some_and(|value| value.kind() == "object")
        && node
            .parent()
            .and_then(|parent| parent.parent())
            .is_some_and(|parent| parent.kind() == "export_statement")
        && let Ok(name) = name.utf8_text(source.as_bytes())
    {
        output.push(name.to_owned());
    } else if node.kind() == "member_expression"
        && let Some(owner) = node.child_by_field_name("object").filter(|owner| owner.kind() == "identifier")
        && node.child_by_field_name("property").is_some_and(|property| property.kind() == "property_identifier")
        && let Ok(span) = SourceSpan::new(owner.start_byte(), owner.end_byte())
        && let Some(binding) = imports.bind_named(span, true, true)
    {
        output.push(binding.imported_name);
    } else if node.kind() == "switch_case"
        && let Some(value) = node
            .child_by_field_name("value")
            .filter(|value| value.kind() == "identifier")
        && let Ok(span) = SourceSpan::new(value.start_byte(), value.end_byte())
        && let Some(binding) = imports.bind_named(span, true, true)
    {
        output.push(binding.imported_name);
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_hydration_terms(child, source, imports, output);
    }
}

#[cfg(feature = "angular")]
struct ObjectEvidence<'a, 'tree, 'operation> {
    source_id: &'a str,
    source: &'a str,
    root: tree_sitter::Node<'tree>,
    imports: &'operation crate::ir::typescript_value_import_binding::ValueImportIndex<'a, 'tree>,
    profile: &'operation super::factory_profile::Profile,
}

#[cfg(feature = "angular")]
fn walk(
    node: tree_sitter::Node<'_>,
    evidence: &ObjectEvidence<'_, '_, '_>,
    out: &mut Vec<SemanticEdge>,
    registrations: &mut Vec<SemanticEdge>,
) {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| counts.ngrx_object_evidence_node_visits += 1);
    if node.kind() == "call_expression" {
        dispatch(node, evidence)
            .into_iter()
            .for_each(|edge| out.push(edge));
        registrations.extend(super::object_registration::registration(
            node, evidence.source_id, evidence.source, evidence.root, evidence.imports, evidence.profile,
        ));
    } else if node.kind() == "function_declaration" {
        switches(node, evidence, out);
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        walk(child, evidence, out, registrations);
    }
}

#[cfg(feature = "angular")]
fn dispatch(
    node: tree_sitter::Node<'_>,
    evidence: &ObjectEvidence<'_, '_, '_>,
) -> Option<SemanticEdge> {
    let ObjectEvidence {
        source_id,
        source,
        root,
        ..
    } = *evidence;
    let function = node.child_by_field_name("function")?;
    let receiver = function
        .child_by_field_name("object")
        .filter(|_| function.kind() == "member_expression")?;
    if function
        .child_by_field_name("property")?
        .utf8_text(source.as_bytes())
        .ok()?
        != evidence.profile.dispatch_method()
    {
        return None;
    }
    let receiver_span = SourceSpan::new(receiver.start_byte(), receiver.end_byte()).ok()?;
    let property = crate::ir::typescript_this_property_binding::bind_this_property_in_tree(
        source_id,
        source,
        receiver_span,
        root,
    )?;
    let type_span = property.type_reference_span()?;
    let store =
        crate::ir::typescript_type_import_binding::bind_type_reference_to_named_import_in_tree(
            source_id, source, type_span, root,
        )?;
    if !evidence.profile.matches(
        store.module_specifier(),
        store.imported_symbol_name(),
        super::factory_profile::Role::StoreReceiver,
    ) {
        return None;
    }
    let arguments = node.child_by_field_name("arguments")?;
    let mut cursor = arguments.walk();
    let mut operands = arguments.named_children(&mut cursor).filter(|child| child.kind() != "comment");
    let argument = operands.next()?.filter_kind("object")?;
    if operands.next().is_some() {
        return None;
    }
    let discriminant = evidence.profile.legacy_action().discriminant;
    let member =
        super::direct_imports::dispatch_property(argument, discriminant, source.as_bytes())?.filter_kind("member_expression")?;
    let resolved = resolve_member(evidence, member)?;
    Some(carrier(
        SemanticRelation::Dispatches,
        EntityRef::new("typescript", "DispatchSite", owner_name(node, source)?),
        member_entity(&resolved),
        DISPATCH_LAYER,
    ))
}

#[cfg(feature = "angular")]
fn switches(
    function: tree_sitter::Node<'_>,
    evidence: &ObjectEvidence<'_, '_, '_>,
    out: &mut Vec<SemanticEdge>,
) {
    let Some(name) = function
        .child_by_field_name("name")
        .and_then(|n| n.utf8_text(evidence.source.as_bytes()).ok())
    else {
        return;
    };
    let Some(parameters) = function.child_by_field_name("parameters") else {
        return;
    };
    let parameters: Vec<_> = parameters.named_children(&mut parameters.walk()).collect();
    let Some(action) = parameters
        .last()
        .and_then(|parameter| {
            parameter
                .child_by_field_name("pattern")
                .or(Some(*parameter))
        })
        .filter(|node| node.kind() == "identifier")
    else {
        return;
    };
    collect_switches(function, action, name, evidence, out);
}

#[cfg(feature = "angular")]
fn collect_switches(
    node: tree_sitter::Node<'_>,
    action: tree_sitter::Node<'_>,
    reducer: &str,
    evidence: &ObjectEvidence<'_, '_, '_>,
    out: &mut Vec<SemanticEdge>,
) {
    if node.kind() == "switch_statement"
        && let Some(value) = node.child_by_field_name("value")
        && discriminant_binds(value, action, evidence)
    {
        let Some(body) = node
            .named_children(&mut node.walk())
            .find(|child| child.kind() == "switch_body")
        else {
            return;
        };
        let mut cursor = body.walk();
        for case in body
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "switch_case")
        {
            let Some(value) = case.child_by_field_name("value") else {
                continue;
            };
            let (subject, layer) = if value.kind() == "member_expression" {
                let Some(member) = resolve_member(evidence, value) else {
                    continue;
                };
                (member_entity(&member), SWITCH_LAYER)
            } else if value.kind() == "identifier" {
                let Some(resolved) = resolve_value(evidence, value) else {
                    continue;
                };
                (
                    resolved_entity(
                        crate::ir::typescript_object_members::DOMAIN,
                        crate::ir::typescript_object_members::VALUE_ENTITY_TYPE,
                        &resolved,
                    ),
                    SWITCH_VALUE_LAYER,
                )
            } else {
                continue;
            };
            out.push(carrier(
                SemanticRelation::TriggersReducer,
                subject,
                EntityRef::new("ngrx", "Reducer", reducer).with_file(evidence.source_id.to_owned()),
                layer,
            ));
        }
        return;
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_switches(child, action, reducer, evidence, out);
    }
}

#[cfg(feature = "angular")]
fn discriminant_binds(
    value: tree_sitter::Node<'_>,
    action: tree_sitter::Node<'_>,
    evidence: &ObjectEvidence<'_, '_, '_>,
) -> bool {
    let value = if value.kind() == "parenthesized_expression" {
        value.named_child(0).unwrap_or(value)
    } else {
        value
    };
    let Some(object) = value
        .child_by_field_name("object")
        .filter(|_| value.kind() == "member_expression")
    else {
        return false;
    };
    if value
        .child_by_field_name("property")
        .and_then(|p| p.utf8_text(evidence.source.as_bytes()).ok())
        != Some(evidence.profile.legacy_action().discriminant)
    {
        return false;
    }
    let Ok(span) = SourceSpan::new(object.start_byte(), object.end_byte()) else {
        return false;
    };
    crate::ir::typescript_identifier_binding::bind_direct_value_identifier_in_tree(
        evidence.source_id,
        evidence.source,
        span,
        evidence.root,
    )
    .is_some_and(|binding| {
        binding.declaration_span()
            == SourceSpan::new(action.start_byte(), action.end_byte()).expect("ordered parser span")
    })
}

#[cfg(feature = "angular")]
struct Resolved {
    owner: String,
    member: Option<String>,
    module: Option<String>,
}

#[cfg(feature = "angular")]
fn resolve_member(
    evidence: &ObjectEvidence<'_, '_, '_>,
    node: tree_sitter::Node<'_>,
) -> Option<Resolved> {
    let ObjectEvidence {
        source_id,
        source,
        root,
        imports,
        ..
    } = *evidence;
    let owner = node
        .child_by_field_name("object")?
        .filter_kind("identifier")?;
    let member = node
        .child_by_field_name("property")?
        .filter_kind("property_identifier")?;
    let owner_span = SourceSpan::new(owner.start_byte(), owner.end_byte()).ok()?;
    let member = member.utf8_text(source.as_bytes()).ok()?.to_owned();
    if let Some(binding) = imports.bind_named(owner_span, true, true) {
        return Some(Resolved {
            owner: binding.imported_name,
            member: Some(member),
            module: Some(binding.module_specifier),
        });
    }
    let binding = crate::ir::typescript_identifier_binding::bind_direct_value_identifier_in_tree(
        source_id, source, owner_span, root,
    )?;
    if object_declaration_exported_in_tree(root, binding.declaration_span()) != Some(true) {
        return None;
    }
    Some(Resolved {
        owner: owner.utf8_text(source.as_bytes()).ok()?.to_owned(),
        member: Some(member),
        module: Some(source_id.to_owned()),
    })
}

#[cfg(feature = "angular")]
fn resolve_value(
    evidence: &ObjectEvidence<'_, '_, '_>,
    node: tree_sitter::Node<'_>,
) -> Option<Resolved> {
    let ObjectEvidence {
        source_id,
        source,
        root,
        imports,
        ..
    } = *evidence;
    let span = SourceSpan::new(node.start_byte(), node.end_byte()).ok()?;
    if let Some(binding) = imports.bind_named(span, true, true) {
        return Some(Resolved {
            owner: binding.imported_name,
            member: None,
            module: Some(binding.module_specifier),
        });
    }
    crate::ir::typescript_identifier_binding::bind_direct_value_identifier_in_tree(
        source_id, source, span, root,
    )?;
    Some(Resolved {
        owner: node.utf8_text(source.as_bytes()).ok()?.to_owned(),
        member: None,
        module: Some(source_id.to_owned()),
    })
}

#[cfg(feature = "angular")]
fn member_entity(value: &Resolved) -> EntityRef {
    resolved_entity("ngrx", "Action", value)
}
#[cfg(feature = "angular")]
fn resolved_entity(domain: &'static str, ty: &'static str, value: &Resolved) -> EntityRef {
    let name = value.member.as_ref().map_or_else(
        || value.owner.clone(),
        |member| format!("{}.{}", value.owner, member),
    );
    let mut entity = EntityRef::new(domain, ty, name);
    entity.file.clone_from(&value.module);
    entity
}
#[cfg(feature = "angular")]
fn carrier(
    relation: SemanticRelation,
    subject: EntityRef,
    object: EntityRef,
    layer: &'static str,
) -> SemanticEdge {
    SemanticEdge {
        relation,
        subject,
        object,
        layer,
        call_evidence: None,
    }
}
#[cfg(feature = "angular")]
fn owner_name<'a>(mut node: tree_sitter::Node<'a>, source: &'a str) -> Option<&'a str> {
    loop {
        if node.kind() == "class_declaration" {
            return node
                .child_by_field_name("name")?
                .utf8_text(source.as_bytes())
                .ok();
        }
        node = node.parent()?;
    }
}
pub(super) fn object_declaration_exported_in_tree(
    root: tree_sitter::Node<'_>,
    declaration: SourceSpan,
) -> Option<bool> {
    let name =
        root.named_descendant_for_byte_range(declaration.start_byte(), declaration.end_byte())?;
    let declarator = name
        .parent()
        .filter(|node| node.kind() == "variable_declarator")?;
    declarator
        .child_by_field_name("value")
        .filter(|value| value.kind() == "object")?;
    Some(
        declarator
            .parent()
            .and_then(|node| node.parent())
            .is_some_and(|node| node.kind() == "export_statement"),
    )
}
#[cfg(feature = "angular")]
trait NodeKindExt<'a> {
    fn filter_kind(self, kind: &str) -> Option<tree_sitter::Node<'a>>;
}
#[cfg(feature = "angular")]
impl<'a> NodeKindExt<'a> for tree_sitter::Node<'a> {
    fn filter_kind(self, kind: &str) -> Option<Self> {
        (self.kind() == kind).then_some(self)
    }
}
