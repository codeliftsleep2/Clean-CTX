//! Exact same-file Selector reference-to-declaration composition.

use super::{NgRxShape, selector_declarations::SelectorDeclarationEvidence};
use crate::angular_meta::inject_evidence::ClassInitializerEvidence;
use crate::ir::invocation_evidence::{
    ArgumentQualifier, InvocationEvidenceView, ParentSite, SourceSpan, WrittenCallee,
};
#[cfg(feature = "angular")]
use crate::ir::typescript_value_import_binding::ValueImportIndex;

/// Project direct `store.select(selector)` and `store.pipe(select(selector))`
/// invocations whose receiver is an exact NgRx Store binding and whose direct
/// identifier argument is an exact Selector.
#[cfg(feature = "angular")]
pub(crate) fn admit(
    mut shape: NgRxShape,
    evidence: &InvocationEvidenceView<'_>,
    declarations: &[SelectorDeclarationEvidence],
    classes: &[ClassInitializerEvidence],
    source_id: &str,
    source: &str,
    tree: Option<&tree_sitter::Tree>,
    shared: Option<&ValueImportIndex<'_, '_>>,
    profile: &super::factory_profile::Profile,
) -> NgRxShape {
    shape.select_sites.clear();
    let fallback = if tree.is_none() { parse(source) } else { None };
    let Some(root) = tree
        .or(fallback.as_ref())
        .map(tree_sitter::Tree::root_node)
        .filter(|root| !root.has_error())
    else {
        return shape;
    };
    let local;
    let imports = if let Some(imports) = shared.filter(|index| index.matches_owner(source_id, source, root)) {
        imports
    } else {
        local = ValueImportIndex::new(source_id, source, root);
        &local
    };
    let source_hash = evidence.source_hash();
    for call in evidence.occurrences() {
        let Some(receiver) = store_receiver(call, evidence, imports, profile) else {
            continue;
        };
        let [argument] = call.arguments() else {
            continue;
        };
        if argument.qualifier() != &ArgumentQualifier::Plain {
            continue;
        }
        let (type_reference, service_owner) = if let Some(member) =
            crate::ir::typescript_this_property_binding::bind_this_property_in_tree(
                source_id, source, receiver, root,
            ) {
            if member.source_id() != source_id || member.source_hash() != source_hash {
                continue;
            }
            let Some(type_reference) = member.type_reference_span() else {
                continue;
            };
            (
                type_reference,
                tree.and_then(|tree| {
                    super::service_owners::authoritative_service_owner(
                        call,
                        classes,
                        tree.root_node(),
                    )
                })
                .map(|owner| owner.service),
            )
        } else {
            let Some(authority) = initializer_store_authority(
                call,
                receiver,
                classes,
                shape.component_name.as_deref(),
                source,
                root,
            ) else {
                continue;
            };
            (authority.type_reference, authority.service_owner)
        };
        let Some(import) =
            crate::ir::typescript_type_import_binding::bind_type_reference_to_named_import_in_tree(
                source_id,
                source,
                type_reference,
                root,
            )
        else {
            continue;
        };
        if import.source_id() != source_id
            || import.source_hash() != source_hash
            || !profile.matches(
                import.module_specifier(),
                import.imported_symbol_name(),
                super::factory_profile::Role::StoreReceiver,
            )
        {
            continue;
        }
        let (selector_name, module_specifier) = if let Some(binding) =
            crate::ir::typescript_identifier_binding::bind_direct_value_identifier_in_tree(
                source_id,
                source,
                argument.span(),
                root,
            ) {
            let Some(declaration) = declarations.iter().find(|declaration| {
                declaration.file == binding.source_id()
                    && declaration.source_hash == binding.source_hash()
                    && declaration.name_span == binding.declaration_span()
            }) else {
                continue;
            };
            (declaration.name.clone(), None)
        } else if let Some(import) = imports.bind_named(argument.span(), true, true) {
            (import.imported_name, Some(import.module_specifier))
        } else if let Some(import) = imports.bind_namespace(argument.span(), true) {
            (import.imported_name, Some(import.module_specifier))
        } else {
            continue;
        };
        shape.select_sites.push(super::SelectSite {
            selector_name,
            service_owner,
            module_specifier,
        });
    }
    shape
}

pub(crate) struct InitializerStoreAuthority {
    pub(crate) type_reference: SourceSpan,
    pub(crate) service_owner: Option<String>,
}

#[cfg(feature = "angular")]
pub(super) fn parse(source: &str) -> Option<tree_sitter::Tree> {
    let language = crate::compression::language::safe_typescript_language()?;
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).ok()?;
    parser.parse(source, None)
}

#[cfg(feature = "angular")]
pub(crate) fn initializer_store_authority(
    call: &crate::ir::invocation_evidence::InvocationOccurrence,
    receiver_span: SourceSpan,
    classes: &[ClassInitializerEvidence],
    component_owner: Option<&str>,
    source: &str,
    root: tree_sitter::Node<'_>,
) -> Option<InitializerStoreAuthority> {
    use crate::ir::invocation_evidence::DeclarationContextKind;

    let context = call.declaration_context()?;
    if !matches!(
        context.kind(),
        DeclarationContextKind::FieldInitializer | DeclarationContextKind::PropertyInitializer
    ) {
        return None;
    }
    if root.has_error() {
        return None;
    }
    let receiver =
        root.named_descendant_for_byte_range(receiver_span.start_byte(), receiver_span.end_byte())?;
    if receiver.kind() != "member_expression"
        || receiver.start_byte() != receiver_span.start_byte()
        || receiver.end_byte() != receiver_span.end_byte()
    {
        return None;
    }
    let object = receiver.child_by_field_name("object")?;
    let property = receiver.child_by_field_name("property")?;
    if object.kind() != "this"
        || property.kind() != "property_identifier"
        || receiver
            .children(&mut receiver.walk())
            .any(|child| matches!(child.kind(), "optional_chain" | "?."))
    {
        return None;
    }
    let declaration = context.declaration();
    let field =
        root.named_descendant_for_byte_range(declaration.start_byte(), declaration.end_byte())?;
    if field.kind() != "public_field_definition"
        || field.start_byte() != declaration.start_byte()
        || field.end_byte() != declaration.end_byte()
        || field
            .children(&mut field.walk())
            .any(|child| child.kind() == "static")
    {
        return None;
    }
    let value = field.child_by_field_name("value")?;
    if receiver.start_byte() < value.start_byte() || receiver.end_byte() > value.end_byte() {
        return None;
    }
    let mut ancestor = receiver.parent()?;
    while ancestor != field {
        if matches!(
            ancestor.kind(),
            "function_declaration"
                | "function_expression"
                | "generator_function_declaration"
                | "generator_function"
        ) {
            return None;
        }
        ancestor = ancestor.parent()?;
    }
    let body = field.parent().filter(|node| node.kind() == "class_body")?;
    let class = body
        .parent()
        .filter(|node| node.kind() == "class_declaration")?;
    let class_span = SourceSpan::new(class.start_byte(), class.end_byte()).ok()?;
    let class_evidence = classes.iter().find(|item| item.class_span == class_span)?;
    let (_, kind, _, _, _) =
        crate::angular_meta::decorators::extract_graph_entries(&class_evidence.raw_class)?;
    let service_owner = match kind {
        crate::angular_meta::decorators::ClassKind::Service => {
            Some(class_evidence.consumer.clone())
        }
        crate::angular_meta::decorators::ClassKind::Component
            if component_owner == Some(class_evidence.consumer.as_str()) =>
        {
            None
        }
        _ => return None,
    };
    let property_name = property.utf8_text(source.as_bytes()).ok()?;
    let candidates = crate::ir::typescript_this_property_binding::parameter_properties(
        class,
        property_name,
        source.as_bytes(),
    );
    let [(_declaration_name, type_reference)] = candidates.as_slice() else {
        return None;
    };
    Some(InitializerStoreAuthority {
        type_reference: (*type_reference)?,
        service_owner,
    })
}

#[cfg(feature = "angular")]
fn store_receiver(
    call: &crate::ir::invocation_evidence::InvocationOccurrence,
    evidence: &InvocationEvidenceView<'_>,
    imports: &ValueImportIndex<'_, '_>,
    profile: &super::factory_profile::Profile,
) -> Option<SourceSpan> {
    let is_operator = match call.callee() {
        WrittenCallee::Member { receiver, terminal }
            if evidence.slice(*terminal).ok() == Some(profile.selector_operator()) =>
        {
            if !call
                .parent()
                .is_some_and(|parent| parent.site() == (ParentSite::Argument { index: 0 }))
            {
                return Some(*receiver);
            }
            let span = SourceSpan::new(receiver.start_byte(), terminal.end_byte()).ok()?;
            if !imports
                .bind_callee(span, true)
                .is_some_and(|(module, name)| {
                    profile.matches(
                        module,
                        name,
                        super::factory_profile::Role::SelectorOperator,
                    )
                })
            {
                return Some(*receiver);
            }
            true
        }
        WrittenCallee::Free { terminal } => {
            imports
                .bind_callee(*terminal, false)
                .is_some_and(|(module, name)| {
                    profile.matches(
                        module,
                        name,
                        super::factory_profile::Role::SelectorOperator,
                    )
                })
        }
        _ => false,
    };
    if !is_operator {
        return None;
    }
    let parent = call.parent()?;
    if parent.site() != (ParentSite::Argument { index: 0 }) {
        return None;
    }
    let outer = evidence.occurrence_at_span(parent.invocation())?;
    let WrittenCallee::Member { receiver, terminal } = outer.callee() else {
        return None;
    };
    (evidence.slice(*terminal).ok() == Some(super::super::rx::reference::pipe()))
        .then_some(*receiver)
}
