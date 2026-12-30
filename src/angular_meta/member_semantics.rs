//! Structured Angular member-signal and functional-inject interpretation.

use super::member_authority::{MemberRecipes, owner_type, signal_api, signal_callee};
use crate::semantic_intelligence::catalog::{MemberRecipe, Plan};
use crate::ir::invocation_evidence::{
    DeclarationContextKind, InvocationEvidenceView, InvocationOccurrence, SourceSpan, WrittenCallee,
};
use crate::ir::typescript_resolution::member_declarations::{MemberDeclaration, MemberLookup};
use crate::ir::typescript_value_import_binding::ValueImportIndex;
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};
use std::collections::BTreeMap;

type SignalProjection<'a> = (
    &'static str,
    String,
    String,
    &'a MemberRecipe,
    Option<&'a MemberDeclaration>,
);

struct MemberProjection<'a> {
    plan: Option<Option<&'a Plan<String>>>,
    recipes: MemberRecipes<'a>,
    written_owners: BTreeMap<(usize, usize), Option<&'static str>>,
    lookup: Option<MemberLookup<'a>>,
}

#[cfg(test)]
pub(crate) fn project(
    source_id: &str,
    source: &str,
    evidence: &InvocationEvidenceView<'_>,
) -> Vec<SemanticEdge> {
    project_with_authority(source_id, source, evidence, None, None, (None, None), None)
}

pub(crate) fn project_with_authority(
    source_id: &str,
    source: &str,
    evidence: &InvocationEvidenceView<'_>,
    authority: Option<&crate::ir::typescript_resolution::TypeScriptAuthority>,
    mut decisions: Option<&mut super::class_role_authority::RoleDecisions<'_, '_>>,
    (syntax, imports): (
        Option<&tree_sitter::Tree>,
        Option<&ValueImportIndex<'_, '_>>,
    ),
    member_plan: Option<Option<&Plan<String>>>,
) -> Vec<SemanticEdge> {
    let parsed;
    let tree = if let Some(tree) = syntax {
        tree
    } else {
        let Some(language) = crate::compression::language::safe_typescript_language() else {
            return Vec::new();
        };
        let mut parser = tree_sitter::Parser::new();
        if parser.set_language(&language).is_err() {
            return Vec::new();
        }
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| {
            counts.angular_member_fallback_parses += 1;
        });
        let Some(tree) = parser.parse(source, None) else {
            return Vec::new();
        };
        parsed = tree;
        &parsed
    };
    let root = tree.root_node();
    if root.has_error() {
        return Vec::new();
    }
    let fallback;
    let imports = if let Some(imports) = imports.filter(|index| index.matches_owner(source_id, source, root)) {
        imports
    } else {
        fallback = ValueImportIndex::new(source_id, source, root);
        &fallback
    };
    let mut edges = Vec::new();
    let mut functional_roles = BTreeMap::new();
    let mut written_roles = BTreeMap::new();
    let mut members = MemberProjection {
        plan: member_plan,
        recipes: MemberRecipes::new(),
        written_owners: BTreeMap::new(),
        lookup: None,
    };
    for call in evidence.occurrences() {
        if let Some((owner_type, owner, member, kind, member_evidence)) = signal_call(
            imports,
            source,
            root,
            call,
            authority,
            decisions.as_deref_mut(),
            &mut members,
        ) {
            use crate::layers::meta::canonical_endpoint::CanonicalEndpoint;
            let mut subject = EntityRef::new("angular", owner_type, owner);
            let member_identity = member_evidence.map(|evidence| {
                subject.file = Some(evidence.owner.source.to_string_lossy().into_owned());
                subject.canonical = Some(CanonicalEndpoint::Declaration {
                    declaration: (&evidence.owner).into(),
                    site: Some((evidence.owner.start, evidence.owner.end)),
                });
                (
                    evidence.member.source.to_string_lossy().into_owned(),
                    CanonicalEndpoint::Declaration {
                        declaration: (&evidence.member).into(),
                        site: Some(evidence.initializer),
                    },
                )
            });
            for relationship in &kind.relationships {
                let mut edge = relationship.project(subject.clone(), &member);
                if let Some((file, endpoint)) = &member_identity {
                    edge.object.file = Some(file.clone());
                    edge.object.canonical = Some(endpoint.clone());
                }
                edges.push(edge);
            }
        }
        if let Some(authority) = authority {
            if let Some(edge) =
                super::functional_authority::project(authority, root, call, &mut functional_roles)
            {
                edges.push(edge);
            }
        } else if let Some((owner_type, owner, token)) =
            functional_inject(source_id, source, root, imports, evidence, call, &mut written_roles)
        {
            edges.push(SemanticEdge {
                relation: SemanticRelation::Injects,
                subject: EntityRef::new("angular", owner_type, owner),
                object: EntityRef::new("angular", "Service", token),
                layer: "angular",
                call_evidence: None,
            });
        }
    }
    edges
}

fn signal_call<'a>(
    imports: &ValueImportIndex<'_, '_>,
    source: &str,
    root: tree_sitter::Node<'_>,
    call: &InvocationOccurrence,
    authority: Option<&'a crate::ir::typescript_resolution::TypeScriptAuthority>,
    decisions: Option<&mut super::class_role_authority::RoleDecisions<'_, '_>>,
    members: &mut MemberProjection<'a>,
) -> Option<SignalProjection<'a>> {
    if call.parent().is_some() {
        return None;
    }
    let context = call.declaration_context()?;
    if !matches!(
        context.kind(),
        DeclarationContextKind::FieldInitializer | DeclarationContextKind::PropertyInitializer
    ) {
        return None;
    }
    let declaration = exact_node(root, context.declaration())?;
    let initializer = declaration.child_by_field_name("value")?;
    if initializer.start_byte() != call.span().start_byte()
        || initializer.end_byte() != call.span().end_byte()
    {
        return None;
    }
    let member = slice(source, context.written_name()?)?
        .trim_end_matches(['?', '!'])
        .to_owned();
    if !is_identifier(&member) {
        return None;
    }
    let class = ancestor(declaration, "class_declaration")?;
    let owner = class
        .child_by_field_name("name")?
        .utf8_text(source.as_bytes())
        .ok()?
        .to_owned();
    let kind = if let Some(authority) = authority {
        let plan = members.plan.unwrap_or_else(|| Some(super::member_authority::native_plan()))?;
        super::member_authority::api(authority, source, call, plan, &mut members.recipes)?
    } else {
        if members.plan.is_some() {
            return None;
        }
        let (binding_span, required) = signal_callee(source, call.callee(), false)?;
        let imported_name = slice(source, binding_span)?;
        let kind = signal_api(imported_name, required)?;
        let binding = imports.bind_named(binding_span, false, false)?;
        if binding.module_specifier != super::class_role_reference::CORE
            || binding.imported_name != imported_name
        {
            return None;
        }
        kind
    };
    let (owner_type, member_evidence) = match authority {
        Some(authority) => {
            let evidence = members.lookup.get_or_insert_with(|| MemberLookup::new(authority))
                .get(context.declaration(), call.span())?;
            if evidence.owner.name != owner || evidence.member.name != member {
                return None;
            }
            (
                super::member_authority::owner(decisions?, source, class, &evidence.owner)?,
                Some(evidence),
            )
        }
        None => {
            let owner = members
                .written_owners
                .entry((class.start_byte(), class.end_byte()))
                .or_insert_with(|| angular_declaration_type(imports, class));
            ((*owner)?, None)
        }
    };
    Some((owner_type, owner, member, kind, member_evidence))
}

fn functional_inject(
    source_id: &str,
    source: &str,
    root: tree_sitter::Node<'_>,
    imports: &ValueImportIndex<'_, '_>,
    evidence: &InvocationEvidenceView<'_>,
    call: &InvocationOccurrence,
    roles: &mut BTreeMap<(usize, usize), Option<&'static str>>,
) -> Option<(&'static str, String, String)> {
    let inject = super::inject_reference::identity();
    let terminal = match call.callee() {
        WrittenCallee::Free { terminal } if slice(source, *terminal)? == inject.name => *terminal,
        _ => return None,
    };
    let inject_import = imports.bind_named(terminal, false, false)?;
    if inject_import.module_specifier != inject.module || inject_import.imported_name != inject.name {
        return None;
    }
    let context = call.declaration_context()?;
    if !matches!(
        context.kind(),
        DeclarationContextKind::VariableInitializer | DeclarationContextKind::Callable
    ) {
        return None;
    }
    let declaration = exact_node(root, context.declaration())?;
    let role_declaration = ancestor(declaration, "variable_declarator").unwrap_or(declaration);
    let role_span = (role_declaration.start_byte(), role_declaration.end_byte());
    let owner_type = (*roles.entry(role_span).or_insert_with(|| {
        functional_role(source_id, source, root, role_declaration)
    }))?;
    let owner = slice(source, context.written_name()?)?.to_owned();
    let argument = call.arguments().first()?;
    let argument_node = exact_node(root, argument.span())?;
    let token = crate::angular_meta::provider_semantics::reference_identity(
        imports,
        source,
        root,
        argument_node,
    )?;
    // Slice through the evidence view as the final source-bound validation.
    evidence.slice(argument.span()).ok()?;
    Some((owner_type, owner, token))
}

fn functional_role(
    source_id: &str,
    source: &str,
    root: tree_sitter::Node<'_>,
    declaration: tree_sitter::Node<'_>,
) -> Option<&'static str> {
    let mut found = Vec::new();
    collect_identifiers(declaration, &mut found);
    for identifier in found {
        let written = identifier.utf8_text(source.as_bytes()).ok()?;
        let Some(role) = super::functional_authority::functional_role(written) else {
            continue;
        };
        let span = SourceSpan::new(identifier.start_byte(), identifier.end_byte()).ok()?;
        let binding =
            crate::ir::typescript_type_import_binding::bind_type_reference_to_named_import_in_tree(
                source_id, source, span, root,
            )?;
        if binding.module_specifier() == role.entry && binding.imported_symbol_name() == written {
            return Some(role.kind);
        }
    }
    None
}

fn angular_declaration_type(
    imports: &ValueImportIndex<'_, '_>,
    class: tree_sitter::Node<'_>,
) -> Option<&'static str> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| {
        counts.angular_written_member_owner_evaluations += 1;
    });
    let decorator_owner = crate::angular_meta::provider_semantics::decorator_owner(class);
    let mut cursor = decorator_owner.walk();
    decorator_owner
        .named_children(&mut cursor)
        .filter(|node| node.kind() == "decorator")
        .find_map(|decorator| {
            let call = decorator
                .named_child(0)
                .filter(|node| node.kind() == "call_expression")?;
            let function = call.child_by_field_name("function")?;
            let span = SourceSpan::new(function.start_byte(), function.end_byte()).ok()?;
            let binding = imports.bind_named(span, false, false)?;
            if binding.module_specifier != super::class_role_reference::CORE {
                return None;
            }
            super::class_role_reference::written_role(&binding.imported_name).and_then(owner_type)
        })
}
fn exact_node<'tree>(
    root: tree_sitter::Node<'tree>,
    span: SourceSpan,
) -> Option<tree_sitter::Node<'tree>> {
    let node = root.named_descendant_for_byte_range(span.start_byte(), span.end_byte())?;
    (node.start_byte() == span.start_byte() && node.end_byte() == span.end_byte()).then_some(node)
}

fn ancestor<'tree>(
    mut node: tree_sitter::Node<'tree>,
    kind: &str,
) -> Option<tree_sitter::Node<'tree>> {
    loop {
        if node.kind() == kind {
            return Some(node);
        }
        node = node.parent()?;
    }
}

fn collect_identifiers<'tree>(
    node: tree_sitter::Node<'tree>,
    output: &mut Vec<tree_sitter::Node<'tree>>,
) {
    if node.kind() == "type_identifier" || node.kind() == "identifier" {
        output.push(node);
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_identifiers(child, output);
    }
}

fn is_identifier(value: &str) -> bool {
    let mut characters = value.chars();
    characters
        .next()
        .is_some_and(|character| character.is_alphabetic() || matches!(character, '_' | '$'))
        && characters.all(|character| character.is_alphanumeric() || matches!(character, '_' | '$'))
}

fn slice(source: &str, span: SourceSpan) -> Option<&str> {
    source.get(span.start_byte()..span.end_byte())
}

#[cfg(test)]
#[path = "../tests/angular_meta/member_semantics.rs"]
mod tests;
