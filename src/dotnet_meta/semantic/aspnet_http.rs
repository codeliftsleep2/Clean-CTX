//! Source-owned HTTP attribute projection. Deployment and overload evidence
//! are separate from the written action identity.
use super::{ASPNET_HTTP_ATTRIBUTES, is_resolved_aspnet_controller, resolved_attribute_is};
use crate::{
    ir::csharp_resolution::{CSharpResolvedClass, CSharpSourceSpan},
    layers::meta::canonical_endpoint::CanonicalDeclaration,
};

#[cfg(test)]
#[path = "../../tests/semantic_intelligence/aspnet_http_facts.rs"]
mod tests;

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct EndpointFact<'a> {
    pub(crate) action: CanonicalDeclaration,
    pub(crate) attribute: CSharpSourceSpan,
    pub(crate) literal: (usize, usize),
    pub(crate) attribute_identity: &'static str,
    pub(crate) method: String,
    pub(crate) template: &'a str,
}

/// Absolute, explicit verb-attribute routes need no class prefix synthesis.
/// A fact records a framework declaration, with no assertion of a live route.
pub(crate) fn project<'a>(
    classes: &[CSharpResolvedClass],
    file: &str,
    revision: &str,
    source: &'a str,
) -> Vec<EndpointFact<'a>> {
    classes
        .iter()
        .filter(|class| {
            class.files.iter().any(|owner| owner == file) && is_resolved_aspnet_controller(class)
        })
        .flat_map(|class| class.methods.iter())
        .filter(|method| method.file == file)
        .flat_map(|method| {
            method.attributes.iter().filter_map(move |attribute| {
                if attribute.file != file {
                    return None;
                }
                let literal = attribute.positional_string?;
                let span = attribute.span;
                if method.span.start_byte > span.start_byte
                    || span.end_byte > method.span.end_byte
                    || span.start_byte >= literal.0
                    || literal.0 >= literal.1
                    || literal.1 >= span.end_byte
                {
                    return None;
                }
                let template = source.get(literal.0..literal.1)?;
                if !template.starts_with('/') || template.starts_with("//") {
                    return None;
                }
                let identity = ASPNET_HTTP_ATTRIBUTES
                    .iter()
                    .copied()
                    .find(|identity| resolved_attribute_is(attribute, identity))?;
                let method_name = identity
                    .strip_prefix("Microsoft.AspNetCore.Mvc.Http")?
                    .strip_suffix("Attribute")?;
                Some(EndpointFact {
                    action: CanonicalDeclaration {
                        source: file.into(),
                        source_hash: revision.into(),
                        start: method.span.start_byte,
                        end: method.span.end_byte,
                        name: method.name.clone(),
                        kind: "method_declaration".into(),
                    },
                    attribute: span,
                    literal,
                    attribute_identity: identity,
                    method: method_name.to_ascii_uppercase(),
                    template,
                })
            })
        })
        .collect()
}
