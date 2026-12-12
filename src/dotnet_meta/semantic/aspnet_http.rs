//! Source-owned HTTP attribute projection. Deployment and overload evidence
//! are separate from the written action identity.
use super::{
    ASPNET_ROUTE_ATTRIBUTE, aspnet_http_profile, is_resolved_aspnet_controller,
    resolved_attribute_is,
};
use crate::{
    ir::csharp_resolution::{CSharpResolvedAttribute, CSharpResolvedClass, CSharpSourceSpan},
    layers::meta::canonical_endpoint::CanonicalDeclaration,
    layers::meta::http::{Method, RouteShape},
};
use std::borrow::Cow;

#[cfg(test)]
#[path = "../../tests/semantic_intelligence/aspnet_http_facts.rs"]
pub(crate) mod tests;

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct EndpointFact<'a> {
    pub(crate) action: CanonicalDeclaration,
    pub(crate) attribute: CSharpSourceSpan,
    pub(crate) literal: Option<(usize, usize)>,
    pub(crate) prefix_literal: Option<(usize, usize)>,
    pub(crate) attribute_identity: &'static str,
    pub(crate) method: Method,
    pub(crate) template: Option<Cow<'a, str>>,
}

impl EndpointFact<'_> {
    #[cfg(feature = "angular")]
    pub(crate) fn into_owned(self) -> EndpointFact<'static> {
        EndpointFact {
            action: self.action,
            attribute: self.attribute,
            literal: self.literal,
            prefix_literal: self.prefix_literal,
            attribute_identity: self.attribute_identity,
            method: self.method,
            template: self
                .template
                .map(|template| Cow::Owned(template.into_owned())),
        }
    }

    pub(crate) fn shape(&self) -> RouteShape<'_> {
        self.template
            .as_deref()
            .map_or(RouteShape::Unqualified, RouteShape::from_written)
    }
}

fn positional_literal<'a>(
    attribute: &CSharpResolvedAttribute,
    file: &str,
    source: &'a str,
) -> Option<(&'a str, (usize, usize))> {
    let (start, end) = attribute.positional_string?;
    (attribute.file == file
        && attribute.span.start_byte < start
        && start < end
        && end < attribute.span.end_byte)
        .then_some(())?;
    Some((source.get(start..end)?, (start, end)))
}

fn class_prefix<'a>(
    class: &CSharpResolvedClass,
    file: &str,
    source: &'a str,
) -> Option<(&'a str, (usize, usize))> {
    // Multiple declarations, including ones with unavailable arguments,
    // cannot establish a single class route prefix.
    let mut attributes = class.attributes.iter().filter(|attribute| {
        !attribute.explicit_target && resolved_attribute_is(attribute, ASPNET_ROUTE_ATTRIBUTE)
    });
    let attribute = attributes.next()?;
    if attributes.next().is_some() {
        return None;
    }
    positional_literal(attribute, file, source)
}

/// Retain each resolved verb occurrence, independently qualifying its route.
/// One exact class prefix can compose with a source-owned relative template.
/// These facts make no assertion about deployed action registration.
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
        .flat_map(|class| {
            let prefix = class_prefix(class, file, source);
            class
                .methods
                .iter()
                .filter(move |method| method.file == file)
                .map(move |method| (method, prefix))
        })
        .flat_map(|(method, prefix)| {
            method.attributes.iter().filter_map(move |attribute| {
                let span = attribute.span;
                if attribute.explicit_target
                    || attribute.file != file
                    || method.span.start_byte > span.start_byte
                    || span.end_byte > method.span.end_byte
                {
                    return None;
                }
                let (identity, verb) = aspnet_http_profile::resolved_method(attribute)?;
                let argument = positional_literal(attribute, file, source);
                let mut prefix_literal = None;
                let template = argument.and_then(|(suffix, _)| {
                    let suffix = suffix.strip_prefix("~/").map_or(suffix, |_| &suffix[1..]);
                    if suffix.starts_with('/') {
                        return (!suffix.starts_with("//")).then_some(Cow::Borrowed(suffix));
                    }
                    let (prefix, span) = prefix?;
                    let prefix = if prefix.starts_with("~/") {
                        &prefix[1..]
                    } else {
                        prefix
                    };
                    if prefix.starts_with("//") {
                        return None;
                    }
                    let prefix = prefix.trim_matches('/');
                    prefix_literal = Some(span);
                    Some(Cow::Owned(if prefix.is_empty() {
                        format!("/{suffix}")
                    } else {
                        format!("/{prefix}/{suffix}")
                    }))
                });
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
                    literal: argument.map(|(_, span)| span),
                    prefix_literal,
                    attribute_identity: identity,
                    method: verb,
                    template,
                })
            })
        })
        .collect()
}
