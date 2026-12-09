//! Literal directive metadata feeds the same host binding candidate lookup.

use super::{Bindings, Family, Fields, names, node_span, ordinary_instance, ordinary_key};
use crate::angular_meta::{class_role_authority::decorator_role, decorators::ClassKind};
use crate::ir::typescript_resolution::{
    DeclarationId, Resolution, TypeScriptAuthority, declaration_facets::ExpressionValue,
    member_declarations::field_identity,
};
use crate::layers::meta::canonical_endpoint::CanonicalDeclaration;
use crate::mcp::tool_handlers::query::angular_query_inheritance::identity;
use serde_json::{Value, json};
use tree_sitter::Node;

pub(super) struct Metadata<'a, 'tree> {
    decorator: &'a DeclarationId,
    decorator_span: (usize, usize),
    pub(super) inputs: Option<Property<'tree>>,
    pub(super) outputs: Option<Property<'tree>>,
}

pub(super) enum Property<'tree> {
    Written(Node<'tree>),
    Competing,
}

pub(super) fn inspect<'a, 'tree>(
    proof: &'a TypeScriptAuthority,
    target: &DeclarationId,
    source: &str,
    root: Node<'tree>,
    kind: ClassKind,
) -> Option<Metadata<'a, 'tree>> {
    let facet = proof
        .declaration_facets
        .iter()
        .find(|facet| facet.declaration == *target)?;
    let mut directives = facet.decorators.iter().filter(|decorator| {
        matches!(&decorator.callee.value, ExpressionValue::Reference(binding)
            if decorator_role(proof, binding) == Some(kind))
    });
    let decorator = directives.next()?;
    let [argument] = decorator.arguments.as_slice() else {
        return None;
    };
    let ExpressionValue::Reference(Resolution::Resolved(api)) = &decorator.callee.value else {
        return None;
    };
    if directives.next().is_some() {
        return None;
    }
    let object = root.named_descendant_for_byte_range(argument.start, argument.end)?;
    if object.kind() != "object"
        || object.start_byte() != argument.start
        || object.end_byte() != argument.end
    {
        return None;
    }
    let mut metadata = Metadata {
        decorator: api,
        decorator_span: (decorator.start, decorator.end),
        inputs: None,
        outputs: None,
    };
    let mut cursor = object.walk();
    for member in object
        .named_children(&mut cursor)
        .filter(|node| node.kind() != "comment")
    {
        let property = match ordinary_key(member, source)?.as_str() {
            "inputs" => &mut metadata.inputs,
            "outputs" => &mut metadata.outputs,
            _ => continue,
        };
        *property = Some(if property.is_some() {
            Property::Competing
        } else {
            Property::Written(member)
        });
    }
    Some(metadata)
}

impl Metadata<'_, '_> {
    pub(super) fn append(
        &self,
        target: &DeclarationId,
        source: &str,
        fields: &Fields<'_>,
        result: &mut Bindings,
    ) {
        for (property, family) in [
            (&self.inputs, &mut result.inputs),
            (&self.outputs, &mut result.outputs),
        ] {
            if let Some(property) = property {
                self.append_property(property, target, source, fields, family);
            }
        }
    }

    fn append_property(
        &self,
        property: &Property<'_>,
        target: &DeclarationId,
        source: &str,
        fields: &Fields<'_>,
        family: &mut Family,
    ) {
        let Property::Written(property) = property else {
            family.incomplete = true;
            return;
        };
        let Some(array) = property
            .child_by_field_name("value")
            .filter(|node| node.kind() == "array")
        else {
            family.incomplete = true;
            return;
        };
        let mut cursor = array.walk();
        let mut entry_pending = false;
        for entry in array.children(&mut cursor) {
            match entry.kind() {
                "[" | "]" | "comment" => continue,
                "," => {
                    family.incomplete |= !entry_pending;
                    entry_pending = false;
                    continue;
                }
                _ => entry_pending = true,
            }
            let Some((member, public)) = names(entry, source) else {
                family.incomplete = true;
                continue;
            };
            let Some(field) = fields
                .unique(&member)
                .filter(|field| ordinary_instance(*field, source))
            else {
                family.unresolved_names.insert(public);
                continue;
            };
            let declaration = CanonicalDeclaration::from(&field_identity(target, field, &member));
            let evidence = json!({
                "declared_by": identity(target),
                "decorator": identity(self.decorator),
                "decorator_span": {"start_byte":self.decorator_span.0, "end_byte":self.decorator_span.1},
                "property_span": node_span(*property),
                "entry_span": node_span(entry),
                "written_member": member,
                "public_name": public,
            });
            record(family, declaration, public, evidence);
        }
    }
}

fn record(family: &mut Family, declaration: CanonicalDeclaration, public: String, evidence: Value) {
    if let Some(existing) = family.declarations.get(&declaration) {
        if existing != &public {
            family.unresolved_names.insert(existing.clone());
            family.unresolved_names.insert(public);
            return;
        }
    } else {
        family.record(declaration.clone(), Some(public));
    }
    family
        .metadata
        .entry(declaration)
        .or_default()
        .push(evidence);
}
