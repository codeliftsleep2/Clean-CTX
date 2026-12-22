//! Shared immutable role plan for existing native CLR type evidence.
use crate::ir::csharp_resolution::{CSharpResolution, CSharpResolvedAttribute, CSharpTypeIdentity};
use crate::semantic_intelligence::catalog::{
    Atom, CLR_ATTRIBUTE_SLOT, CLR_BASE_SLOT, CLR_TYPE_AUTHORITY, Package, Plan,
};
use std::{num::NonZeroUsize, sync::OnceLock};

pub(super) use crate::semantic_intelligence::catalog::{AttributeRole, BaseRole};

pub(in crate::dotnet_meta) fn profile() -> &'static Package {
    static PROFILE: OnceLock<Package> = OnceLock::new();
    PROFILE.get_or_init(|| {
        serde_json::from_str(include_str!("native-type-reference.json"))
            .expect("valid embedded CLR type role package")
    })
}

pub(super) fn plan() -> &'static Plan<String> {
    static PLAN: OnceLock<Plan<String>> = OnceLock::new();
    PLAN.get_or_init(|| {
        Plan::compile(
            [profile().clone()],
            NonZeroUsize::MIN,
            NonZeroUsize::new(4).unwrap(),
            |claim| Some(claim.to_owned()),
        )
        .expect("valid embedded CLR type role plan")
    })
}

pub(super) fn attribute_role(plan: &Plan<String>, attribute: &CSharpResolvedAttribute) -> Option<AttributeRole> {
    AttributeRole::from_claim(crate::semantic_intelligence::csharp::native_type_role(
        plan, &attribute.resolution, CLR_ATTRIBUTE_SLOT,
    )?)
}

pub(super) fn base_role(plan: &Plan<String>, ancestry: &CSharpResolution<CSharpTypeIdentity>) -> Option<BaseRole> {
    BaseRole::from_claim(crate::semantic_intelligence::csharp::native_type_role(
        plan, ancestry, CLR_BASE_SLOT,
    )?)
}

/// The existing native bootstrap allowlist remains a separate authority from
/// externally activated semantic rules. Its embedded definitions are validated
/// by the same compiler before becoming available to native resolution.
pub(crate) fn known_csharp_type_identities() -> &'static [CSharpTypeIdentity] {
    static IDENTITIES: OnceLock<Vec<CSharpTypeIdentity>> = OnceLock::new();
    IDENTITIES.get_or_init(|| {
        let _ = plan();
        let mut seen = std::collections::HashSet::new();
        profile()
            .rules
            .iter()
            .filter(|rule| rule.native_package == CLR_TYPE_AUTHORITY)
            .flat_map(|rule| {
                rule.recognition.iter().flatten().filter_map(|term| match &term.atom {
                    Atom::NativeArity(arity) if !term.negated => Some(
                        (rule.export.as_str(), *arity),
                    ),
                    _ => None,
                })
            })
            .chain(super::aspnet_http_profile::identities().map(|name| (name, 0)))
            .filter(|identity| seen.insert(*identity))
            .map(|(name, arity)| CSharpTypeIdentity::known_external_with_arity(name, arity))
            .collect()
    })
}

/// Semantic knowledge identity remains independent of the native compilation.
pub(crate) fn native_role_digest() -> [u8; 32] {
    use sha2::{Digest, Sha256};
    static DIGEST: OnceLock<[u8; 32]> = OnceLock::new();
    *DIGEST.get_or_init(|| {
        let plan = plan();
        let mut digest = Sha256::new();
        digest.update(b"clr-native-type-roles-v1");
        // Only the ordinary role projections participate in this identity.
        for slot in [CLR_BASE_SLOT, CLR_ATTRIBUTE_SLOT] {
            digest.update(plan.clr_recipe_revision(slot).expect("embedded CLR recipe slot").digest);
        }
        digest.finalize().into()
    })
}
