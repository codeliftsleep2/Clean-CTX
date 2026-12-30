//! Written Formly shape selectors. Native type binding is established by the
//! existing TypeScript adapter before this knowledge is used.
use crate::semantic_intelligence::compile_reference;
use std::collections::BTreeMap;
#[cfg(any(test, not(feature = "typescript")))]
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Role {
    Package,
    FieldType,
    Assignment,
    Key,
    Type,
    Children,
    Presence,
    Expressions,
    ExpressionTarget,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Row<'a> {
    name: &'a str,
    role: Role,
}

pub(crate) struct Profile {
    pub(super) package: String,
    pub(super) field_type: String,
    pub(super) assignment: String,
    pub(super) presence: String,
    roles: BTreeMap<String, Role>,
}

impl Profile {
    #[cfg(feature = "typescript")]
    pub(crate) fn package(&self) -> &str {
        &self.package
    }

    pub(crate) fn compile(source: &str) -> Option<Self> {
        let roles: BTreeMap<_, _> = compile_reference(source, |row: Row<'_>| Some((row.name, row.role)))?.into_iter().collect();
        let one = |role| {
            let mut names = roles.iter().filter_map(|(&name, &candidate)| (candidate == role).then_some(name));
            let name = names.next()?;
            names.next().is_none().then_some(name)
        };
        for role in [Role::Key, Role::Type, Role::Children, Role::Expressions] {
            one(role)?;
        }
        Some(Self {
            package: one(Role::Package)?.to_owned(),
            field_type: one(Role::FieldType)?.to_owned(),
            assignment: one(Role::Assignment)?.to_owned(),
            presence: one(Role::Presence)?.to_owned(),
            roles: roles.into_iter().map(|(name, role)| (name.to_owned(), role)).collect(),
        })
    }

    pub(super) fn property(&self, key: &str) -> Option<Role> {
        self.roles.get(key).copied().filter(|role| {
            matches!(
                role,
                Role::Key | Role::Type | Role::Children | Role::Presence | Role::Expressions
            )
        })
    }

    pub(super) fn expression_target(&self, key: &str) -> bool {
        self.roles.get(key) == Some(&Role::ExpressionTarget)
    }
}

#[cfg(any(test, not(feature = "typescript")))]
pub(in crate::angular_meta) fn profile() -> &'static Profile {
    #[cfg(feature = "typescript")]
    {
        static PROFILE: OnceLock<&'static Profile> = OnceLock::new();
        PROFILE.get_or_init(|| crate::semantic_intelligence::catalog::written_shapes::embedded_plan()
            .formly_profile().expect("compiled embedded Formly profile"))
    }
    #[cfg(not(feature = "typescript"))]
    {
    static PROFILE: OnceLock<Profile> = OnceLock::new();
    PROFILE.get_or_init(|| Profile::compile(include_str!("formly-reference.json")).expect("valid Formly reference profile"))
    }
}
