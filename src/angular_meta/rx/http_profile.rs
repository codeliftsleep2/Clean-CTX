//! Embedded HttpClient API bindings used by the compatibility producer.
use crate::layers::meta::http::RequestRecipe;
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition<'a> {
    api: &'a str,
    #[serde(borrow)]
    recipe: crate::layers::meta::http::RecipeDefinition<'a>,
}

pub(super) fn request_recipe(api: &str) -> Option<&'static RequestRecipe> {
    static PROFILE: OnceLock<BTreeMap<&'static str, RequestRecipe>> = OnceLock::new();
    PROFILE
        .get_or_init(|| {
            crate::semantic_intelligence::compile_reference(
                include_str!("http-reference.json"),
                |definition: Definition<'static>| {
                    Some((definition.api, definition.recipe.compile()?))
                },
            )
            .expect("valid HttpClient reference profile")
            .into_iter()
            .collect()
        })
        .get(api)
}
