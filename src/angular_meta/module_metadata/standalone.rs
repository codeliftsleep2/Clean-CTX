//! Angular eligibility from demanded metadata and the defining API package.
use super::canonical::object;
use crate::angular_meta::{class_role_authority as roles, decorators::ClassKind};
use crate::ir::typescript_resolution::declaration_facets::{
    DecoratorFacet, ExpressionFacet, ExpressionValue,
};
use crate::ir::typescript_resolution::{DeclarationId, Resolution, TypeScriptAuthority};
use std::collections::BTreeSet;

#[cfg(feature = "angular")]
pub(super) fn eligible(authority: &TypeScriptAuthority, id: &DeclarationId) -> Option<bool> {
    let facet = authority.declaration_facet(id)?;
    let (decorator, kind) = roles::unique_decorator_role(authority, facet)?;
    eligible_decorator(authority, decorator, kind, |api| {
        package_version(authority, api)
    })
}

#[cfg(feature = "angular")]
pub(in crate::angular_meta) fn eligible_decorator<'a>(
    authority: &TypeScriptAuthority,
    decorator: &DecoratorFacet,
    kind: ClassKind,
    version: impl FnOnce(&DeclarationId) -> Option<&'a str>,
) -> Option<bool> {
    if !matches!(
        kind,
        ClassKind::Component | ClassKind::Directive | ClassKind::Pipe
    ) {
        return None;
    }
    let [argument] = decorator.arguments.as_slice() else {
        return None;
    };
    let fields = object(authority, argument, &mut BTreeSet::new())?;
    eligible_fields_with_version(authority, decorator, fields, version)
}

#[cfg(feature = "angular")]
pub(super) fn eligible_fields(
    authority: &TypeScriptAuthority,
    owner: &DeclarationId,
    decorator: &DecoratorFacet,
    fields: &[(String, ExpressionFacet)],
    embedded: Option<&mut roles::RoleEvidence<'_>>,
) -> Option<bool> {
    match embedded {
        Some(cache) => cache.standalone_from_fields(owner, |cache| {
            eligible_fields_with_version(authority, decorator, fields, |api| {
                cache.package_version(api)
            })
        }),
        None => eligible_fields_with_version(authority, decorator, fields, |api| {
            package_version(authority, api)
        }),
    }
}

fn package_version<'a>(authority: &'a TypeScriptAuthority, api: &DeclarationId) -> Option<&'a str> {
    crate::semantic_intelligence::typescript::package_observation(authority, api, roles::CORE)
        .ok()
        .map(|proof| proof.version())
}

fn eligible_fields_with_version<'a>(
    authority: &TypeScriptAuthority,
    decorator: &DecoratorFacet,
    fields: &[(String, ExpressionFacet)],
    version: impl FnOnce(&DeclarationId) -> Option<&'a str>,
) -> Option<bool> {
    // An unexpanded spread/computed field cannot prove absence or final value.
    if fields.iter().any(|(name, _)| name.is_empty()) {
        return None;
    }
    let recipe = super::metadata_fields();
    match crate::semantic_intelligence::typescript::select_field(fields, recipe.standalone) {
        Ok(value) => boolean(authority, value, &mut BTreeSet::new()),
        Err(crate::semantic_intelligence::Refusal::MissingProof) => {
            let ExpressionValue::Reference(Resolution::Resolved(api)) = &decorator.callee.value
            else {
                return None;
            };
            stable_major(version(api)?).map(|major| major >= recipe.standalone_default_major)
        }
        _ => None,
    }
}

#[cfg(feature = "angular")]
fn boolean(
    authority: &TypeScriptAuthority,
    value: &ExpressionFacet,
    active: &mut BTreeSet<DeclarationId>,
) -> Option<bool> {
    match &value.value {
        ExpressionValue::Boolean(value) => Some(*value),
        ExpressionValue::Reference(Resolution::Resolved(id)) if active.insert(id.clone()) => {
            let initializer = authority.declaration_facet(id)?.initializer.as_ref()?;
            boolean(authority, initializer, active)
        }
        _ => None,
    }
}

#[cfg(feature = "angular")]
fn stable_major(version: &str) -> Option<u32> {
    let mut parts = version.split('.');
    let major = stable_version_part(parts.next()?)?;
    stable_version_part(parts.next()?)?;
    stable_version_part(parts.next()?)?;
    parts.next().is_none().then_some(major)
}

#[cfg(feature = "angular")]
fn stable_version_part(part: &str) -> Option<u32> {
    if (part.len() > 1 && part.starts_with('0')) || !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}
