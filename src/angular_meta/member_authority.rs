//! Admission for existing signal-member projections using retained authority.
//! The invocation recipe is independently qualified from the member and owner identities.
use super::{class_role_authority as roles, class_role_reference::CORE, decorators::ClassKind};
use crate::ir::invocation_evidence::{InvocationOccurrence, SourceSpan, WrittenCallee};
use crate::ir::typescript_resolution::TypeScriptAuthority;
use crate::semantic_intelligence::{
    catalog::{Atom, MemberRecipe, Output, Package, Plan},
    recognition::Evidence,
};
use std::{collections::BTreeMap, num::NonZeroUsize, sync::OnceLock};

use crate::semantic_intelligence::catalog::MEMBER_RELATIONSHIP_SLOT as SLOT;

pub(super) type MemberRecipes<'a> = BTreeMap<
    &'a crate::ir::typescript_resolution::DeclarationId,
    Option<&'a MemberRecipe>,
>;

pub(crate) fn native_plan() -> &'static Plan<String> {
    static PLAN: OnceLock<Plan<String>> = OnceLock::new();
    PLAN.get_or_init(|| {
        let package: Package =
            serde_json::from_str(include_str!("member-signal-reference.json"))
                .expect("valid embedded member package");
        Plan::compile(
            [package],
            NonZeroUsize::MIN,
            NonZeroUsize::MIN,
            |claim| Some(claim.to_owned()),
        )
        .expect("valid embedded member plan")
    })
}

#[cfg(feature = "angular")]
pub(crate) fn embedded_member_digest() -> [u8; 32] {
    native_plan().member_revision().expect("embedded member descriptor").digest
}

pub(super) fn signal_api(name: &str, written_required: bool) -> Option<&'static MemberRecipe> {
    let api = native_plan().written_member_recipe(CORE, name)?;
    (!written_required || api.written_required).then_some(api)
}

/// Exact written forms shared by native and written member recognition.
/// Native callers can independently qualify other callee forms.
pub(super) fn signal_callee(
    source: &str,
    callee: &WrittenCallee,
    native: bool,
) -> Option<(SourceSpan, bool)> {
    match callee {
        WrittenCallee::Free { terminal } => Some((*terminal, false)),
        WrittenCallee::Member { receiver, terminal }
            if source.get(terminal.start_byte()..terminal.end_byte())? == "required" =>
        {
            Some((*receiver, true))
        }
        other if native => Some((other.reference_span()?, false)),
        _ => None,
    }
}

pub(super) fn api<'a>(
    authority: &'a TypeScriptAuthority,
    source: &str,
    call: &InvocationOccurrence,
    plan: &'a Plan<String>,
    recipes: &mut MemberRecipes<'a>,
) -> Option<&'a MemberRecipe> {
    let (span, required) = signal_callee(source, call.callee(), true)?;
    let id = authority.value_reference_at(span)?;
    let api = (*recipes.entry(id).or_insert_with(|| {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|work| {
            work.angular_member_recipe_evaluations += 1;
        });
        resolve_member_recipe(plan, authority, id)
    }))?;
    (!required || api.required).then_some(api)
}

pub(crate) fn resolve_member_recipe<'a>(
    plan: &'a Plan<String>,
    authority: &TypeScriptAuthority,
    id: &crate::ir::typescript_resolution::DeclarationId,
) -> Option<&'a MemberRecipe> {
    let mut applicability =
        crate::semantic_intelligence::typescript::package_applicability(authority, id, CORE);
    let resolved = plan
        .resolve(CORE, &id.name, SLOT, Output::MemberRelationships, |atom| {
            match atom {
                Atom::PackageExport => applicability(None),
                Atom::ExactVersion(version) => applicability(Some(version)),
                _ => Evidence::Unknown,
            }
        })
        .ok()?;
    plan.member_recipe(&resolved.primary.claim)
}

pub(super) fn owner(
    decisions: &mut roles::RoleDecisions<'_, '_>,
    source: &str,
    class: tree_sitter::Node<'_>,
    expected: &crate::ir::typescript_resolution::DeclarationId,
) -> Option<&'static str> {
    let raw = source.get(class.start_byte()..class.end_byte())?;
    let role = decisions.role(class.start_byte(), raw)?;
    if role.declaration != *expected {
        return None;
    }
    owner_type(role.kind)
}

pub(super) fn owner_type(kind: ClassKind) -> Option<&'static str> {
    match kind {
        ClassKind::Component => Some("Component"),
        ClassKind::Directive => Some("Directive"),
        _ => None,
    }
}
