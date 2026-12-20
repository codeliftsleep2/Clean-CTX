//! Private same-class TypeScript `this.<property>` binding evidence.

// Prereq3a intentionally freezes private compilation-local evidence before
// the separately authorized Prereq3b/Store-qualification consumer exists.
#![allow(dead_code)]

use super::invocation_evidence::SourceSpan;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ThisPropertyBinding {
    source_id: String,
    source_hash: String,
    occurrence_span: SourceSpan,
    property_span: SourceSpan,
    enclosing_class_span: SourceSpan,
    declaration_name_span: SourceSpan,
    type_reference_span: Option<SourceSpan>,
}

impl ThisPropertyBinding {
    pub(crate) fn source_id(&self) -> &str {
        &self.source_id
    }

    pub(crate) fn source_hash(&self) -> &str {
        &self.source_hash
    }

    pub(crate) fn occurrence_span(&self) -> SourceSpan {
        self.occurrence_span
    }

    pub(crate) fn property_span(&self) -> SourceSpan {
        self.property_span
    }

    pub(crate) fn enclosing_class_span(&self) -> SourceSpan {
        self.enclosing_class_span
    }

    pub(crate) fn declaration_name_span(&self) -> SourceSpan {
        self.declaration_name_span
    }

    pub(crate) fn type_reference_span(&self) -> Option<SourceSpan> {
        self.type_reference_span
    }
}

/// Bind one exact supported `this.<property>` occurrence to its same-class
/// constructor parameter-property declaration. Unsupported syntax fails closed.
pub(crate) fn bind_this_property(
    source_id: &str,
    source: &str,
    occurrence_span: SourceSpan,
) -> Option<ThisPropertyBinding> {
    let language = crate::compression::language::safe_typescript_language()?;
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).ok()?;
    let tree = parser.parse(source, None)?;
    bind_this_property_in_tree(source_id, source, occurrence_span, tree.root_node())
}

pub(crate) fn bind_this_property_in_tree(
    source_id: &str,
    source: &str,
    occurrence_span: SourceSpan,
    root: tree_sitter::Node<'_>,
) -> Option<ThisPropertyBinding> {
    if root.has_error() {
        return None;
    }

    let occurrence = root.named_descendant_for_byte_range(
        occurrence_span.start_byte(),
        occurrence_span.end_byte(),
    )?;
    if occurrence.kind() != "member_expression"
        || occurrence.start_byte() != occurrence_span.start_byte()
        || occurrence.end_byte() != occurrence_span.end_byte()
    {
        return None;
    }
    let object = occurrence.child_by_field_name("object")?;
    let property = occurrence.child_by_field_name("property")?;
    if object.kind() != "this" || property.kind() != "property_identifier" {
        return None;
    }
    if occurrence
        .children(&mut occurrence.walk())
        .any(|child| matches!(child.kind(), "optional_chain" | "?."))
    {
        return None;
    }

    let method = enclosing_instance_method(occurrence, source.as_bytes())?;
    let class = enclosing_class(method)?;
    let name = property.utf8_text(source.as_bytes()).ok()?;
    let candidates = parameter_properties(class, name, source.as_bytes());
    let [(declaration, type_reference)] = candidates.as_slice() else {
        return None;
    };

    Some(ThisPropertyBinding {
        source_id: source_id.to_owned(),
        source_hash: crate::cache::content_hash(source.as_bytes()),
        occurrence_span,
        property_span: SourceSpan::new(property.start_byte(), property.end_byte()).ok()?,
        enclosing_class_span: SourceSpan::new(class.start_byte(), class.end_byte()).ok()?,
        declaration_name_span: *declaration,
        type_reference_span: *type_reference,
    })
}

fn enclosing_instance_method<'tree>(
    node: tree_sitter::Node<'tree>,
    source: &[u8],
) -> Option<tree_sitter::Node<'tree>> {
    let mut parent = node.parent()?;
    loop {
        if parent.kind() == "method_definition" {
            if parent
                .children(&mut parent.walk())
                .any(|child| child.kind() == "static")
            {
                return None;
            }
            let name = parent.child_by_field_name("name")?;
            return (name.utf8_text(source).ok()? != "constructor").then_some(parent);
        }
        if matches!(
            parent.kind(),
            "function_declaration"
                | "function_expression"
                | "generator_function_declaration"
                | "generator_function"
                | "arrow_function"
        ) {
            return None;
        }
        parent = parent.parent()?;
    }
}

fn enclosing_class(mut node: tree_sitter::Node<'_>) -> Option<tree_sitter::Node<'_>> {
    loop {
        if node.kind() == "class_declaration" {
            return Some(node);
        }
        node = node.parent()?;
    }
}

/// Find a class that supplies the lexical instance receiver for this value.
/// Only method bodies and field initializers establish the instance context.
/// Arrow functions inherit it. An ordinary function introduces its own this.
#[cfg(feature = "angular")]
pub(crate) fn lexical_instance_class<'tree>(
    mut value: tree_sitter::Node<'tree>,
    source: &[u8],
) -> Option<tree_sitter::Node<'tree>> {
    while let Some(parent) = value.parent() {
        let value_field = match parent.kind() {
            "public_field_definition" => Some("value"),
            "method_definition" => {
                if parent.child_by_field_name("name")?.utf8_text(source).ok()? == "constructor" {
                    return None;
                }
                Some("body")
            }
            "function_declaration"
            | "function_expression"
            | "generator_function"
            | "generator_function_declaration"
            | "class_body" => return None,
            _ => None,
        };
        if let Some(value_field) = value_field {
            if parent.child_by_field_name(value_field) != Some(value)
                || parent
                    .children(&mut parent.walk())
                    .any(|node| node.kind() == "static")
            {
                return None;
            }
            let body = parent.parent().filter(|body| body.kind() == "class_body")?;
            return body.parent().filter(|class| {
                matches!(
                    class.kind(),
                    "class_declaration" | "abstract_class_declaration"
                )
            });
        }
        value = parent;
    }
    None
}

pub(crate) fn parameter_properties(
    class: tree_sitter::Node<'_>,
    name: &str,
    source: &[u8],
) -> Vec<(SourceSpan, Option<SourceSpan>)> {
    let Some(body) = class.child_by_field_name("body") else {
        return Vec::new();
    };
    let mut result = Vec::new();
    let mut body_cursor = body.walk();
    for constructor in body
        .named_children(&mut body_cursor)
        .filter(|node| node.kind() == "method_definition")
        .filter(|node| {
            node.child_by_field_name("name")
                .and_then(|name| name.utf8_text(source).ok())
                == Some("constructor")
        })
    {
        let Some(parameters) = constructor.child_by_field_name("parameters") else {
            continue;
        };
        let mut parameter_cursor = parameters.walk();
        for parameter in parameters
            .named_children(&mut parameter_cursor)
            .filter(|node| matches!(node.kind(), "required_parameter" | "optional_parameter"))
        {
            if !is_parameter_property(parameter) {
                continue;
            }
            let Some(identifier) = parameter
                .child_by_field_name("pattern")
                .or_else(|| parameter.child_by_field_name("name"))
                .filter(|node| node.kind() == "identifier")
            else {
                continue;
            };
            if identifier.utf8_text(source).ok() != Some(name) {
                continue;
            }
            let Some(declaration) =
                SourceSpan::new(identifier.start_byte(), identifier.end_byte()).ok()
            else {
                continue;
            };
            let type_reference = parameter
                .child_by_field_name("type")
                .and_then(|annotation| annotation.named_child(0))
                .and_then(|ty| SourceSpan::new(ty.start_byte(), ty.end_byte()).ok());
            result.push((declaration, type_reference));
        }
    }
    result
}

pub(crate) enum ReceiverDeclaration<'tree> {
    Parameter(SourceSpan),
    Field(tree_sitter::Node<'tree>),
}

pub(crate) fn receiver_declaration<'tree>(
    class: tree_sitter::Node<'tree>,
    client: &str,
    bytes: &[u8],
) -> Option<ReceiverDeclaration<'tree>> {
    let parameters = parameter_properties(class, client, bytes);
    let body = class.child_by_field_name("body")?;
    let mut cursor = body.walk();
    let mut fields = body.named_children(&mut cursor).filter(|candidate| {
        candidate
            .child_by_field_name("name")
            .and_then(|name| name.utf8_text(bytes).ok())
            == Some(client)
    });
    let field = fields.next();
    match (parameters.as_slice(), field, fields.next().is_none()) {
        ([(_, Some(ty))], None, true) => Some(ReceiverDeclaration::Parameter(*ty)),
        ([], Some(field), true) => Some(ReceiverDeclaration::Field(field)),
        _ => None,
    }
}

fn is_parameter_property(parameter: tree_sitter::Node<'_>) -> bool {
    parameter
        .children(&mut parameter.walk())
        .any(|child| matches!(child.kind(), "accessibility_modifier" | "readonly"))
}

#[cfg(test)]
#[path = "../tests/ir/typescript_this_property_binding.rs"]
mod tests;
