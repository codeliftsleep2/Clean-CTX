//! Shared retained/rendered/durable C# dependency boundary.
use super::artifact::SemanticCompilationArtifact;
use crate::ir::compiler::CompiledIR;
use crate::ir::csharp_resolution::{
    AncestryObligations, PropertyDemand, resolve_units_and_obligations, resolve_units_and_owner_obligations,
};
use crate::layers::meta::semantic::{SemanticDependency, SemanticEdge};
use crate::mcp::McpState;
use crate::mcp::csharp_calls::{CSharpPartitionLookup, authority::merge_declarations};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Copy)]
pub(crate) struct PublicationStamp(u64);

impl PublicationStamp {
    pub(crate) fn for_generation(generation: u64) -> Self {
        Self(generation)
    }
    pub(crate) fn capture(state: &McpState) -> Self {
        Self(state.csharp_authority_generation())
    }
    pub(crate) fn is_current(self, index: &crate::workspace::index::WorkspaceIndex) -> bool {
        index.has_csharp_publication_generation(self.0)
    }
}

impl McpState {
    pub(crate) fn prepare_csharp_semantic_owner(
        &self,
        owner: &str,
        root: Option<&str>,
    ) -> Result<crate::mcp::tool_handlers::hydration::DependencyEvidence, String> {
        crate::mcp::tool_handlers::hydration::acquire_csharp_dependencies(self, owner, root)
    }
}

fn footprint(
    owner: &str,
    peers: &[&Arc<SemanticCompilationArtifact>],
    obligations: &AncestryObligations,
) -> Vec<SemanticDependency> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|c| c.a4.footprint_calls[0] += 1);
    peers
        .iter()
        .filter(|artifact| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|c| c.a4.peer_visits[0] += 1);
            artifact.canonical_owner() != owner
                && ({
                    #[cfg(test)]
                    crate::work_observations_af_perf_002::update(|c| c.a4.owner_probes[0] += 1);
                    obligations.owners.contains(artifact.canonical_owner())
                } || obligations.discovery_terms.iter().any(|term| {
                    #[cfg(test)]
                    crate::work_observations_af_perf_002::update(|c| {
                        c.a4.term_probes[0] += 1;
                        c.a4.source_bytes_offered[0] += artifact.source_snapshot().len();
                        c.a4.term_bytes_offered[0] += term.len();
                    });
                    artifact.source_snapshot().contains(term)
                }))
        })
        .map(|artifact| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|c| {
                c.a4.emitted_dependencies[0] += 1;
                c.a4.dependency_string_bytes[0] +=
                    artifact.canonical_owner().len() + artifact.source_hash().len();
            });
            SemanticDependency {
                file_path: artifact.canonical_owner().to_string(),
                source_hash: Some(artifact.source_hash().to_string()),
            }
        })
        .collect()
}

fn observe_property_dependencies(
    owner: &str,
    partition: &str,
    peers: &[&Arc<SemanticCompilationArtifact>],
    obligations: &AncestryObligations,
) {
    if obligations.requirements.is_empty()
        || !tracing::enabled!(target: "clean_ctx::semantic_ef", tracing::Level::TRACE)
    {
        return;
    }
    let candidates = footprint(owner, peers, obligations);
    tracing::trace!(target: "clean_ctx::semantic_ef", owner, partition,
        discovery_terms = ?obligations.discovery_terms,
        reasons = ?obligations.reasons,
        required_owners = ?obligations.owners,
        candidates = ?candidates,
        "Native property candidate dependencies");
}

pub(crate) fn resolve_generation<'a>(
    state: &McpState,
    artifacts: &[Arc<SemanticCompilationArtifact>],
    property_demand: impl Fn(&str) -> PropertyDemand<'a>,
) -> (
    Vec<crate::ir::csharp_resolution::CSharpResolvedClass>,
    BTreeMap<String, Vec<SemanticDependency>>,
) {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|c| c.a4.footprint_calls[1] += 1);
    let mut partitions = BTreeMap::<String, Vec<_>>::new();
    let mut lookup = CSharpPartitionLookup::default();
    for artifact in artifacts {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|c| c.a4.partition_tests[1] += 1);
        partitions
            .entry(lookup.partition(state, artifact.canonical_owner()))
            .or_default()
            .push(artifact);
    }
    let mut result = BTreeMap::new();
    let mut classes = Vec::new();
    let external = crate::dotnet_meta::semantic::known_csharp_type_identities();
    for (partition, peers) in partitions {
        let units: Vec<_> = peers
            .iter()
            .filter_map(|peer| peer.csharp_resolution_unit().cloned())
            .collect();
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|c| c.a4.unit_clones[1] += units.len());
        let files: Vec<_> = peers.iter().map(|peer| peer.canonical_owner()).collect();
        let resolved = resolve_units_and_obligations(&units, &files, external, &property_demand);
        classes.extend(resolved.classes);
        for (owner, obligations) in resolved.property_dependencies {
            observe_property_dependencies(&owner, &partition, &peers, &obligations);
        }
        for (owner, obligations) in resolved.dependencies {
            let dependencies = peers
                .iter()
                .filter(|peer| {
                    #[cfg(test)]
                    crate::work_observations_af_perf_002::update(|c| c.a4.peer_visits[1] += 1);
                    peer.canonical_owner() != owner
                        && ({
                            #[cfg(test)]
                            crate::work_observations_af_perf_002::update(|c| {
                                c.a4.owner_probes[1] += 1
                            });
                            obligations.owners.contains(peer.canonical_owner())
                        } || obligations.discovery_terms.iter().any(|term| {
                            #[cfg(test)]
                            crate::work_observations_af_perf_002::update(|c| {
                                c.a4.term_probes[1] += 1;
                                c.a4.source_bytes_offered[1] += peer.source_snapshot().len();
                                c.a4.term_bytes_offered[1] += term.len();
                            });
                            peer.source_snapshot().contains(term)
                        }))
                })
                .map(|peer| {
                    #[cfg(test)]
                    crate::work_observations_af_perf_002::update(|c| {
                        c.a4.emitted_dependencies[1] += 1;
                        c.a4.dependency_string_bytes[1] +=
                            peer.canonical_owner().len() + peer.source_hash().len();
                    });
                    SemanticDependency {
                        file_path: peer.canonical_owner().to_string(),
                        source_hash: Some(peer.source_hash().to_string()),
                    }
                })
                .collect();
            result.insert(owner, dependencies);
        }
    }
    (classes, result)
}

/// An observed C# publication binds candidate ownership and revision to
/// the compilation generation and exact consumed dependency footprint.
struct CurrentPublication<'a> {
    artifact: &'a SemanticCompilationArtifact,
    dependencies: Vec<SemanticDependency>,
}

impl<'a> CurrentPublication<'a> {
    fn admit(
        state: &McpState,
        stamp: PublicationStamp,
        artifact: &'a SemanticCompilationArtifact,
        dependencies: Vec<SemanticDependency>,
    ) -> Result<Self, String> {
        if !dependencies.iter().all(SemanticDependency::is_current)
            || !stamp.is_current(&state.workspace_index_read())
        {
            return Err(
                "C# dependency publication changed during semantic projection; retry".into(),
            );
        }
        Ok(Self {
            artifact,
            dependencies,
        })
    }
}

type CurrentParts = (
    (
        CompiledIR,
        Vec<SemanticEdge>,
        Vec<SemanticDependency>,
        String,
    ),
    super::retained::RetainedAuthority,
);

#[cfg(feature = "angular")]
pub(crate) fn reprove_mvc_snapshot(
    mut loaded: crate::mcp::compatibility::validator::UntrustedDurableContext,
    source: &str,
    path: &std::path::Path,
    state: &McpState,
) -> Result<
    crate::mcp::compatibility::validator::UntrustedDurableContext,
    crate::mcp::compatibility::validator::CompatibilityFailure,
> {
    use crate::mcp::compatibility::validator::CompatibilityFailure;

    let Some(historical) = &loaded.authority.mvc_actions else {
        return Ok(loaded);
    };
    if !historical.matches_projection(&loaded.source_hash, &loaded.semantic_edges) {
        return Err(CompatibilityFailure::StructuralSnapshotIncoherence {
            detail: "MVC action claims disagree with the stored projection".into(),
        });
    }
    let path = path
        .to_str()
        .ok_or(CompatibilityFailure::SemanticDependencyStale)?;
    let artifact = crate::mcp::tool_helpers::compile_source_ir_candidate(
        path,
        source,
        loaded.fidelity,
        state,
        None,
    )
    .map_err(|_| CompatibilityFailure::SemanticDependencyStale)?;
    if artifact.source_hash() != loaded.source_hash {
        return Err(CompatibilityFailure::SemanticDependencyStale);
    }
    // Cold restore has no published exact-call generation. Reprove the MVC
    // owner against the compiler-backed project witnesses without publishing
    // a provisional generation into the workspace index.
    let unit = artifact
        .csharp_resolution_unit()
        .ok_or(CompatibilityFailure::SemanticDependencyStale)?;
    let external = crate::dotnet_meta::semantic::known_csharp_type_identities();
    let classes = resolve_units_and_owner_obligations(
        std::slice::from_ref(unit),
        artifact.canonical_owner(),
        external,
        |_| PropertyDemand::None,
    ).classes;
    let dependencies = crate::semantic_intelligence::catalog::shadow::http::reprove_mvc_actions(
        state, &artifact, &classes, historical,
    )
    .ok_or(CompatibilityFailure::SemanticDependencyStale)?;
    loaded.semantic_dependencies.extend(dependencies);
    loaded
        .semantic_dependencies
        .sort_unstable_by(|left, right| {
            (&left.file_path, &left.source_hash).cmp(&(&right.file_path, &right.source_hash))
        });
    loaded.semantic_dependencies.dedup();
    loaded.authority.mvc_actions_reproved = true;
    Ok(loaded)
}

/// Rendering fidelity remains owned by the supplied candidate. Dependency
/// authority comes from the already acquired canonical retained generation.
pub(crate) fn current_parts(
    mut artifact: SemanticCompilationArtifact,
    state: &McpState,
) -> Result<CurrentParts, String> {
    let retained = artifact.take_retained_authority();
    if artifact.csharp_resolution_unit().is_none() {
        return Ok((artifact.into_parts(), retained));
    }
    let stamp = PublicationStamp::capture(state);
    let owners: Vec<_> = state
        .workspace_index_read()
        .file_map()
        .keys()
        .cloned()
        .collect();
    let artifacts: Vec<_> = owners
        .iter()
        .filter_map(|owner| state.csharp_call_authority.artifact(owner))
        .collect();
    let mut lookup = CSharpPartitionLookup::default();
    let partition = lookup.partition(state, artifact.canonical_owner());
    let peers: Vec<_> = artifacts
        .iter()
        .filter(|peer| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|c| c.a4.partition_tests[0] += 1);
            peer.canonical_owner() != artifact.canonical_owner()
                && lookup.partition(state, peer.canonical_owner()) == partition
        })
        .collect();
    let mut units: Vec<_> = peers
        .iter()
        .filter_map(|peer| peer.csharp_resolution_unit().cloned())
        .collect();
    units.extend(artifact.csharp_resolution_unit().cloned());
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|c| c.a4.unit_clones[0] += units.len());
    let external = crate::dotnet_meta::semantic::known_csharp_type_identities();
    #[cfg(feature = "angular")]
    let installed = crate::semantic_intelligence::catalog::shadow::installed_clr_role_plan(
        artifact.canonical_owner(), state.pcg.documents.as_ref(),
    );
    #[cfg(feature = "angular")]
    let pinned = installed.as_ref().map(|plan| plan.pin());
    let observe_properties = tracing::enabled!(target: "clean_ctx::semantic_ef", tracing::Level::TRACE);
    let owner_property_demand = || {
        #[cfg(feature = "angular")]
        if let Some(plan) = pinned.as_ref() {
            return plan.property_demand();
        }
        crate::dotnet_meta::semantic::embedded_property_demand()
    };
    let owner_property_demand = if observe_properties {
        owner_property_demand()
    } else {
        PropertyDemand::None
    };
    let resolved = resolve_units_and_owner_obligations(
        &units, artifact.canonical_owner(), external, |file| {
            if file == artifact.canonical_owner() { owner_property_demand } else { PropertyDemand::None }
        },
    );
    observe_property_dependencies(artifact.canonical_owner(), &partition, &peers, &resolved.property_dependencies);
    let classes = resolved.classes;
    let obligations = resolved.dependencies;
    let source_revisions = (observe_properties
            || tracing::enabled!(target: "clean_ctx::semantic_mapping", tracing::Level::TRACE)).then(|| {
        peers.iter().map(|peer| (peer.canonical_owner(), peer.source_hash()))
            .chain(std::iter::once((artifact.canonical_owner(), artifact.source_hash())))
            .collect()
    });
    #[cfg(feature = "angular")]
    let (roles, clr_role_digest) = match pinned.as_ref() {
        Some(plan) => {
            let (roles, digest) = plan.decisions(&classes);
            (roles, Some(digest))
        }
        None => (crate::dotnet_meta::semantic::RoleDecisions::new(&classes), None),
    };
    #[cfg(not(feature = "angular"))]
    let roles = crate::dotnet_meta::semantic::RoleDecisions::new(&classes);
    let roles = roles.with_source_revisions(source_revisions.as_ref());
    let roles = &roles;
    let declarations = merge_declarations(&artifacts);
    #[cfg(not(feature = "angular"))]
    let edges = artifact.project_csharp_generation_with_roles(&declarations, roles, artifact.fidelity(), None)?;
    let mut dependencies = artifact.generation_dependencies_owned();
    dependencies.extend(footprint(artifact.canonical_owner(), &peers, &obligations));
    #[cfg(feature = "angular")]
    let (edges, retained) = {
        let mut retained = retained;
        retained.clr_role_digest = clr_role_digest;
        if let Some(installed) = installed.as_ref() {
            dependencies.extend(installed.dependencies.iter().cloned());
        }
        let (edges, mvc_actions) =
            crate::semantic_intelligence::catalog::shadow::http::project_mvc_generation(
                state,
                &artifact,
                &declarations,
                roles,
                &mut dependencies,
                artifact.fidelity(),
            )?;
        retained.mvc_actions_reproved = mvc_actions.is_some();
        retained.mvc_actions = mvc_actions;
        (edges, retained)
    };
    let compiled = artifact.project_csharp_generation_ir_with_roles(roles);
    let publication = CurrentPublication::admit(state, stamp, &artifact, dependencies)?;
    #[cfg(not(feature = "angular"))]
    if tracing::enabled!(target: "clean_ctx::semantic_http", tracing::Level::TRACE) {
        crate::dotnet_meta::semantic::aspnet_http::project(
            roles, publication.artifact.canonical_owner(),
            publication.artifact.source_hash(), publication.artifact.source_snapshot(),
        );
    }
    Ok((
        (
            compiled,
            edges,
            publication.dependencies,
            publication.artifact.source_hash().to_string(),
        ),
        retained,
    ))
}
