//! Pin authorized HTTP inputs and reuse the existing C# artifact and graph owners.
use super::observation::RelationshipObservation;
use super::{
    Arc, CompilationBatchResult, DurableHttpObservation, HashMap, PartitionRefresh,
    ResolvedHttpEndpoints, SemanticCompilationArtifact, SemanticDependency, Shadow, compare_batch,
};
use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
};

type HistoricalSlots<'a> = HashMap<
    (&'a super::super::CanonicalInvocation, &'a str, u64),
    Option<&'a DurableHttpObservation>,
>;

pub(crate) struct PreparedBatch {
    shadow: Arc<Shadow>,
    generation: u64,
    by_owner: BTreeMap<PathBuf, Vec<RelationshipObservation>>,
    refresh: PartitionRefresh,
    project_file: PathBuf,
    project_sources: std::collections::BTreeSet<String>,
}

pub(crate) fn restore_project_sources(
    state: &crate::mcp::McpState,
    owner: &str,
    revision: &str,
    observations: &[DurableHttpObservation],
) -> Option<Vec<String>> {
    if observations.is_empty() || state.pcg.documents.is_none() {
        return None;
    }
    let shadow = super::super::reader()?.pin(owner)?;
    let evaluated = &shadow.evaluated_references.as_ref()?.evaluated;
    let project = observations.iter().find_map(|observation| {
        let occurrence = observation.owner();
        if occurrence.source.to_str() != Some(owner) || occurrence.source_hash != revision {
            return None;
        }
        let old = &observation.observation.binding;
        let current = &shadow
            .http_bindings
            .get(occurrence, old.domain_revision)?
            .binding;
        if old != current {
            return None;
        }
        evaluated.project_sources(&current.project, current.destination.source.to_str()?)
    })?;
    if project.sources.len() > state.config.resource_limits.max_workspace_files
        || !project
            .sources
            .iter()
            .all(|owner| shadow.scope.admits(owner) && !state.config.is_excluded(owner))
    {
        return None;
    }
    Some(project.sources.iter().cloned().collect())
}

pub(crate) fn prepare_batch(
    state: &crate::mcp::McpState,
    compiled: &[CompilationBatchResult],
) -> Option<PreparedBatch> {
    super::super::reader()?;
    let artifacts: Vec<_> = compiled
        .iter()
        .filter_map(|result| result.result.as_ref().ok())
        .collect();
    prepare_artifacts(state, &artifacts, || {
        compiled
            .iter()
            .map(|result| match &result.result {
                Ok(artifact) => artifact.canonical_owner().to_owned(),
                Err(_) => state.semantic_owner_path(&result.file_path),
            })
            .collect()
    })
}

pub(crate) fn prepare_artifact(
    state: &crate::mcp::McpState,
    artifact: &SemanticCompilationArtifact,
) -> Option<PreparedBatch> {
    prepare_artifacts(state, &[artifact], || {
        HashSet::from([artifact.canonical_owner().to_owned()])
    })
}

fn prepare_artifacts(
    state: &crate::mcp::McpState,
    compiled: &[&SemanticCompilationArtifact],
    submitted: impl FnOnce() -> HashSet<String>,
) -> Option<PreparedBatch> {
    let reader = super::super::reader()?;
    let compiled = compiled.iter().copied();
    let shadow = compiled
        .clone()
        .filter(|artifact| !artifact.http_requests().is_empty())
        .find_map(|artifact| reader.pin(artifact.canonical_owner()))?;
    let generation = state.csharp_authority_generation();
    let project = demanded_project(compiled.clone(), &shadow).filter(|project| {
        project.sources.len() <= state.config.resource_limits.max_workspace_files
    });
    let retained = project.map_or_else(Vec::new, |project| {
        retained_project_inputs(state, &submitted(), &shadow, project.sources)
    });
    let published = project.map_or_else(HashMap::new, |project| {
        let eligible = compiled
            .clone()
            .filter(|artifact| {
                let owner = artifact.canonical_owner();
                project.sources.contains(owner) && shadow.scope.admits(owner)
            })
            .chain(retained.iter().map(Arc::as_ref));
        published_project_projections(state, eligible)
    });
    let mut by_owner = BTreeMap::<_, Vec<_>>::new();
    let mut refresh = PartitionRefresh::default();
    let mut witnessed_services = HashSet::new();
    let mut contradictory = false;
    compare_batch(
        compiled,
        retained.iter().map(Arc::as_ref),
        &published,
        Arc::clone(&shadow),
        |_, observation| {
            if let Some(observation) = observation {
                tracing::trace!(
                    target: "clean_ctx::semantic_http",
                    observation = ?serde_json::to_string(observation),
                    "HTTP captured relationship provenance"
                );
                by_owner
                    .entry(observation.binding.consumer.source.clone())
                    .or_default()
                    .push(observation.clone());
            }
        },
        |service, partition, witnesses| {
            let Ok((key, revision)) = partition.subscription() else {
                contradictory = true;
                return;
            };
            contradictory |= refresh
                .revisions
                .get(&key)
                .is_some_and(|prior| prior != revision);
            refresh
                .revisions
                .entry(key)
                .or_insert_with(|| revision.to_owned());
            if witnessed_services.insert(service.to_owned()) {
                refresh.witnesses.extend_from_slice(witnesses);
            }
        },
    );
    let project = project?;
    let project_file = project.project.to_owned();
    let project_sources = project.sources.clone();
    (!contradictory && (!by_owner.is_empty() || !refresh.revisions.is_empty())).then_some(
        PreparedBatch {
            shadow,
            generation,
            by_owner,
            refresh,
            project_file,
            project_sources,
        },
    )
}

impl PreparedBatch {
    pub(crate) fn reprove_and_commit(
        mut self,
        state: &crate::mcp::McpState,
        owner: &str,
        previous: &[DurableHttpObservation],
    ) {
        self.by_owner
            .retain(|source, _| source.to_str() == Some(owner));
        let mut by_slot = HashMap::new();
        for receipt in previous {
            by_slot
                .entry(receipt.slot_key())
                .and_modify(|entry| *entry = None)
                .or_insert(Some(receipt));
        }
        self.commit_checked(state, Some(&by_slot));
    }
    pub(crate) fn commit(self, state: &crate::mcp::McpState) {
        self.commit_checked(state, None);
    }

    fn commit_checked(self, state: &crate::mcp::McpState, previous: Option<&HistoricalSlots<'_>>) {
        let Self {
            shadow,
            generation,
            by_owner,
            mut refresh,
            project_file,
            project_sources,
        } = self;
        let Some(reader) = super::super::reader() else {
            return;
        };
        let Some(documents) = state.pcg.documents.as_ref() else {
            return;
        };
        const CONTRACT: &str = "docs/architecture/contracts/http-durable-relationships.md";
        let authority = documents.protected_authority(
            &shadow.workspace,
            "AUTH.HTTP_DURABLE_RELATIONSHIPS",
            CONTRACT,
        );
        let Ok(Some(authority)) = authority else {
            tracing::trace!(target: "clean_ctx::semantic_http", ?authority, "HTTP publication authority unavailable");
            return;
        };
        let Some(project_root) = project_file.parent() else {
            return;
        };
        if !crate::mcp::tool_handlers::hydration::csharp_project_membership_is_current(
            state,
            project_root,
            &project_sources,
        ) {
            return;
        }
        reader.with_current(&shadow, |ticket_current| {
            let current =
                || ticket_current() && authority.source_is_current(&shadow.workspace, CONTRACT);
            for (owner, observations) in by_owner {
                if let Some(owner) = owner.to_str() {
                    let receipts: Vec<_> = observations
                        .into_iter()
                        .map(|observation| DurableHttpObservation {
                            authority: authority.clone(),
                            observation,
                        })
                        .filter(|receipt| {
                            previous.is_none_or(|previous| {
                                previous
                                    .get(&receipt.slot_key())
                                    .and_then(|prior| *prior)
                                    .is_some_and(|prior| prior.reproved_by(receipt))
                            })
                        })
                        .collect();
                    if receipts.is_empty() {
                        continue;
                    }
                    if state.record_http_observations(
                        owner,
                        &receipts,
                        Some(&refresh),
                        generation,
                        &current,
                    ) {
                        refresh = PartitionRefresh::default();
                    }
                }
            }
            if !refresh.revisions.is_empty() {
                state
                    .csharp_call_authority
                    .with_current_generation(generation, || {
                        state.refresh_http_partitions(&refresh, &current);
                    });
            }
        });
    }
}

fn published_project_projections<'a>(
    state: &crate::mcp::McpState,
    artifacts: impl IntoIterator<Item = &'a SemanticCompilationArtifact>,
) -> HashMap<String, ResolvedHttpEndpoints> {
    let authority = &state.csharp_call_authority;
    let generation = authority.generation();
    if authority
        .with_current_generation(generation, || ())
        .is_none()
    {
        return HashMap::new();
    }
    let index = state.workspace_index_read();
    let available: Vec<_> = artifacts
        .into_iter()
        .filter_map(|artifact| {
            let owner = artifact.canonical_owner();
            Some((
                owner,
                index.resolved_http_endpoints(owner, artifact.source_hash())?,
            ))
        })
        .collect();
    drop(index);
    let mut observed = HashMap::new();
    let current = available
        .into_iter()
        .filter_map(|(owner, projection)| {
            projection
                .dependencies
                .iter()
                .all(|dependency| {
                    observed
                        .entry(dependency.file_path.clone())
                        .or_insert_with(|| SemanticDependency::read_hash(&dependency.file_path))
                        .as_deref()
                        == dependency.source_hash.as_deref()
                })
                .then(|| (owner.to_string(), projection))
        })
        .collect();
    authority
        .with_current_generation(generation, || current)
        .unwrap_or_default()
}

fn demanded_project<'a, 'source>(
    compiled: impl Iterator<Item = &'source SemanticCompilationArtifact>,
    shadow: &'a Shadow,
) -> Option<crate::ir::csharp_resolution::evaluated_references::ProjectSources<'a>> {
    let evidence = shadow.evaluated_references.as_ref()?;
    compiled
        .flat_map(SemanticCompilationArtifact::http_requests)
        .filter_map(|fact| shadow.http_bindings.0.get(&fact.invocation))
        .flat_map(|bindings| bindings.values())
        .find_map(|admitted| {
            let binding = &admitted.binding;
            evidence
                .evaluated
                .project_sources(&binding.project, binding.destination.source.to_str()?)
        })
}

fn retained_project_inputs(
    state: &crate::mcp::McpState,
    submitted: &HashSet<String>,
    shadow: &Shadow,
    sources: &std::collections::BTreeSet<String>,
) -> Vec<Arc<SemanticCompilationArtifact>> {
    sources
        .iter()
        .filter(|owner| !submitted.contains(owner.as_str()) && shadow.scope.admits(owner))
        .filter_map(|owner| state.csharp_call_authority.artifact(owner))
        .filter(|artifact| artifact.current_http_endpoint_input(&state.config))
        .collect()
}
