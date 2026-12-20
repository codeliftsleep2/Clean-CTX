//! Embedded route-guard knowledge compiled by the governed catalog compiler.
use crate::semantic_intelligence::catalog::Package;
use std::sync::OnceLock;

fn package() -> &'static Package {
    static PACKAGE: OnceLock<Package> = OnceLock::new();
    PACKAGE.get_or_init(|| {
        serde_json::from_str(include_str!("route-guard-reference.json"))
            .expect("valid embedded route guard definitions")
    })
}

pub(in crate::angular_meta) fn written_field(id: &str) -> &'static str {
    package()
        .rules
        .iter()
        .find(|rule| rule.id == id)
        .expect("required embedded written guard field")
        .claim
        .as_str()
}

#[cfg(feature = "angular")]
pub(in crate::angular_meta) fn plan() -> &'static crate::semantic_intelligence::catalog::Plan<String> {
    use crate::semantic_intelligence::catalog::Plan;
    use std::num::NonZeroUsize;
    static PLAN: OnceLock<Plan<String>> = OnceLock::new();
    PLAN.get_or_init(|| {
        Plan::compile([package().clone()], NonZeroUsize::new(5).unwrap(), NonZeroUsize::MIN, |claim| {
            Some(claim.to_owned())
        })
        .expect("valid embedded route guard plan")
    })
}

pub(in crate::angular_meta) fn fields() -> impl Iterator<Item = &'static str> {
    #[cfg(feature = "angular")]
    let _ = plan();
    package().rules.iter().map(|rule| rule.claim.as_str())
}

#[cfg(feature = "angular")]
pub(in crate::angular_meta) fn embedded_field(role: crate::semantic_intelligence::catalog::RouteGuardRole) -> &'static str {
    let _ = plan();
    package().rules.iter().find(|rule| rule.descriptor == role.slot())
        .expect("complete embedded route guard definitions").claim.as_str()
}

#[cfg(feature = "angular")]
pub(in crate::angular_meta) fn embedded_digest() -> [u8; 32] {
    static DIGEST: OnceLock<[u8; 32]> = OnceLock::new();
    *DIGEST.get_or_init(|| plan().route_guard_digest().expect("embedded guard descriptors"))
}
