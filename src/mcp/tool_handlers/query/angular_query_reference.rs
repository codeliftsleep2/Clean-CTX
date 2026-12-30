//! Bootstrap knowledge for current written Angular query declarations.
use crate::angular_meta::class_role_authority::public_api;
use crate::ir::typescript_resolution::{DeclarationId, TypeScriptAuthority};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Syntax {
    Decorator,
    Signal,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Target {
    View,
    Content,
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Form {
    Singular,
    Plural,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct QueryRecipe {
    export: String,
    syntax: Syntax,
    target: Target,
    form: Form,
    #[serde(default)]
    required: bool,
}

impl QueryRecipe {
    pub(super) fn relation(&self) -> &'static str {
        match self.target {
            Target::View => "HasViewQuery",
            Target::Content => "HasContentQuery",
        }
    }

    pub(super) fn plural(&self) -> bool {
        self.form == Form::Plural
    }
}

pub(super) fn recipe(
    authority: &TypeScriptAuthority,
    declaration: &DeclarationId,
    syntax: Syntax,
    required: bool,
) -> Option<&'static QueryRecipe> {
    static INDEX: OnceLock<BTreeMap<String, QueryRecipe>> = OnceLock::new();
    let index = INDEX.get_or_init(|| {
        let rows: Vec<QueryRecipe> = serde_json::from_str(include_str!("angular_query_reference.json"))
            .expect("valid embedded query reference");
        let mut index = BTreeMap::new();
        for row in rows {
            assert!(!row.export.is_empty());
            assert!(!row.required || (row.syntax == Syntax::Signal && row.form == Form::Singular));
            assert!(index.insert(row.export.clone(), row).is_none());
        }
        index
    });
    let row = index.get(&declaration.name)?;
    (row.syntax == syntax && (!required || row.required)
        && public_api(authority, declaration, "@angular/core", &row.export)).then_some(row)
}
