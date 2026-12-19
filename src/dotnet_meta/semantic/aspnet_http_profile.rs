//! Embedded ASP.NET verb mappings shared by compatibility projection and resolution.
#[cfg(feature = "csharp")]
use crate::ir::csharp_resolution::CSharpResolvedAttribute;
use crate::layers::meta::http::Method;
use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition<'a> {
    identity: &'a str,
    method: &'a str,
    #[serde(default)]
    detect: bool,
}

struct Verb {
    written_prefix: String,
    method: Method,
    detection: Option<Detection>,
}

struct Detection {
    name: &'static str,
    argument_prefix: String,
}

fn profile() -> &'static [(&'static str, Verb)] {
    static PROFILE: OnceLock<Vec<(&'static str, Verb)>> = OnceLock::new();
    PROFILE.get_or_init(|| {
        crate::semantic_intelligence::compile_reference(
            include_str!("aspnet-http-reference.json"),
            |definition: Definition<'static>| {
                let (_, terminal) = definition.identity.rsplit_once('.')?;
                let written = terminal.strip_suffix("Attribute")?;
                if written.is_empty() {
                    return None;
                }
                Some((
                    definition.identity,
                    Verb {
                        written_prefix: format!("[{written}"),
                        method: Method::from_token(definition.method)?,
                        detection: definition.detect.then(|| Detection {
                            name: written,
                            argument_prefix: format!("[{written}("),
                        }),
                    },
                ))
            },
        )
        .expect("valid ASP.NET HTTP reference profile")
    })
}

pub(in crate::dotnet_meta) fn detection_signals() -> impl Iterator<Item = (&'static str, &'static str)> {
    profile().iter().filter_map(|(_, verb)| {
        verb.detection
            .as_ref()
            .map(|signal| (signal.name, signal.argument_prefix.as_str()))
    })
}

pub(in crate::dotnet_meta) fn written_methods() -> impl Iterator<Item = (&'static str, Method)> {
    profile().iter().map(|(_, verb)| (verb.written_prefix.as_str(), verb.method))
}

#[cfg(feature = "csharp")]
pub(super) fn identities() -> impl Iterator<Item = &'static str> {
    profile().iter().map(|(identity, _)| *identity)
}

#[cfg(feature = "csharp")]
pub(super) fn resolved_method(
    attribute: &CSharpResolvedAttribute,
) -> Option<(&'static str, Method)> {
    let observed = crate::semantic_intelligence::csharp::external_attribute_identity(attribute)?;
    method_for_identity(observed)
}

#[cfg(feature = "csharp")]
fn method_for_identity(observed: &str) -> Option<(&'static str, Method)> {
    profile()
        .iter()
        .find(|(identity, _)| *identity == observed)
        .map(|(identity, verb)| (*identity, verb.method))
}
