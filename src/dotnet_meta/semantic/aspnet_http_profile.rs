//! Embedded ASP.NET verb mappings shared by compatibility projection and resolution.
use crate::{
    ir::csharp_resolution::CSharpResolvedAttribute,
    layers::meta::http::{EndpointRecipe, Method},
};
use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition<'a> {
    identity: &'a str,
    method: &'a str,
}

fn profile() -> &'static [(&'static str, Method)] {
    static PROFILE: OnceLock<Vec<(&'static str, Method)>> = OnceLock::new();
    PROFILE.get_or_init(|| {
        crate::layers::meta::http::compile_reference(
            include_str!("aspnet-http-reference.json"),
            |definition: Definition<'static>| {
                Some((
                    definition.identity,
                    EndpointRecipe::decode(definition.method)?.method_only()?,
                ))
            },
        )
        .expect("valid ASP.NET HTTP reference profile")
    })
}

pub(super) fn identities() -> impl Iterator<Item = &'static str> {
    profile().iter().map(|&(identity, _)| identity)
}

pub(super) fn resolved_method(
    attribute: &CSharpResolvedAttribute,
) -> Option<(&'static str, Method)> {
    let observed = crate::semantic_intelligence::csharp::external_attribute_identity(attribute)?;
    method_for_identity(observed)
}

pub(super) fn method_for_identity(observed: &str) -> Option<(&'static str, Method)> {
    profile()
        .iter()
        .copied()
        .find(|&(identity, _)| identity == observed)
}
