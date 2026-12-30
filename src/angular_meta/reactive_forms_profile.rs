//! Canonical constructor and receiver API vocabulary for forms presentation.
use super::ConstructionKind;
use crate::semantic_intelligence::compile_reference_rows;
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Role {
    Builder { written: bool },
    Constructor { shape: ConstructionKind, #[serde(default)] canonical: bool },
    Method { shape: ConstructionKind },
    BuilderMember,
    ValidatorProperty { argument_start: usize },
    ValidatorOwner,
    ValidatorCompose,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Row<'a> {
    module: &'a str,
    name: &'a str,
    role: Role,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileSource<'a> {
    group_fields_argument: usize,
    array_elements_argument: usize,
    #[serde(borrow)]
    apis: Vec<Row<'a>>,
}

pub(crate) struct Profile {
    pub(super) module: String,
    roles: BTreeMap<String, Role>,
    canonical_constructors: [String; 3],
    pub(super) group_fields_argument: usize,
    pub(super) array_elements_argument: usize,
    pub(super) validator_property: String,
    pub(super) validator_argument_start: usize,
    pub(super) validator_prefix: String,
    pub(super) compose_prefix: String,
}

impl Profile {
    #[cfg(feature = "typescript")]
    pub(crate) fn package(&self) -> &str {
        &self.module
    }

    pub(super) fn canonical_constructor(&self, shape: ConstructionKind) -> &str {
        &self.canonical_constructors[constructor_index(shape)]
    }

    pub(super) fn role(&self, name: &str) -> Option<Role> {
        self.roles.get(name).copied()
    }

    pub(super) fn methods(&self) -> impl Iterator<Item = (&str, ConstructionKind)> + '_ {
        self.roles.iter().filter_map(|(name, role)| match role {
            Role::Method { shape } => Some((name.as_str(), *shape)),
            _ => None,
        })
    }
}

fn constructor_index(shape: ConstructionKind) -> usize {
    match shape {
        ConstructionKind::Group => 0,
        ConstructionKind::Control => 1,
        ConstructionKind::Array => 2,
    }
}

impl Profile {
    pub(crate) fn compile(definition: &str) -> Option<Self> {
        let mut module = None;
        let source: ProfileSource<'_> = serde_json::from_str(definition).ok()?;
        let roles: BTreeMap<_, _> = compile_reference_rows(
            source.apis,
            |row: Row<'_>| {
                if row.module.is_empty()
                    || *module.get_or_insert(row.module) != row.module
                    || !super::is_identifier(row.name)
                {
                    return None;
                }
                Some((row.name, row.role))
            },
        )?
        .into_iter()
        .collect();
        let single = |matches: fn(Role) -> bool| {
            let mut matching = roles.iter().filter(|(_, role)| matches(**role));
            let (&name, &role) = matching.next()?;
            matching.next().is_none().then_some((name, role))
        };
        let (validator_property, Role::ValidatorProperty { argument_start }) =
            single(|role| matches!(role, Role::ValidatorProperty { .. }))?
        else {
            return None;
        };
        let (owner, _) = single(|role| matches!(role, Role::ValidatorOwner))?;
        let (compose, _) = single(|role| matches!(role, Role::ValidatorCompose))?;
        let mut constructors = [None; 3];
        for (&name, &role) in &roles {
            if let Role::Constructor { shape, canonical: true } = role
                && constructors[constructor_index(shape)].replace(name).is_some()
            {
                return None;
            }
        }
        let [Some(group), Some(control), Some(array)] = constructors else { return None };
        Some(Self {
            module: module?.to_owned(),
            roles: roles.into_iter().map(|(name, role)| (name.to_owned(), role)).collect(),
            canonical_constructors: [group, control, array].map(str::to_owned),
            group_fields_argument: source.group_fields_argument,
            array_elements_argument: source.array_elements_argument,
            validator_property: validator_property.to_owned(),
            validator_argument_start: argument_start,
            validator_prefix: format!("{owner}."),
            compose_prefix: format!("{owner}.{compose}"),
        })
    }
}

pub(in crate::angular_meta) fn profile() -> &'static Profile {
    #[cfg(feature = "typescript")]
    {
        static PROFILE: OnceLock<&'static Profile> = OnceLock::new();
        PROFILE.get_or_init(|| crate::semantic_intelligence::catalog::written_shapes::embedded_plan()
            .reactive_forms_profile().expect("compiled embedded Reactive Forms profile"))
    }
    #[cfg(not(feature = "typescript"))]
    {
    static PROFILE: OnceLock<Profile> = OnceLock::new();
    PROFILE.get_or_init(|| Profile::compile(include_str!("reactive-forms-reference.json"))
        .expect("valid Reactive Forms profile"))
    }
}
