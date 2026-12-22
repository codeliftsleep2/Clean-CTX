//! Source-bound syntax operands from the existing Java capture.
use crate::compression::capture_pipeline::CapturedNode;
use std::ops::Range;

#[derive(Debug, Clone)]
pub(crate) struct JavaFieldSyntax {
    pub(crate) owner: Range<usize>,
    pub(crate) owner_name: Range<usize>,
    #[cfg(feature = "angular")]
    pub(crate) field: Range<usize>,
    pub(crate) declarator: Range<usize>,
    pub(crate) name: Range<usize>,
    pub(crate) declared_type: Range<usize>,
    #[cfg(feature = "angular")]
    pub(crate) type_head: Range<usize>,
    #[cfg(feature = "angular")]
    pub(crate) array_rank: usize,
    pub(crate) annotation: Range<usize>,
    pub(crate) annotation_name: Range<usize>,
}

#[derive(Default)]
pub(crate) struct JavaMetadataSyntax {
    pub(crate) fields: Vec<JavaFieldSyntax>,
    #[cfg(feature = "angular")]
    pub(crate) declarations: Vec<JavaDeclarationSyntax>,
}

#[cfg(feature = "angular")]
pub(crate) struct JavaDeclarationSyntax {
    pub(crate) declaration: Range<usize>,
    pub(crate) name: Range<usize>,
    pub(crate) annotation: Range<usize>,
    pub(crate) enclosing_type: Option<Range<usize>>,
}

pub(crate) fn collect(
    tree: &tree_sitter::Tree,
    captures: &[CapturedNode],
    include_declarations: bool,
) -> JavaMetadataSyntax {
    #[cfg(not(feature = "angular"))]
    let _ = include_declarations;
    let root = tree.root_node();
    let mut seen = std::collections::HashSet::new();
    let mut result = JavaMetadataSyntax::default();
    for capture in captures {
        #[cfg(feature = "angular")]
        if include_declarations && matches!(capture.name.as_str(), "class.root" | "interface.root" | "enum.root" | "record.root" | "method.root") {
            let range = (capture.start_byte, capture.end_byte);
            if seen.insert(range) {
                collect_declaration(root, range, &mut result.declarations);
            }
            continue;
        }
        if capture.name != "field.root" {
            continue;
        }
        let range = (capture.start_byte, capture.end_byte);
        if !seen.insert(range) {
            continue;
        }
        let Some(field) = root.descendant_for_byte_range(range.0, range.1)
            .filter(|node| node.kind() == "field_declaration" && (node.start_byte(), node.end_byte()) == range)
        else { continue };
        let Some(owner) = member_declaring_type(field)
        else { continue };
        let (Some(owner_name), Some(declared_type), Some(modifiers)) = (
            owner.child_by_field_name("name"),
            field.child_by_field_name("type"),
            field.named_child(0).filter(|node| node.kind() == "modifiers"),
        ) else { continue };
        #[cfg(feature = "angular")]
        let (element, type_rank) = if declared_type.kind() == "array_type" {
            let Some(element) = declared_type.child_by_field_name("element") else { continue };
            (element, dimensions(declared_type))
        } else {
            (declared_type, 0)
        };
        #[cfg(feature = "angular")]
        let type_head = if element.kind() == "generic_type" {
            element.named_child(0).unwrap_or(element)
        } else {
            element
        };
        let mut cursor = modifiers.walk();
        let annotations: Vec<_> = modifiers.named_children(&mut cursor)
            .filter_map(annotation_spans)
            .collect();
        if annotations.is_empty() {
            continue;
        }
        for declarator in field.named_children(&mut field.walk()).filter(|node| node.kind() == "variable_declarator") {
            let Some(name) = declarator.child_by_field_name("name") else { continue };
            #[cfg(feature = "angular")]
            let array_rank = type_rank + dimensions(declarator);
            for (annotation, annotation_name) in &annotations {
                result.fields.push(JavaFieldSyntax {
                    owner: owner.byte_range(),
                    owner_name: owner_name.byte_range(),
                    #[cfg(feature = "angular")]
                    field: field.byte_range(),
                    declarator: declarator.byte_range(),
                    name: name.byte_range(),
                    declared_type: declared_type.byte_range(),
                    #[cfg(feature = "angular")]
                    type_head: type_head.byte_range(),
                    #[cfg(feature = "angular")]
                    array_rank,
                    annotation: annotation.clone(),
                    annotation_name: annotation_name.clone(),
                });
            }
        }
    }
    result
}

fn annotation_spans(annotation: tree_sitter::Node<'_>) -> Option<(Range<usize>, Range<usize>)> {
    if !matches!(annotation.kind(), "annotation" | "marker_annotation") {
        return None;
    }
    Some((annotation.byte_range(), annotation.child_by_field_name("name")?.byte_range()))
}

fn member_declaring_type(member: tree_sitter::Node<'_>) -> Option<tree_sitter::Node<'_>> {
    let mut body = member.parent()?;
    if body.kind() == "enum_body_declarations" {
        body = body.parent()?;
    }
    let owner = body.parent()?;
    matches!(owner.kind(), "class_declaration" | "interface_declaration" | "enum_declaration" | "record_declaration")
        .then_some(owner)
}

#[cfg(feature = "angular")]
fn collect_declaration(
    root: tree_sitter::Node<'_>,
    range: (usize, usize),
    result: &mut Vec<JavaDeclarationSyntax>,
) {
    let Some(declaration) = root.descendant_for_byte_range(range.0, range.1)
        .filter(|node| (node.start_byte(), node.end_byte()) == range)
    else { return };
    let enclosing_type = match declaration.kind() {
        "class_declaration" | "interface_declaration" | "enum_declaration" | "record_declaration" => None,
        "method_declaration" => {
            let Some(owner) = member_declaring_type(declaration) else { return };
            Some(owner.byte_range())
        }
        _ => return,
    };
    let (Some(name), Some(modifiers)) = (
        declaration.child_by_field_name("name"),
        declaration.named_child(0).filter(|node| node.kind() == "modifiers"),
    ) else { return };
    for (annotation, _) in modifiers.named_children(&mut modifiers.walk()).filter_map(annotation_spans) {
        result.push(JavaDeclarationSyntax {
            declaration: declaration.byte_range(),
            name: name.byte_range(),
            annotation,
            enclosing_type: enclosing_type.clone(),
        });
    }
}

#[cfg(feature = "angular")]
fn dimensions(node: tree_sitter::Node<'_>) -> usize {
    node.child_by_field_name("dimensions").map_or(0, |dimensions| {
        dimensions.children(&mut dimensions.walk()).filter(|child| child.kind() == "[").count()
    })
}
