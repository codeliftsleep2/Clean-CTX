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
    pub(crate) occurrence: EndpointOccurrence<'a>,
    pub(crate) attribute_identity: String,
    pub(crate) method: Method,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct EndpointOccurrence<'a> {
    pub(crate) action: CanonicalDeclaration,
    pub(crate) attribute: CSharpSourceSpan,
    pub(crate) literal: Option<(usize, usize)>,
    pub(crate) prefix_literal: Option<(usize, usize)>,
    pub(crate) template: Option<Cow<'a, str>>,
}

impl<'a> std::ops::Deref for EndpointFact<'a> {
    type Target = EndpointOccurrence<'a>;

    fn deref(&self) -> &Self::Target {
        &self.occurrence
    }
}

impl EndpointFact<'_> {
    #[cfg(feature = "angular")]
    pub(crate) fn into_owned(self) -> EndpointFact<'static> {
        EndpointFact {
            occurrence: self.occurrence.into_owned(),
            attribute_identity: self.attribute_identity,
            method: self.method,
        }
    }
}

impl EndpointOccurrence<'_> {
    #[cfg(feature = "angular")]
    fn into_owned(self) -> EndpointOccurrence<'static> {
        EndpointOccurrence {
            action: self.action,
            attribute: self.attribute,
            literal: self.literal,
            prefix_literal: self.prefix_literal,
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

#[cfg(feature = "angular")]
#[derive(Debug)]
pub(crate) enum RetainedEndpoint {
    Embedded(EndpointFact<'static>),
    Occurrence(EndpointOccurrence<'static>),
}

#[cfg(feature = "angular")]
impl RetainedEndpoint {
    pub(crate) fn occurrence(&self) -> &EndpointOccurrence<'static> {
        match self {
            Self::Embedded(fact) => &fact.occurrence,
            Self::Occurrence(occurrence) => occurrence,
        }
    }

    pub(crate) fn embedded(&self) -> Option<&EndpointFact<'static>> {
        match self {
            Self::Embedded(fact) => Some(fact),
            Self::Occurrence(_) => None,
        }
    }
}

#[cfg(feature = "angular")]
pub(crate) fn retain_occurrences(
    classes: &[CSharpResolvedClass],
    file: &str,
    revision: &str,
    source: &str,
) -> Vec<RetainedEndpoint> {
    project_occurrences(classes, file, revision, source, |_, attribute| {
        Some(aspnet_http_profile::resolved_method(attribute))
    })
    .map(|(occurrence, embedded)| {
        let occurrence = occurrence.into_owned();
        match embedded {
            Some(verb) => {
                let fact = embedded_fact(occurrence, verb);
                trace_endpoint(&fact);
                RetainedEndpoint::Embedded(fact)
            }
            None => RetainedEndpoint::Occurrence(occurrence),
        }
    })
    .collect()
}

pub(super) fn positional_literal<'a>(
    attribute: &CSharpResolvedAttribute,
    file: &str,
    source: &'a str,
) -> Option<(&'a str, (usize, usize))> {
    let (start, end) = attribute.positional_string?;
    (!attribute.without_arguments
        && attribute.file == file
        && attribute.span.start_byte < start
        && start <= end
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

fn absolute_marker(template: &str) -> &str {
    template
        .strip_prefix("~/")
        .map_or(template, |_| &template[1..])
}

fn normalized_prefix(template: &str) -> Option<&str> {
    let template = absolute_marker(template);
    (!template.starts_with("//")).then(|| template.trim_matches('/'))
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
    let facts: Vec<_> = project_occurrences(classes, file, revision, source, |_, attribute| {
        aspnet_http_profile::resolved_method(attribute)
    })
    .map(|(occurrence, verb)| embedded_fact(occurrence, verb))
    .collect();
    for fact in &facts {
        trace_endpoint(fact);
    }
    facts
}

fn embedded_fact<'a>(
    occurrence: EndpointOccurrence<'a>,
    (identity, method): (&str, Method),
) -> EndpointFact<'a> {
    EndpointFact {
        occurrence,
        attribute_identity: identity.to_owned(),
        method,
    }
}

pub(crate) fn action_attributes<'a>(
    action: CSharpSourceSpan,
    file: &str,
    attributes: &'a [CSharpResolvedAttribute],
) -> impl Iterator<Item = &'a CSharpResolvedAttribute> {
    attributes.iter().filter(move |attribute| {
        !attribute.explicit_target
            && attribute.file == file
            && action.start_byte <= attribute.span.start_byte
            && attribute.span.end_byte <= action.end_byte
    })
}

pub(crate) fn canonical_action(
    source: &str,
    revision: &str,
    span: CSharpSourceSpan,
    name: &str,
) -> CanonicalDeclaration {
    CanonicalDeclaration {
        source: source.into(),
        source_hash: revision.into(),
        start: span.start_byte,
        end: span.end_byte,
        name: name.into(),
        kind: "method_declaration".into(),
    }
}

fn trace_endpoint(fact: &EndpointFact<'_>) {
    tracing::trace!(
                target: "clean_ctx::semantic_http",
                method = %fact.method,
                attribute_identity = %fact.attribute_identity,
                action_start = fact.action.start,
                attribute_start = fact.attribute.start_byte,
                literal_start = ?fact.literal.map(|span| span.0),
                prefix_start = ?fact.prefix_literal.map(|span| span.0),
                template_bytes = ?fact.template.as_deref().map(str::len),
                fixed_route_arity = ?fact.shape().arity(),
                "Source-owned ASP.NET HTTP endpoint evidence"
    );
}

#[cfg(test)]
pub(crate) fn project_with_verbs<'a>(
    classes: &[CSharpResolvedClass],
    file: &str,
    revision: &str,
    source: &'a str,
    mut resolve_verb: impl FnMut(CSharpSourceSpan, &str, &CSharpResolvedAttribute) -> Option<Method>,
) -> Vec<EndpointFact<'a>> {
    project_occurrences(classes, file, revision, source, |action, attribute| {
        let identity =
            crate::semantic_intelligence::csharp::external_attribute_identity(attribute)?;
        let method = resolve_verb(action, identity, attribute)?;
        Some((identity.to_owned(), method))
    })
    .map(|(occurrence, (attribute_identity, method))| EndpointFact {
        occurrence,
        attribute_identity,
        method,
    })
    .collect()
}

fn project_occurrences<'a, 'input, Evidence>(
    classes: &'input [CSharpResolvedClass],
    file: &'input str,
    revision: &'input str,
    source: &'a str,
    mut select: impl FnMut(CSharpSourceSpan, &CSharpResolvedAttribute) -> Option<Evidence>,
) -> impl Iterator<Item = (EndpointOccurrence<'a>, Evidence)> {
    classes
        .iter()
        .filter(move |class| {
            class.files.iter().any(|owner| owner == file) && is_resolved_aspnet_controller(class)
        })
        .flat_map(move |class| {
            let prefix = class_prefix(class, file, source);
            class
                .methods
                .iter()
                .filter(move |method| method.file == file)
                .map(move |method| (method, prefix))
        })
        .flat_map(move |(method, prefix)| {
            let mut fallback = None;
            action_attributes(method.span, file, &method.attributes)
                .map(move |attribute| {
                    let (exact, sibling_route) = if attribute.without_arguments {
                        *fallback.get_or_insert_with(|| {
                            action_route_fallback(action_attributes(
                                method.span,
                                file,
                                &method.attributes,
                            ))
                        })
                    } else {
                        (false, None)
                    };
                    (method, prefix, exact, sibling_route, attribute)
                })
        })
        .filter_map(
            move |(method, prefix, allows_route_fallback, sibling_route, attribute)| {
                let span = attribute.span;
                let evidence = select(method.span, attribute)?;
                let action = canonical_action(file, revision, method.span, &method.name);
                let argument = positional_literal(attribute, file, source).or_else(|| {
                    if !allows_route_fallback {
                        return None;
                    }
                    let route = sibling_route.filter(|candidate| candidate.span != span)?;
                    positional_literal(route, file, source)
                });
                let mut prefix_literal = None;
                let suffix = argument
                    .map(|(text, _)| text)
                    .or_else(|| (allows_route_fallback && sibling_route.is_none()).then_some(""));
                let template = suffix.and_then(|suffix| {
                    let suffix = absolute_marker(suffix);
                    if suffix.starts_with('/') {
                        return (!suffix.starts_with("//")).then_some(Cow::Borrowed(suffix));
                    }
                    let (prefix, span) = prefix?;
                    let prefix = normalized_prefix(prefix)?;
                    prefix_literal = Some(span);
                    Some(Cow::Owned(if suffix.is_empty() {
                        format!("/{prefix}")
                    } else if prefix.is_empty() {
                        format!("/{suffix}")
                    } else {
                        format!("/{prefix}/{suffix}")
                    }))
                });
                Some((
                    EndpointOccurrence {
                        action,
                        attribute: span,
                        literal: argument.map(|(_, span)| span),
                        prefix_literal,
                        template,
                    },
                    evidence,
                ))
            },
        )
}

fn action_route_fallback<'a>(
    attributes: impl Iterator<Item = &'a CSharpResolvedAttribute>,
) -> (bool, Option<&'a CSharpResolvedAttribute>) {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|work| {
        work.csharp_aspnet_route_fallback_scans += 1;
    });
    let mut sibling_route = None;
    for attribute in attributes {
        if resolved_attribute_is(attribute, ASPNET_ROUTE_ATTRIBUTE) {
            if sibling_route.replace(attribute).is_none() {
                continue;
            }
        } else if attribute.without_arguments
            && aspnet_http_profile::resolved_method(attribute).is_some()
        {
            continue;
        }
        return (false, None);
    }
    (true, sibling_route)
}
