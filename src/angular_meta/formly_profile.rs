//! Written Formly shape selectors. Native type binding is established by the
//! existing TypeScript adapter before this knowledge is used.
use crate::semantic_intelligence::compile_reference;
use std::{collections::BTreeMap, sync::OnceLock};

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

pub(super) struct Profile {
    pub(super) package: &'static str,
    pub(super) field_type: &'static str,
    pub(super) assignment: &'static str,
    pub(super) presence: &'static str,
    roles: BTreeMap<&'static str, Role>,
}

impl Profile {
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

pub(super) fn profile() -> &'static Profile {
    static PROFILE: OnceLock<Profile> = OnceLock::new();
    PROFILE.get_or_init(|| {
        let roles: BTreeMap<_, _> = compile_reference(
            include_str!("formly-reference.json"),
            |row: Row<'static>| Some((row.name, row.role)),
        )
        .expect("valid Formly reference profile")
        .into_iter()
        .collect();
        let one = |role| {
            let mut names = roles
                .iter()
                .filter_map(|(&name, &candidate)| (candidate == role).then_some(name));
            let name = names.next().expect("required Formly selector");
            assert!(names.next().is_none(), "competing Formly selector");
            name
        };
        for role in [Role::Key, Role::Type, Role::Children, Role::Expressions] {
            let _ = one(role);
        }
        Profile {
            package: one(Role::Package),
            field_type: one(Role::FieldType),
            assignment: one(Role::Assignment),
            presence: one(Role::Presence),
            roles,
        }
    })
}
