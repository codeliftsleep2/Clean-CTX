//! Shared retained/rendered/durable C# dependency boundary.
use super::artifact::SemanticCompilationArtifact;
use crate::ir::compiler::CompiledIR;
use crate::ir::csharp_resolution::{
    AncestryObligations, resolve_units_and_obligations, resolve_units_and_owner_obligations,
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

pub(crate) fn resolve_generation(
    state: &McpState,
    artifacts: &[Arc<SemanticCompilationArtifact>],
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
    for peers in partitions.into_values() {
        let units: Vec<_> = peers
            .iter()
            .filter_map(|peer| peer.csharp_resolution_unit().cloned())
            .collect();
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|c| c.a4.unit_clones[1] += units.len());
        let files: Vec<_> = peers.iter().map(|peer| peer.canonical_owner()).collect();
        let (resolved, footprints) = resolve_units_and_obligations(&units, &files, &external);
        classes.extend(resolved);
        for (owner, obligations) in footprints {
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

/// Rendering fidelity remains owned by the supplied candidate. Dependency
/// authority comes from the already acquired canonical retained generation.
pub(crate) fn current_parts(
    artifact: SemanticCompilationArtifact,
    state: &McpState,
) -> Result<
    (
        CompiledIR,
        Vec<SemanticEdge>,
        Vec<SemanticDependency>,
        String,
    ),
    String,
> {
    if artifact.csharp_resolution_unit().is_none() {
        return Ok(artifact.into_parts());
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
    let (classes, obligations) =
        resolve_units_and_owner_obligations(&units, artifact.canonical_owner(), &external);
    let edges =
        artifact.project_csharp_generation_semantics(&merge_declarations(&artifacts), &classes)?;
    let mut dependencies = artifact.semantic_dependencies_owned();
    dependencies.extend(footprint(artifact.canonical_owner(), &peers, &obligations));
    let compiled = artifact.project_csharp_generation_ir(&classes);
    let publication = CurrentPublication::admit(state, stamp, &artifact, dependencies)?;
    if tracing::enabled!(target: "clean_ctx::semantic_http", tracing::Level::TRACE) {
        let endpoint_facts = publication.artifact.csharp_http_endpoint_facts(&classes);
        #[cfg(feature = "angular")]
        crate::semantic_intelligence::catalog::shadow::http::observe_endpoints(
            publication.artifact.canonical_owner(),
            &endpoint_facts,
        );
        for fact in endpoint_facts {
            tracing::trace!(
                target: "clean_ctx::semantic_http",
                method = %fact.method,
                attribute_identity = fact.attribute_identity,
                action_start = fact.action.start,
                attribute_start = fact.attribute.start_byte,
                literal_start = ?fact.literal.map(|span| span.0),
                prefix_start = ?fact.prefix_literal.map(|span| span.0),
                template_bytes = ?fact.template.as_deref().map(str::len),
                fixed_route_arity = ?fact.shape().arity(),
                "Source-owned ASP.NET HTTP endpoint evidence"
            );
        }
    }
    Ok((
        compiled,
        edges,
        publication.dependencies,
        publication.artifact.source_hash().to_string(),
    ))
}
