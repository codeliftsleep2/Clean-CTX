//! Existing syntax and compatibility provider interpretation.
use super::super::string_token_authority::ProviderFields;
use super::super::provider_pair_authority::Strategy;
use super::ProviderBinding;
use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_value_import_binding::ValueImportIndex;
pub(super) fn find_named_class<'tree>(
    node: tree_sitter::Node<'tree>,
    name: &str,
    source: &[u8],
) -> Option<tree_sitter::Node<'tree>> {
    if node.kind() == "class_declaration"
        && node
            .child_by_field_name("name")
            .and_then(|value| value.utf8_text(source).ok())
            == Some(name)
    {
        return Some(node);
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .find_map(|child| find_named_class(child, name, source))
}

pub(crate) fn decorator_owner(class: tree_sitter::Node<'_>) -> tree_sitter::Node<'_> {
    class
        .parent()
        .filter(|parent| parent.kind() == "export_statement")
        .unwrap_or(class)
}

pub(super) fn provider_array<'tree>(
    source: &str,
    class: tree_sitter::Node<'tree>,
    imports: &ValueImportIndex<'_, '_>,
) -> Option<tree_sitter::Node<'tree>> {
    use super::super::class_role_reference::{CORE, written_role};
    use super::super::decorators::ClassKind;
    let decorator_owner = decorator_owner(class);
    let mut cursor = decorator_owner.walk();
    for decorator in decorator_owner
        .named_children(&mut cursor)
        .filter(|node| node.kind() == "decorator")
    {
        let call = decorator.named_child(0)?;
        if call.kind() != "call_expression" {
            continue;
        }
        let function = call.child_by_field_name("function")?;
        let decorator_name = function.utf8_text(source.as_bytes()).ok()?;
        if !matches!(written_role(decorator_name), Some(ClassKind::Component | ClassKind::Module)) {
            continue;
        }
        let span = SourceSpan::new(function.start_byte(), function.end_byte()).ok()?;
        if !imports
            .bind_named(span, false, false)
            .is_some_and(|binding| binding.module_specifier == CORE && binding.imported_name == decorator_name)
        {
            continue;
        }
        let arguments = call.child_by_field_name("arguments")?;
        let object = first_descendant_kind(arguments, "object")?;
        let field = super::super::provider_position::Position::Ordinary.field();
        if let Some(value) = pair_value(object, field, source.as_bytes())
            && value.kind() == "array"
        {
            return Some(value);
        }
    }
    None
}

pub(super) struct WrittenOperands<'tree> {
    pub(super) token: Option<tree_sitter::Node<'tree>>,
    strategies: [Option<tree_sitter::Node<'tree>>; 4],
}

impl<'tree> WrittenOperands<'tree> {
    const STRATEGIES: [Strategy; 4] = [
        Strategy::Class,
        Strategy::Factory,
        Strategy::Existing,
        Strategy::Value,
    ];

    pub(super) fn select(entry: tree_sitter::Node<'tree>, source: &[u8]) -> Self {
        let mut fields = Self {
            token: None,
            strategies: [None; 4],
        };
        if entry.kind() != "object" {
            return fields;
        }
        let token = super::super::provider_pair_authority::token_field();
        let strategy_fields = Self::STRATEGIES.map(Strategy::field);
        for pair in entry.named_children(&mut entry.walk()).filter(|node| node.kind() == "pair") {
            let Some(key) = pair.child_by_field_name("key").and_then(|key| key.utf8_text(source).ok()) else {
                continue;
            };
            let Some(value) = pair.child_by_field_name("value") else {
                continue;
            };
            // Preserve the written compatibility selector's first concrete pair.
            // Native proof selects independently and refuses competing fields.
            if key == token {
                fields.token.get_or_insert(value);
            } else if let Some(index) = strategy_fields.iter().position(|field| *field == key) {
                fields.strategies[index].get_or_insert(value);
            }
        }
        fields
    }

    pub(super) fn strategy(&self, strategy: Strategy) -> Option<tree_sitter::Node<'tree>> {
        Self::STRATEGIES
            .iter()
            .zip(self.strategies)
            .find_map(|(candidate, value)| (*candidate == strategy).then_some(value))
            .flatten()
    }
}

pub(super) fn parse_provider(
    imports: &ValueImportIndex<'_, '_>,
    source: &str,
    root: tree_sitter::Node<'_>,
    (entry, written): (tree_sitter::Node<'_>, &WrittenOperands<'_>),
    proved_token_label: Option<String>,
    retained_fields: Option<(
        &crate::ir::typescript_resolution::TypeScriptAuthority,
        &ProviderFields<'_>,
    )>,
) -> Option<ProviderBinding> {
    if entry.kind() == "identifier"
        || (entry.kind() == "member_expression" && proved_token_label.is_some())
    {
        let identity =
            proved_token_label.or_else(|| reference_identity(imports, source, root, entry))?;
        return Some(ProviderBinding {
            token: identity.clone(),
            strategy: Strategy::Class,
            endpoint: identity,
            factory_declaration: false,
        });
    }
    if entry.kind() != "object" {
        return None;
    }
    let token_node = written.token?;
    let token =
        proved_token_label.or_else(|| token_identity(imports, source, root, token_node))?;
    let mut selected = [Strategy::Class, Strategy::Factory, Strategy::Value]
        .into_iter()
        .filter_map(|strategy| {
            written.strategy(strategy).map(|node| (strategy, node))
        });
    let (strategy, endpoint_node) = selected.next()?;
    if selected.next().is_some() {
        return None;
    }
    let mut factory_declaration = false;
    let endpoint = match strategy {
        Strategy::Class | Strategy::Factory => {
            if let Some((authority, fields)) = retained_fields {
                let declaration = proved_field_reference(
                    authority,
                    fields,
                    strategy.field(),
                    SourceSpan::new(endpoint_node.start_byte(), endpoint_node.end_byte()).ok()?,
                )?;
                factory_declaration = strategy == Strategy::Factory
                    && declaration.kind == "function_declaration";
                declaration.name.clone()
            } else {
                reference_identity(imports, source, root, endpoint_node)?
            }
        }
        Strategy::Value => {
            if let Some((authority, fields)) = retained_fields
                && matches!(endpoint_node.kind(), "identifier" | "member_expression")
            {
                proved_field_reference(
                    authority,
                    fields,
                    Strategy::Value.field(),
                    SourceSpan::new(endpoint_node.start_byte(), endpoint_node.end_byte()).ok()?,
                )?
                .name
                .clone()
            } else {
                value_identity(imports, source, root, endpoint_node)?
            }
        }
        Strategy::Existing => return None,
    };
    Some(ProviderBinding {
        token,
        strategy,
        endpoint,
        factory_declaration,
    })
}

/// Retained provider fields and the exact native occurrence must agree.
#[cfg(all(test, feature = "angular"))]
pub(crate) fn proved_reference<'a>(
    authority: &'a crate::ir::typescript_resolution::TypeScriptAuthority,
    array: &'a crate::ir::typescript_resolution::declaration_facets::ExpressionFacet,
    field: &str,
    span: SourceSpan,
) -> Option<&'a crate::ir::typescript_resolution::DeclarationId> {
    let fields = ProviderFields::new(&super::super::provider_composition::entries(
        authority, array, true,
    ));
    proved_field_reference(authority, &fields, field, span)
}

fn proved_field_reference<'a>(
    authority: &'a crate::ir::typescript_resolution::TypeScriptAuthority,
    fields: &ProviderFields<'_>,
    field: &str,
    span: SourceSpan,
) -> Option<&'a crate::ir::typescript_resolution::DeclarationId> {
    let expression = fields.get(field, span.start_byte(), span.end_byte())?;
    let crate::ir::typescript_resolution::declaration_facets::ExpressionValue::Reference(
        crate::ir::typescript_resolution::Resolution::Resolved(id),
    ) = &expression.value
    else {
        return None;
    };
    authority
        .value_reference_at(span)
        .filter(|native| *native == id)
}

fn token_identity(
    imports: &ValueImportIndex<'_, '_>,
    source: &str,
    root: tree_sitter::Node<'_>,
    node: tree_sitter::Node<'_>,
) -> Option<String> {
    match node.kind() {
        "identifier" => reference_identity(imports, source, root, node),
        "string" => node
            .named_child(0)
            .and_then(|fragment| fragment.utf8_text(source.as_bytes()).ok())
            .map(str::to_owned),
        _ => None,
    }
}

fn value_identity(
    imports: &ValueImportIndex<'_, '_>,
    source: &str,
    root: tree_sitter::Node<'_>,
    node: tree_sitter::Node<'_>,
) -> Option<String> {
    match node.kind() {
        "identifier" => reference_identity(imports, source, root, node),
        "string" | "number" | "true" | "false" | "null" => {
            node.utf8_text(source.as_bytes()).ok().map(str::to_owned)
        }
        _ => None,
    }
}

pub(crate) fn reference_identity(
    imports: &ValueImportIndex<'_, '_>,
    source: &str,
    root: tree_sitter::Node<'_>,
    reference: tree_sitter::Node<'_>,
) -> Option<String> {
    if reference.kind() != "identifier" {
        return None;
    }
    let written = reference.utf8_text(source.as_bytes()).ok()?;
    let span = SourceSpan::new(reference.start_byte(), reference.end_byte()).ok()?;
    if let Some(binding) = imports.bind_named(span, false, false) {
        return Some(binding.imported_name);
    }
    let mut matches = Vec::new();
    collect_local_value_declarations(root, written, source.as_bytes(), &mut matches);
    let [identity] = matches.as_slice() else {
        return None;
    };
    Some(identity.clone())
}

fn collect_local_value_declarations(
    node: tree_sitter::Node<'_>,
    name: &str,
    source: &[u8],
    output: &mut Vec<String>,
) {
    let candidate = match node.kind() {
        "class_declaration" | "function_declaration" => node.child_by_field_name("name"),
        "variable_declarator" => node.child_by_field_name("name"),
        _ => None,
    };
    if let Some(candidate) = candidate
        && matches!(candidate.kind(), "identifier" | "type_identifier")
        && candidate.utf8_text(source).ok() == Some(name)
    {
        output.push(name.to_owned());
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_local_value_declarations(child, name, source, output);
    }
}

pub(super) fn pair_value<'tree>(
    object: tree_sitter::Node<'tree>,
    expected_key: &str,
    source: &[u8],
) -> Option<tree_sitter::Node<'tree>> {
    let mut cursor = object.walk();
    object
        .named_children(&mut cursor)
        .filter(|node| node.kind() == "pair")
        .find_map(|pair| {
            let key = pair.child_by_field_name("key")?;
            (key.utf8_text(source).ok()? == expected_key)
                .then(|| pair.child_by_field_name("value"))
                .flatten()
        })
}

fn first_descendant_kind<'tree>(
    node: tree_sitter::Node<'tree>,
    kind: &str,
) -> Option<tree_sitter::Node<'tree>> {
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.kind() == kind {
            return Some(child);
        }
        if let Some(found) = first_descendant_kind(child, kind) {
            return Some(found);
        }
    }
    None
}
