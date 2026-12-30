//! Pure validation boundary between structurally decoded persistence and live
//! canonical or semantic authority.

use super::derive_identities;
use super::identity::{CompatibilityIdentities, PersistedCompatibilityIdentities};
use crate::compression::Fidelity;
use crate::config::CleanCtxConfig;
use crate::ir::compiler::CompiledIR;
use crate::layers::meta::semantic::SemanticEdge;
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Debug, Clone)]
pub(crate) struct UntrustedDurableContext {
    #[cfg(all(feature = "angular", feature = "csharp"))]
    pub http_observations:
        Vec<crate::semantic_intelligence::catalog::shadow::http::DurableHttpObservation>,
    pub authority: crate::mcp::semantic_compilation::retained::RetainedAuthority,
    pub ir: CompiledIR,
    pub semantic_edges: Vec<SemanticEdge>,
    pub semantic_dependencies: Vec<crate::layers::meta::semantic::SemanticDependency>,
    pub source_hash: String,
    pub fidelity: Fidelity,
    pub compatibility: PersistedCompatibilityIdentities,
}

#[derive(Debug, Clone)]
pub(crate) struct CompatibleCanonicalState {
    pub ir: CompiledIR,
    pub source_hash: String,
    pub fidelity: Fidelity,
}

#[derive(Debug, Clone)]
pub(crate) struct CompatibleSemanticProjection {
    pub authority: crate::mcp::semantic_compilation::retained::RetainedAuthority,
    pub semantic_edges: Vec<SemanticEdge>,
    pub semantic_dependencies: Vec<crate::layers::meta::semantic::SemanticDependency>,
    pub source_hash: String,
    pub fidelity: Fidelity,
}

impl CompatibleSemanticProjection {
    pub(crate) fn dependencies_current(&self) -> bool {
        crate::layers::meta::semantic::SemanticDependency::all_current(&self.semantic_dependencies)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct CompatibleDurableContext {
    pub canonical: CompatibleCanonicalState,
    pub semantic: CompatibleSemanticProjection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CompatibilityComponent {
    CanonicalConfiguration,
    CanonicalProducers,
    SemanticConfiguration,
    SemanticProducers,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum CompatibilityFailure {
    #[error("physical or schema incompatibility: {detail}")]
    PhysicalSchemaIncompatibility { detail: String },
    #[error("structural snapshot incoherence: {detail}")]
    StructuralSnapshotIncoherence { detail: String },
    #[error("durable source mismatch: persisted={persisted}, current={current}")]
    SourceMismatch { persisted: String, current: String },
    #[error("persisted fidelity {persisted:?} is below required {required:?}")]
    InsufficientFidelity {
        persisted: Fidelity,
        required: Fidelity,
    },
    #[error("canonical configuration is incompatible")]
    CanonicalConfigurationIncompatible,
    #[error("semantic configuration is incompatible")]
    SemanticConfigurationIncompatible,
    #[error("canonical producer set or generation is incompatible")]
    CanonicalProducerIncompatible,
    #[error("semantic producer set or generation is incompatible")]
    SemanticProducerIncompatible,
    #[error("semantic dependency source is no longer current")]
    SemanticDependencyStale,
    #[error("legacy persistence is missing {component:?} identity")]
    MissingLegacyIdentity { component: CompatibilityComponent },
    #[error("historical source is not current: historical={historical}, current={current}")]
    // The frozen compatibility taxonomy reserves this for publication paths
    // that distinguish valid historical authority from current-source authority.
    #[allow(dead_code)]
    HistoricalSourceNotCurrent { historical: String, current: String },
}

impl CompatibilityFailure {
    pub(crate) fn reason(&self) -> &'static str {
        match self {
            Self::PhysicalSchemaIncompatibility { .. } => "physical_schema_incompatibility",
            Self::StructuralSnapshotIncoherence { .. } => "structural_snapshot_incoherence",
            Self::SourceMismatch { .. } => "source_mismatch",
            Self::InsufficientFidelity { .. } => "insufficient_fidelity",
            Self::CanonicalConfigurationIncompatible => "canonical_configuration_incompatible",
            Self::SemanticConfigurationIncompatible => "semantic_configuration_incompatible",
            Self::CanonicalProducerIncompatible => "canonical_producer_incompatible",
            Self::SemanticProducerIncompatible => "semantic_producer_incompatible",
            Self::SemanticDependencyStale => "semantic_dependency_stale",
            Self::MissingLegacyIdentity { .. } => "missing_legacy_identity",
            Self::HistoricalSourceNotCurrent { .. } => "historical_source_not_current",
        }
    }

    pub(crate) fn component(&self) -> &'static str {
        match self {
            Self::PhysicalSchemaIncompatibility { .. } => "physical_schema",
            Self::StructuralSnapshotIncoherence { .. } => "structural_snapshot",
            Self::SourceMismatch { .. } | Self::HistoricalSourceNotCurrent { .. } => "source",
            Self::InsufficientFidelity { .. } => "fidelity",
            Self::CanonicalConfigurationIncompatible => "canonical_configuration",
            Self::SemanticConfigurationIncompatible => "semantic_configuration",
            Self::CanonicalProducerIncompatible => "canonical_producers",
            Self::SemanticProducerIncompatible => "semantic_producers",
            Self::SemanticDependencyStale => "semantic_dependencies",
            Self::MissingLegacyIdentity { component } => match component {
                CompatibilityComponent::CanonicalConfiguration => "canonical_configuration",
                CompatibilityComponent::CanonicalProducers => "canonical_producers",
                CompatibilityComponent::SemanticConfiguration => "semantic_configuration",
                CompatibilityComponent::SemanticProducers => "semantic_producers",
            },
        }
    }
}

pub(crate) fn reprove_current_context(
    loaded: UntrustedDurableContext,
    source: &str,
    path: &Path,
    state: &crate::mcp::McpState,
    required_fidelity: Fidelity,
) -> Result<CompatibleDurableContext, CompatibilityFailure> {
    #[cfg(all(feature = "angular", feature = "csharp"))]
    crate::semantic_intelligence::catalog::shadow::reprove_clr_role_snapshot(
        &loaded, path, state.pcg.documents.as_ref(),
    )?;
    #[cfg(all(feature = "angular", feature = "csharp"))]
    let loaded = crate::mcp::semantic_compilation::dependencies::reprove_mvc_snapshot(
        loaded, source, path, state,
    )?;
    #[cfg(feature = "angular")]
    let loaded = {
        let mut loaded = loaded;
        crate::semantic_intelligence::catalog::shadow::reprove_angular_projection_snapshot(
            &mut loaded, path, state.pcg.documents.as_ref(),
        )?;
        loaded
    };
    validate_current_context(loaded, source, path, &state.config, required_fidelity)
}

pub(crate) fn validate_current_context(
    mut loaded: UntrustedDurableContext,
    source: &str,
    path: &Path,
    config: &CleanCtxConfig,
    required_fidelity: Fidelity,
) -> Result<CompatibleDurableContext, CompatibilityFailure> {
    let current_hash = format!("{:x}", Sha256::digest(source.as_bytes()));
    if loaded.source_hash != current_hash {
        return Err(CompatibilityFailure::SourceMismatch {
            persisted: loaded.source_hash,
            current: current_hash,
        });
    }
    let current = derive_identities(source, path, config).map_err(|error| {
        CompatibilityFailure::StructuralSnapshotIncoherence {
            detail: format!("compatibility identity derivation failed: {error}"),
        }
    })?;
    bind_registration_scope(&mut loaded, source, path, config);
    validate_with_identities(
        loaded,
        &current,
        required_fidelity,
        crate::layers::meta::resolver_registrations::enabled(config),
    )
}

pub(crate) fn validate_historical_context(
    mut loaded: UntrustedDurableContext,
    current_source: &str,
    path: &Path,
    config: &CleanCtxConfig,
    required_fidelity: Fidelity,
) -> Result<CompatibleDurableContext, CompatibilityFailure> {
    let current = derive_identities(current_source, path, config).map_err(|error| {
        CompatibilityFailure::StructuralSnapshotIncoherence {
            detail: format!("compatibility identity derivation failed: {error}"),
        }
    })?;
    bind_registration_scope(&mut loaded, current_source, path, config);
    validate_with_identities(
        loaded,
        &current,
        required_fidelity,
        crate::layers::meta::resolver_registrations::enabled(config),
    )
}

fn bind_registration_scope(
    loaded: &mut UntrustedDurableContext,
    source: &str,
    path: &Path,
    config: &CleanCtxConfig,
) {
    let _ = (source, path, config);
    #[cfg(all(feature = "angular", feature = "typescript"))]
    let applies = loaded
        .authority
        .typescript_authority
        .as_ref()
        .is_some_and(|authority| {
            crate::layers::meta::angular_applicability::registrations_apply(
                source,
                path,
                loaded.fidelity,
                config,
                authority,
                loaded.authority.angular_written_projection.as_ref(),
            )
        });
    #[cfg(not(all(feature = "angular", feature = "typescript")))]
    let applies = false;
    // The serde-skipped runtime scope is unknown after decoding; bind it from
    // the real source/config/native context, not a conservative producer hint.
    loaded.authority.resolver_registration_scope = Some(applies);
}

fn validate_with_identities(
    loaded: UntrustedDurableContext,
    current: &CompatibilityIdentities,
    required_fidelity: Fidelity,
    registrations_enabled: bool,
) -> Result<CompatibleDurableContext, CompatibilityFailure> {
    if fidelity_rank(loaded.fidelity) < fidelity_rank(required_fidelity) {
        return Err(CompatibilityFailure::InsufficientFidelity {
            persisted: loaded.fidelity,
            required: required_fidelity,
        });
    }
    let semantic =
        validate_semantic_with_registration_config(&loaded, current, registrations_enabled)?;
    let canonical = validate_canonical(&loaded, current)?;
    Ok(CompatibleDurableContext {
        canonical,
        semantic,
    })
}

pub(crate) fn validate_canonical(
    loaded: &UntrustedDurableContext,
    current: &CompatibilityIdentities,
) -> Result<CompatibleCanonicalState, CompatibilityFailure> {
    let persisted_config = loaded.compatibility.canonical_config.as_ref().ok_or(
        CompatibilityFailure::MissingLegacyIdentity {
            component: CompatibilityComponent::CanonicalConfiguration,
        },
    )?;
    if persisted_config != &current.canonical_config {
        return Err(CompatibilityFailure::CanonicalConfigurationIncompatible);
    }
    let persisted_producers = loaded.compatibility.canonical_producers.as_ref().ok_or(
        CompatibilityFailure::MissingLegacyIdentity {
            component: CompatibilityComponent::CanonicalProducers,
        },
    )?;
    if persisted_producers != &current.canonical_producers {
        return Err(CompatibilityFailure::CanonicalProducerIncompatible);
    }
    // CLR role knowledge also produces realtime execution-context IR facts.
    // A canonical-only replay cannot adopt a different role projection.
    #[cfg(feature = "csharp")]
    {
        let current_role = current.semantic_config.dotnet.as_ref().and_then(|dotnet| dotnet.native_role_digest);
        let persisted_role = loaded.compatibility.semantic_config.as_ref()
            .and_then(|config| config.dotnet.as_ref())
            .and_then(|dotnet| dotnet.native_role_digest);
        let embedded = crate::dotnet_meta::semantic::native_role_digest();
        let enrolled = [current_role, persisted_role].into_iter().flatten().any(|digest| digest != embedded);
        if current_role != persisted_role && (enrolled || current_role.is_some() && persisted_role.is_some()) {
            return Err(CompatibilityFailure::CanonicalConfigurationIncompatible);
        }
        #[cfg(feature = "angular")]
        if enrolled
            && !crate::layers::meta::semantic::SemanticDependency::all_current(&loaded.semantic_dependencies)
        {
            return Err(CompatibilityFailure::SemanticDependencyStale);
        }
    }
    Ok(CompatibleCanonicalState {
        ir: loaded.ir.clone(),
        source_hash: loaded.source_hash.clone(),
        fidelity: loaded.fidelity,
    })
}

// Identity-only validation is retained for pure boundary tests. Production
// current/historical restoration must carry the actual configured predicate.
#[cfg(test)]
pub(crate) fn validate_semantic(
    loaded: &UntrustedDurableContext,
    current: &CompatibilityIdentities,
) -> Result<CompatibleSemanticProjection, CompatibilityFailure> {
    validate_semantic_with_registration_config(
        loaded,
        current,
        current
            .semantic_config
            .angular
            .as_ref()
            .is_some_and(|a| a.enabled && a.routing_enabled),
    )
}

fn validate_semantic_with_registration_config(
    loaded: &UntrustedDurableContext,
    current: &CompatibilityIdentities,
    registrations_enabled: bool,
) -> Result<CompatibleSemanticProjection, CompatibilityFailure> {
    let persisted_config = loaded.compatibility.semantic_config.as_ref().ok_or(
        CompatibilityFailure::MissingLegacyIdentity {
            component: CompatibilityComponent::SemanticConfiguration,
        },
    )?;
    if persisted_config != &current.semantic_config {
        return Err(CompatibilityFailure::SemanticConfigurationIncompatible);
    }
    let persisted_producers = loaded.compatibility.semantic_producers.as_ref().ok_or(
        CompatibilityFailure::MissingLegacyIdentity {
            component: CompatibilityComponent::SemanticProducers,
        },
    )?;
    if persisted_producers != &current.semantic_producers {
        return Err(CompatibilityFailure::SemanticProducerIncompatible);
    }
    let authority = loaded.authority.clone();
    #[cfg(feature = "angular")]
    if persisted_config.angular.is_some() && authority.typescript_authority.as_ref().is_some_and(|native| {
        native.source.to_str().is_some_and(crate::semantic_intelligence::catalog::shadow::is_route_enrolled)
    }) && authority.angular_route_projection.is_none() {
        return Err(CompatibilityFailure::SemanticDependencyStale);
    }
    #[cfg(feature = "angular")]
    if persisted_config.angular.is_some() && authority.typescript_authority.as_ref().is_some_and(|native| {
        native.source.to_str().is_some_and(crate::semantic_intelligence::catalog::shadow::is_written_shape_enrolled)
    }) && authority.angular_written_projection.is_none() {
        return Err(CompatibilityFailure::SemanticDependencyStale);
    }
    #[cfg(all(feature = "angular", feature = "csharp"))]
    {
        use super::identity::MvcActionPlanIdentity;
        use crate::layers::meta::semantic::SemanticRelation;

        let plan = persisted_config
            .dotnet
            .as_ref()
            .and_then(|dotnet| dotnet.mvc_action_plan.as_ref());
        let coherent = match (plan, &authority.mvc_actions) {
            (None, None) => true,
            (Some(MvcActionPlanIdentity::Withheld), None) => !loaded
                .semantic_edges
                .iter()
                .any(|edge| edge.relation == SemanticRelation::ControllerAction),
            (Some(MvcActionPlanIdentity::Admitted(digest)), Some(actions)) => {
                actions.plan_digest() == digest
                    && actions.matches_projection(&loaded.source_hash, &loaded.semantic_edges)
            }
            _ => false,
        };
        if !coherent {
            return Err(CompatibilityFailure::StructuralSnapshotIncoherence {
                detail: "MVC action plan, claims, and stored projection disagree".into(),
            });
        }
    }
    if !authority.is_current(&loaded.source_hash)
        || !authority.admits_semantic_projection(&loaded.semantic_edges, registrations_enabled)
    {
        return Err(CompatibilityFailure::SemanticDependencyStale);
    }
    if !crate::layers::meta::semantic::SemanticDependency::all_current(
        &loaded.semantic_dependencies,
    ) {
        return Err(CompatibilityFailure::SemanticDependencyStale);
    }
    Ok(CompatibleSemanticProjection {
        authority,
        semantic_edges: loaded.semantic_edges.clone(),
        semantic_dependencies: loaded.semantic_dependencies.clone(),
        source_hash: loaded.source_hash.clone(),
        fidelity: loaded.fidelity,
    })
}

fn fidelity_rank(fidelity: Fidelity) -> u8 {
    match fidelity {
        Fidelity::Low => 0,
        Fidelity::Medium => 1,
        Fidelity::High => 2,
        Fidelity::Edit => 3,
        Fidelity::Verbatim => 4,
    }
}

#[cfg(test)]
#[path = "../../tests/mcp/durable_compatibility_validation.rs"]
mod tests;
