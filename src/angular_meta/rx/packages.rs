//! Embedded RxJS package eligibility for detection and exact native imports.
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Role {
    Root,
    Operators,
    Ajax,
    WrittenContext,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition<'a> {
    name: &'a str,
    role: Role,
}

struct Packages {
    root: &'static str,
    operators: &'static str,
    ajax: &'static str,
    detection: Vec<String>,
}

fn packages() -> &'static Packages {
    static PACKAGES: OnceLock<Packages> = OnceLock::new();
    PACKAGES.get_or_init(|| {
        let rows = crate::semantic_intelligence::compile_reference(
            include_str!("package-reference.json"),
            |definition: Definition<'static>| Some((definition.name, definition.role)),
        )
        .expect("valid RxJS packages");
        let identity = |wanted| {
            let mut names = rows
                .iter()
                .filter_map(|(name, role)| (*role == wanted).then_some(*name));
            let name = names.next().expect("required RxJS package identity");
            assert!(names.next().is_none(), "unique RxJS package identity");
            name
        };
        Packages {
            root: identity(Role::Root),
            operators: identity(Role::Operators),
            ajax: identity(Role::Ajax),
            detection: rows
                .into_iter()
                .flat_map(|(name, _)| [format!("from '{name}'"), format!("from \"{name}\"")])
                .collect(),
        }
    })
}

pub(super) fn root(module: &str) -> bool {
    module == packages().root
}

pub(super) fn ajax(module: &str) -> bool {
    module == packages().ajax
}

pub(in crate::angular_meta) fn operator_package(module: &str) -> bool {
    root(module) || module == packages().operators
}

pub(super) fn detects(source: &str) -> bool {
    packages().detection.iter().any(|pattern| source.contains(pattern))
}
