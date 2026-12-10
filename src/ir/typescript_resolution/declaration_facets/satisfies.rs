//! Retain the exact object and type children of a demanded satisfies initializer.
use super::{DeclarationId, Demand, DemandedValue, Resolution, Resolver};
use crate::ir::invocation_evidence::SourceSpan;
use std::path::Path;
use tree_sitter::Node;

pub(super) fn typed_root_candidate(
    resolver: &mut Resolver,
    file: &Path,
    initializer: Node<'_>,
) -> bool {
    let Some((value, ty)) = value_and_type(initializer) else {
        return false;
    };
    let Some(source) = resolver.host.read(file) else {
        return false;
    };
    let Ok(span) = SourceSpan::new(ty.start_byte(), ty.end_byte()) else {
        return false;
    };
    matches!(resolver.type_reference(file, &source, span),
        Some(Resolution::Resolved(id)) if supported(value, &id.name))
}

impl Demand<'_> {
    pub(super) fn satisfies_initializer(
        &mut self,
        declaration: Node<'_>,
        id: &DeclarationId,
        source: &str,
    ) -> Option<(usize, usize)> {
        if self.fields.is_empty() || declaration.child_by_field_name("type").is_some() {
            return None;
        }
        let initializer = declaration.child_by_field_name("value")?;
        let (object, ty) = value_and_type(initializer)?;
        let type_span = SourceSpan::new(ty.start_byte(), ty.end_byte()).ok()?;
        let resolution = self
            .resolver
            .type_reference(&id.source, source, type_span)?;
        if !matches!(&resolution, Resolution::Resolved(target) if supported(object, &target.name)) {
            return None;
        }
        self.packages
            .extend(super::super::package_evidence::capture_in_namespace(
                self.resolver,
                &id.source,
                &[(ty.start_byte(), ty.end_byte(), resolution.clone())],
                super::super::Namespace::Type,
            ));
        self.occurrence(
            ty,
            &id.source,
            source,
            DemandedValue::TypeReference(resolution),
        );
        self.occurrence(
            initializer,
            &id.source,
            source,
            DemandedValue::Structure {
                kind: "satisfies".into(),
                children: vec![
                    ("value".into(), object.start_byte(), object.end_byte()),
                    ("type".into(), ty.start_byte(), ty.end_byte()),
                ],
            },
        );
        Some((initializer.start_byte(), initializer.end_byte()))
    }
}

fn value_and_type(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    if node.kind() != "satisfies_expression" || node.has_error() {
        return None;
    }
    let mut cursor = node.walk();
    let mut children = node
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment");
    let object = children.next()?;
    let ty = children.next()?;
    (children.next().is_none()
        && matches!(object.kind(), "object" | "array")
        && matches!(ty.kind(), "type_identifier" | "nested_type_identifier"))
    .then_some((object, ty))
}

fn supported(value: Node<'_>, name: &str) -> bool {
    matches!(
        (value.kind(), name),
        ("object", "ApplicationConfig") | ("array", "Routes")
    )
}
