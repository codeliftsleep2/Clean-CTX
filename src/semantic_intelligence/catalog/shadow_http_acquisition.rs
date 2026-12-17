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
const AUTHORITY_ID: &str = "AUTH.HTTP_DURABLE_RELATIONSHIPS";
const CONTRACT: &str = "docs/architecture/contracts/http-durable-relationships.md";

pub(crate) struct PreparedBatch {
    shadow: Arc<Shadow>,
    restore_authority: Option<crate::pcg::documents::knowledge::ProtectedAuthority>,
    generation: u64,
    by_owner: BTreeMap<PathBuf, Vec<RelationshipObservation>>,
    refresh: PartitionRefresh,
    membership_guards: Vec<super::super::MembershipGuard>,
    clr_project: Option<(PathBuf, std::collections::BTreeSet<String>)>,
}

pub(crate) struct RestoreSources {
    pub(crate) clr: Vec<String>,
    pub(crate) jvm: Vec<String>,
    shadow: Arc<Shadow>,
    authority: crate::pcg::documents::knowledge::ProtectedAuthority,
}

pub(crate) fn restore_project_sources(
    state: &crate::mcp::McpState,
    owner: &str,
    revision: &str,
    observations: &[DurableHttpObservation],
) -> Option<RestoreSources> {
    if observations.is_empty() {
        return None;
    }
    let shadow = super::super::reader()?.pin(owner)?;
    let authority = state
        .pcg
        .documents
        .as_ref()?
        .protected_authority(&shadow.workspace, AUTHORITY_ID, CONTRACT)
        .ok()??;
    let source_limit = state.config.resource_limits.max_workspace_files;
    let mut clr_sources = std::collections::BTreeSet::new();
    let mut jvm_sources = std::collections::BTreeSet::new();
    let mut visited_clr_project = false;
    #[cfg(feature = "java")]
    let mut visited_java_targets = HashSet::new();
    for (is_jvm, target) in observations.iter().filter_map(|observation| {
        let occurrence = observation.owner();
        if occurrence.source.to_str() != Some(owner)
            || occurrence.source_hash != revision
            || !observation.authority.same_contract(&authority)
        {
            return None;
        }
        let old = &observation.observation;
        let admitted = shadow
            .http_bindings
            .get(occurrence, old.binding.domain_revision)?;
        let current = &admitted.binding;
        if &old.binding != current || old.binding_revision != admitted.revision {
            return None;
        }
        let claim = &old.consumer_claim;
        if claim.removed_by(&shadow.active) {
            tracing::trace!(target: "clean_ctx::semantic_http",
                catalog_epoch = shadow.active.epoch,
                invocation_start = occurrence.start,
                descriptor = claim.slot(),
                "Admitted successor removed HTTP consumer dispatch");
            return None;
        }
        if old.deployment.claims_removed_by(&shadow.active) {
            tracing::trace!(target: "clean_ctx::semantic_http",
                catalog_epoch = shadow.active.epoch,
                invocation_start = occurrence.start,
                "Admitted successor removed HTTP endpoint dispatch");
            return None;
        }
        shadow.active.plan.http_domain(current.domain_revision)?;
        let destination = current.destination.source.to_str()?;
        match &old.deployment {
            super::super::DeploymentProof::Clr(_) => {
                if visited_clr_project {
                    return None;
                }
                let evaluated = &shadow.evaluated_references.as_ref()?.evaluated;
                let project = evaluated.project_sources(&current.project, destination)?;
                visited_clr_project = true;
                if project.sources.len() > source_limit {
                    return None;
                }
                Some((false, project.sources.iter().cloned().collect::<Vec<_>>()))
            }
            #[cfg(feature = "java")]
            super::super::DeploymentProof::Jvm(_) => {
                use super::super::super::java;
                let capture = shadow.java_captures.get(destination)?;
                let identity = java::target_identity(capture)?;
                if identity.0 != current.project.as_path() || !visited_java_targets.insert(identity)
                {
                    return None;
                }
                java::target_capture_coverage(capture, &shadow.java_captures, source_limit)?;
                Some((
                    true,
                    java::target_sources(capture).map(str::to_owned).collect(),
                ))
            }
        }
    }) {
        if target
            .iter()
            .all(|owner| shadow.scope.admits(owner) && !state.config.is_excluded(owner))
        {
            if is_jvm {
                jvm_sources.extend(target);
            } else {
                clr_sources.extend(target);
            }
        }
        if clr_sources.len() + jvm_sources.len() > source_limit {
            return None;
        }
    }
    (!clr_sources.is_empty() || !jvm_sources.is_empty()).then(|| RestoreSources {
        clr: clr_sources.into_iter().collect(),
        jvm: jvm_sources.into_iter().collect(),
        shadow,
        authority,
    })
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
    prepare_artifacts(state, &artifacts, true, None, || {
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
    prepare_artifacts(state, &[artifact], true, None, || {
        HashSet::from([artifact.canonical_owner().to_owned()])
    })
}

pub(crate) fn prepare_restore_artifacts(
    state: &crate::mcp::McpState,
    consumer: &SemanticCompilationArtifact,
    peers: &[SemanticCompilationArtifact],
    clr_current: bool,
    sources: RestoreSources,
) -> Option<PreparedBatch> {
    super::super::reader()?.with_current(&sources.shadow, |_| ())?;
    let artifacts: Vec<_> = std::iter::once(consumer).chain(peers).collect();
    let mut prepared =
        prepare_artifacts(state, &artifacts, clr_current, Some(sources.shadow), || {
            artifacts
                .iter()
                .map(|artifact| artifact.canonical_owner().to_owned())
                .collect()
        })?;
    prepared.restore_authority = Some(sources.authority);
    Some(prepared)
}

fn prepare_artifacts(
    state: &crate::mcp::McpState,
    compiled: &[&SemanticCompilationArtifact],
    clr_current: bool,
    pinned: Option<Arc<Shadow>>,
    submitted: impl FnOnce() -> HashSet<String>,
) -> Option<PreparedBatch> {
    let reader = super::super::reader()?;
    let compiled = compiled.iter().copied();
    let shadow = pinned.or_else(|| {
        compiled
            .clone()
            .filter(|artifact| !artifact.http_requests().is_empty())
            .find_map(|artifact| reader.pin(artifact.canonical_owner()))
    })?;
    let generation = state.csharp_authority_generation();
    let project = if clr_current {
        demanded_project(compiled.clone(), &shadow).filter(|project| {
            project.sources.len() <= state.config.resource_limits.max_workspace_files
        })
    } else {
        None
    };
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
    let mut retained_witnesses = HashSet::new();
    let mut membership_guards = Vec::new();
    let mut contradictory = false;
    let mut used_clr_project = false;
    compare_batch(
        compiled,
        retained.iter().map(Arc::as_ref),
        &published,
        Arc::clone(&shadow),
        state.config.resource_limits.max_workspace_files,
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
        |_, partition, witnesses, guard| {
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
            if let Some(guard) = guard {
                if membership_guards
                    .iter()
                    .any(|prior| Arc::ptr_eq(prior, guard))
                {
                    return;
                }
                membership_guards.push(Arc::clone(guard));
            } else {
                used_clr_project = true;
            }
            refresh.witnesses.extend(
                witnesses
                    .iter()
                    .filter(|witness| {
                        let revision = (witness.file_path.clone(), witness.source_hash.clone());
                        retained_witnesses.insert(revision)
                    })
                    .cloned(),
            );
        },
    );
    let clr_project = project
        .filter(|_| used_clr_project)
        .map(|project| (project.project.to_owned(), project.sources.clone()));
    (!contradictory && (!by_owner.is_empty() || !refresh.revisions.is_empty())).then_some(
        PreparedBatch {
            shadow,
            restore_authority: None,
            generation,
            by_owner,
            refresh,
            membership_guards,
            clr_project,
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
            let eligible = !receipt
                .observation
                .consumer_claim
                .removed_by(&self.shadow.active)
                && !receipt
                    .observation
                    .deployment
                    .claims_removed_by(&self.shadow.active);
            by_slot
                .entry(receipt.slot_key())
                .and_modify(|entry| *entry = None)
                .or_insert(eligible.then_some(receipt));
        }
        self.commit_checked(state, Some(&by_slot));
    }
    pub(crate) fn commit(self, state: &crate::mcp::McpState) {
        self.commit_checked(state, None);
    }

    fn commit_checked(self, state: &crate::mcp::McpState, previous: Option<&HistoricalSlots<'_>>) {
        let Self {
            shadow,
            restore_authority,
            generation,
            by_owner,
            mut refresh,
            membership_guards,
            clr_project,
        } = self;
        let Some(reader) = super::super::reader() else {
            return;
        };
        let Some(documents) = state.pcg.documents.as_ref() else {
            return;
        };
        let authority = documents.protected_authority(&shadow.workspace, AUTHORITY_ID, CONTRACT);
        let Ok(Some(authority)) = authority else {
            tracing::trace!(target: "clean_ctx::semantic_http", ?authority, "HTTP publication authority unavailable");
            return;
        };
        if restore_authority
            .as_ref()
            .is_some_and(|prior| !prior.same_contract(&authority))
        {
            return;
        }
        let clr_membership_current = || {
            clr_project.as_ref().is_none_or(|(project, sources)| {
                project.parent().is_some_and(|root| {
                    crate::mcp::tool_handlers::hydration::csharp_project_membership_is_current(
                        state, root, sources,
                    )
                })
            })
        };
        reader.with_current(&shadow, |ticket_current| {
            let clr_generation = clr_project.as_ref().map(|_| generation);
            let current = || {
                clr_membership_current()
                    && membership_guards.iter().all(|guard| guard())
                    && authority.source_is_current(&shadow.workspace, CONTRACT)
                    && ticket_current()
            };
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
                        clr_generation,
                        &current,
                    ) {
                        refresh = PartitionRefresh::default();
                    }
                }
            }
            if !refresh.revisions.is_empty() {
                let refresh = || state.refresh_http_partitions(&refresh, &current);
                if let Some(generation) = clr_generation {
                    state
                        .csharp_call_authority
                        .with_current_generation(generation, refresh);
                } else {
                    refresh();
                }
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
        .find_map(|fact| {
            super::super::consumer::find_bound_dispatch(shadow, fact, |admitted| {
                let binding = &admitted.binding;
                evidence
                    .evaluated
                    .project_sources(&binding.project, binding.destination.source.to_str()?)
            })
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
