//! Embedded Angular class roles used by native recognition and written markers.
use super::decorators::ClassKind;
use std::{collections::BTreeMap, sync::OnceLock};

const SOURCE: &str = include_str!("class-role-reference.json");
pub(crate) const SLOT: &str = "angular:class-role";
pub(crate) const CORE: &str = "@angular/core";

#[cfg(feature = "typescript")]
type Profile = crate::semantic_intelligence::catalog::Package;

#[cfg(not(feature = "typescript"))]
#[derive(serde::Deserialize)]
struct Profile {
    rules: Vec<WrittenRule>,
}

#[cfg(not(feature = "typescript"))]
#[derive(serde::Deserialize)]
struct WrittenRule {
    native_package: String,
    descriptor: String,
    export: String,
    claim: String,
    recognition: Vec<Vec<serde_json::Value>>,
}

fn profile() -> &'static Profile {
    static PROFILE: OnceLock<Profile> = OnceLock::new();
    PROFILE
        .get_or_init(|| serde_json::from_str(SOURCE).expect("valid built-in Angular role package"))
}

pub(super) fn written_role(export: &str) -> Option<ClassKind> {
    static WRITTEN: OnceLock<BTreeMap<&'static str, ClassKind>> = OnceLock::new();
    WRITTEN
        .get_or_init(|| {
            let mut roles = BTreeMap::new();
            for rule in &profile().rules {
                if rule.native_package == CORE
                    && rule.descriptor == SLOT
                    && matches!(rule.recognition.as_slice(), [clause] if clause.is_empty())
                {
                    let role = ClassKind::from_claim(&rule.claim)
                        .expect("valid built-in Angular class role");
                    assert!(
                        roles.insert(rule.export.as_str(), role).is_none(),
                        "unique built-in Angular written export"
                    );
                }
            }
            roles
        })
        .get(export)
        .copied()
}

#[cfg(feature = "typescript")]
pub(super) fn native_plan() -> &'static crate::semantic_intelligence::catalog::Plan<ClassKind> {
    use crate::semantic_intelligence::catalog::Plan;
    use std::num::NonZeroUsize;

    static PLAN: OnceLock<Plan<ClassKind>> = OnceLock::new();
    PLAN.get_or_init(|| {
        Plan::compile(
            [profile().clone()],
            NonZeroUsize::MIN,
            NonZeroUsize::MIN,
            ClassKind::from_claim,
        )
        .expect("valid built-in Angular roles")
    })
}

impl ClassKind {
    pub(crate) fn from_claim(claim: &str) -> Option<Self> {
        Some(match claim {
            "Component" => Self::Component,
            "Service" => Self::Service,
            "Module" => Self::Module,
            "Directive" => Self::Directive,
            "Pipe" => Self::Pipe,
            _ => return None,
        })
    }
}
