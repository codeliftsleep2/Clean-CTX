//! Protected owner-scoped CLR role plan admission through the existing reader.
use crate::dotnet_meta::semantic::{InstalledClrRolePlan, installed_clr_digest};
use std::sync::Arc;

const AUTHORITY: &str = "AUTH.DECLARATIVE_FRAMEWORK_PROJECTION";
const CONTRACT: &str = "docs/architecture/contracts/declarative-framework-projection.md";

pub(crate) fn is_clr_role_enrolled(owner: &str) -> bool {
    super::http::reader()
        .and_then(|reader| reader.clr_role_scope(owner))
        .is_some()
}

pub(crate) fn installed_clr_role_plan(
    owner: &str,
    documents: Option<&crate::pcg::documents::Session>,
) -> Option<InstalledClrRolePlan> {
    let reader = super::http::reader()?;
    let (scope, (base_enrolled, attribute_enrolled, entity_property_enrolled, written_invocation_enrolled)) = reader.clr_role_scope(owner)?;
    let admitted = (|| {
        let shadow = reader.pin_qualified(owner).ok()?;
        let proof = documents?.protected_authority(&shadow.workspace, AUTHORITY, CONTRACT).ok()??;
        let mut dependencies = reader.activation_dependencies(&shadow)?;
        dependencies.extend(proof.source_dependencies(&shadow.workspace, CONTRACT)?);
        Some((Arc::clone(&shadow.active.plan), dependencies))
    })();
    let (plan, dependencies) = admitted.map_or_else(
        || (None, Vec::new()),
        |(plan, dependencies)| (Some(plan), dependencies),
    );
    Some(InstalledClrRolePlan {
        scope: scope.clone(),
        base_enrolled,
        attribute_enrolled,
        entity_property_enrolled,
        written_invocation_enrolled,
        plan,
        dependencies,
    })
}

/// The current expected compatibility identity is derived from the selected
/// catalog revision. A withheld operation records its actual refused digest.
pub(crate) fn clr_role_compatibility_digest(owner: &str) -> Option<[u8; 32]> {
    let reader = super::http::reader()?;
    let (_, (base, attribute, property, invocation)) = reader.clr_role_scope(owner)?;
    let shadow = reader.pin_qualified(owner).ok();
    Some(installed_clr_digest(base, attribute, property, invocation, shadow.as_ref().map(|shadow| shadow.active.plan.as_ref())))
}

/// A restored enrolled projection needs the same currently admitted role
/// plan and the exact protected/activation witnesses recorded at publication.
pub(crate) fn reprove_clr_role_snapshot(
    loaded: &crate::mcp::compatibility::validator::UntrustedDurableContext,
    path: &std::path::Path,
    documents: Option<&crate::pcg::documents::Session>,
) -> Result<(), crate::mcp::compatibility::validator::CompatibilityFailure> {
    use crate::mcp::compatibility::validator::CompatibilityFailure;
    use crate::layers::meta::semantic::SemanticDependency;
    if path.extension().and_then(|ext| ext.to_str()) != Some("cs") {
        return Ok(());
    }
    let Some(installed) = path.to_str().and_then(|owner| installed_clr_role_plan(owner, documents)) else {
        return Ok(());
    };
    let plan = installed.plan.as_deref().ok_or(CompatibilityFailure::SemanticDependencyStale)?;
    let digest = installed_clr_digest(installed.base_enrolled, installed.attribute_enrolled, installed.entity_property_enrolled, installed.written_invocation_enrolled, Some(plan));
    let persisted = loaded.compatibility.semantic_config.as_ref()
        .and_then(|identity| identity.dotnet.as_ref())
        .and_then(|identity| identity.native_role_digest);
    if persisted != Some(digest) {
        return Err(CompatibilityFailure::SemanticConfigurationIncompatible);
    }
    if !SemanticDependency::recorded_current(
        &loaded.semantic_dependencies,
        &installed.dependencies,
    ) {
        return Err(CompatibilityFailure::SemanticDependencyStale);
    }
    Ok(())
}
