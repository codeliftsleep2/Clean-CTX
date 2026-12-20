//! Shared RxJS API definitions for native import consumers.
use super::{RxJsKind, SubjectKind};
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Definition<'a> {
    name: &'a str,
    pub(super) kind: Option<RxJsKind>,
    #[serde(default)]
    pub(super) combinator: bool,
    #[serde(default)]
    pub(super) initializer: bool,
    pub(super) subject: Option<SubjectKind>,
    #[serde(default)]
    pub(super) ajax_package: bool,
    surface: Option<Surface>,
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Surface {
    ObservableType,
    PipeMember,
}

struct Reference {
    definitions: BTreeMap<&'static str, Definition<'static>>,
    observable: &'static str,
    pipe: &'static str,
}

fn reference() -> &'static Reference {
    static REFERENCE: OnceLock<Reference> = OnceLock::new();
    REFERENCE
        .get_or_init(|| {
            let rows = crate::semantic_intelligence::compile_reference(
                include_str!("operator-reference.json"),
                |definition: Definition<'static>| {
                    ((definition.initializer
                        || definition.kind.is_some()
                        || definition.surface.is_some())
                        && (!definition.combinator
                            || matches!(definition.kind, Some(RxJsKind::Combine)))
                        && (definition.initializer
                            || (definition.subject.is_none() && !definition.ajax_package)))
                        .then_some((definition.name, definition))
                },
            )
            .expect("valid embedded RxJS API definitions");
            let identity = |surface| {
                let mut names = rows.iter().filter_map(|(name, row)| {
                    (row.surface == Some(surface)).then_some(*name)
                });
                let name = names.next().expect("required RxJS surface identity");
                assert!(names.next().is_none(), "unique RxJS surface identity");
                name
            };
            Reference {
                observable: identity(Surface::ObservableType),
                pipe: identity(Surface::PipeMember),
                definitions: rows.into_iter().collect(),
            }
        })
}

pub(super) fn get(name: &str) -> Option<&'static Definition<'static>> {
    reference().definitions.get(name)
}

pub(super) fn observable() -> &'static str {
    reference().observable
}

pub(in crate::angular_meta) fn pipe() -> &'static str {
    reference().pipe
}
