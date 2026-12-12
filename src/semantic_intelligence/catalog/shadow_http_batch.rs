//! Operation-local HTTP shadow join over current hydration artifacts.
use super::{Binding, DeploymentProof, Observer, Shadow};
use crate::{
    dotnet_meta::semantic::aspnet_http::EndpointFact,
    layers::meta::http::{Method, Path as HttpPath, RouteShape},
    layers::meta::semantic::SemanticDependency,
    mcp::semantic_compilation::{
        artifact::SemanticCompilationArtifact, executor::CompilationBatchResult,
    },
    semantic_intelligence::candidates::BoundedBuckets,
    workspace::index::ResolvedHttpEndpoints,
};
use std::{collections::HashMap, num::NonZeroUsize, path::Path, sync::Arc};

#[cfg(all(test, feature = "dotnet"))]
#[path = "../../tests/semantic_intelligence/http_shadow_batch.rs"]
mod tests;

#[path = "shadow_http_partition.rs"]
mod partitions;
use partitions::{CandidateScope, ConsultedPartition, Key, ProjectPartitionRevision};
type Endpoints<'a> = BoundedBuckets<Key, (RouteShape<'a>, &'a EndpointFact<'static>)>;
type Bucket<'a> = [(RouteShape<'a>, &'a EndpointFact<'static>)];
type PartitionRevisions<'a> = HashMap<(CandidateScope<'a>, Key), String>;

fn covers_project(scope: CandidateScope<'_>, observed: usize, expected: usize) -> bool {
    matches!(scope, CandidateScope::Project { .. }) && expected != 0 && observed == expected
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Incomplete,
    UnqualifiedPath,
    UnqualifiedRoute,
    Ambiguous,
    CandidateLimit,
    Potential,
    CapturedDeploymentMatch,
}

struct Comparison {
    outcome: Outcome,
    partitions: [Option<ProjectPartitionRevision>; 2],
}

#[path = "shadow_http_observation.rs"]
mod observation;
use crate::layers::meta::semantic_partition::PartitionRefresh;
pub(crate) use observation::DurableHttpObservation;
use observation::RelationshipObservation;

fn byte_range(span: super::SourceSpan) -> (usize, usize) {
    (span.start_byte(), span.end_byte())
}

fn endpoints(artifact: &SemanticCompilationArtifact, bound: NonZeroUsize) -> Endpoints<'_> {
    index_endpoints([artifact], bound)
}

fn index_endpoints<'a>(
    artifacts: impl IntoIterator<Item = &'a SemanticCompilationArtifact>,
    bound: NonZeroUsize,
) -> Endpoints<'a> {
    index_facts(
        artifacts
            .into_iter()
            .flat_map(SemanticCompilationArtifact::http_endpoints),
        bound,
    )
}

fn index_facts<'a>(
    facts: impl IntoIterator<Item = &'a EndpointFact<'static>>,
    bound: NonZeroUsize,
) -> Endpoints<'a> {
    BoundedBuckets::compile_scoped(
        facts.into_iter().map(|fact| {
            let shape = fact.shape();
            ((fact.method, shape.arity()), (shape, fact))
        }),
        bound,
    )
}

#[path = "shadow_http_acquisition.rs"]
mod acquisition;
pub(crate) use acquisition::{prepare_artifact, prepare_batch, restore_project_sources};

fn compare_batch<'a>(
    compiled: impl Iterator<Item = &'a SemanticCompilationArtifact> + Clone,
    retained: impl IntoIterator<Item = &'a SemanticCompilationArtifact>,
    published: &HashMap<String, ResolvedHttpEndpoints>,
    shadow: Arc<Shadow>,
    mut observed: impl FnMut(Outcome, Option<&RelationshipObservation>),
    mut complete_partition: impl FnMut(&str, &ProjectPartitionRevision, &[SemanticDependency]),
) -> (usize, usize) {
    if shadow.http_bindings.0.is_empty() {
        return (0, 0);
    }
    let mut literal_selections = 0;
    let mut comparisons = 0;
    let mut artifacts = HashMap::new();
    for artifact in compiled.clone().chain(retained) {
        artifacts
            .entry(Path::new(artifact.canonical_owner()))
            .and_modify(|value| *value = None)
            .or_insert(Some(artifact));
    }

    let mut indexed = HashMap::new();
    let mut manifests = HashMap::new();
    let mut verified_references = HashMap::new();
    let mut checked_compilation = None;
    let mut partition_revisions = HashMap::new();
    let mut verified_services = HashMap::<_, Option<Vec<_>>>::new();
    let mut deployment_revisions = HashMap::new();
    for artifact in compiled {
        if !artifact
            .http_requests()
            .iter()
            .any(|fact| shadow.http_bindings.0.contains_key(&fact.invocation))
        {
            continue;
        }
        let source = artifact.source_snapshot();
        let Some(view) = artifact
            .invocation_evidence()
            .and_then(|evidence| evidence.view(artifact.canonical_owner(), source).ok())
        else {
            continue;
        };
        let Some(observer) = Observer::with_shadow(shadow.clone(), &view) else {
            continue;
        };
        for fact in artifact.http_requests() {
            if !shadow.http_bindings.0.contains_key(&fact.invocation) {
                continue;
            }
            let mut compared = HashMap::<_, HashMap<String, _>>::new();
            literal_selections += observer.project(fact, source, |admitted, receipt, request| {
                let binding = &admitted.binding;
                let Some(policy) = shadow.active.plan.http_domain(binding.domain_revision) else {
                    return;
                };
                let current = manifests
                    .entry(fact.package_manifest.as_path())
                    .or_insert_with(|| {
                        fact.package_manifest.to_str().and_then(SemanticDependency::read_hash)
                    });
                if current.as_deref() != Some(fact.package_manifest_hash.as_str()) {
                    tracing::trace!(
                        target: "clean_ctx::semantic_http",
                        invocation_start = fact.invocation.start,
                        "HTTP consumer package witness superseded"
                    );
                    return;
                }
                let destination = artifacts
                    .get(binding.destination.source.as_path())
                    .and_then(|artifact| *artifact)
                    .filter(|artifact| artifact.source_hash() == binding.destination.source_hash);
                let mut observation = None;
                let outcome = match (destination, request.method, request.path) {
                    (None, _, _) | (_, None, _) => Outcome::Incomplete,
                    (Some(_), Some(_), None) => Outcome::UnqualifiedPath,
                    (Some(destination), Some(method), Some((path, path_span))) => {
                    let evaluation = shadow.evaluated_references.as_ref().and_then(|evidence| {
                        evidence.evaluated.project_sources(&binding.project, destination.canonical_owner())
                    });
                    let key = evaluation.map_or(
                        CandidateScope::Artifact(Path::new(destination.canonical_owner())),
                        |evaluation| CandidateScope::Project { workspace: &shadow.workspace, file: evaluation.project, target: evaluation.target },
                    );
                    let (index, observed_sources, expected_sources) = indexed
                        .entry(key)
                        .or_insert_with(|| {
                            if let Some(evaluation) = evaluation {
                                let sources = evaluation.sources;
                                let peers: Vec<_> = sources.iter()
                                    .filter(|source| shadow.scope.admits(source))
                                    .filter_map(|source| artifacts.get(Path::new(source)).copied().flatten())
                                    .collect();
                                let observed_sources = peers.iter().filter(|peer| published.contains_key(peer.canonical_owner())).count();
                                let facts = peers.into_iter().flat_map(|peer| {
                                    published.get(peer.canonical_owner()).map_or_else(|| peer.http_endpoints(), |projection| projection.facts.as_ref())
                                });
                                (index_facts(facts, shadow.http_candidates), observed_sources, sources.len())
                            } else {
                                (endpoints(destination, shadow.http_candidates), 1, 1)
                            }
                        });
                    tracing::trace!(
                        target: "clean_ctx::semantic_http",
                        candidate_scope = ?key,
                        observed_sources = *observed_sources,
                        expected_sources = *expected_sources,
                        "HTTP shadow candidate coverage"
                    );
                    let covers_project = covers_project(key, *observed_sources, *expected_sources);
                    match policy {
                            crate::semantic_intelligence::catalog::model::HttpRoutePolicy::FixedSegments => {
                                        let outcomes = compared
                                            .entry((binding.domain_revision, method))
                                            .or_default();
                                        if !outcomes.contains_key(path) {
                                            comparisons += 1;
                                            let mut proof = None;
                                            let comparison = compare(index, binding, key, Some(method), Some(path), &mut partition_revisions, |endpoint, segments| {
                                                proof = shadow.evaluated_references.as_ref().filter(|_| covers_project).and_then(|evidence| {
                                                    evidence.deployment_matches(
                                                        &shadow.active.plan, binding, endpoint, (method, segments), &mut verified_references, &mut checked_compilation,
                                                    )
                                                });
                                                proof.is_some()
                                            });
                                            outcomes.insert(path.to_owned(), (comparison, proof));
                                        }
                                        let (comparison, proof) = &outcomes[path];
                                        let mut current_partitions = [None, None];
                                        if covers_project && let Some(project) = evaluation {
                                            let witnesses = verified_services.entry(binding.service.clone()).or_insert_with(|| {
                                                shadow.evaluated_references.as_ref()?.complete_partition_witnesses(
                                                    binding, project, &mut verified_references, &mut checked_compilation,
                                                )
                                            });
                                            if let Some(witnesses) = witnesses.as_ref() {
                                                for (stamp, partition) in current_partitions.iter_mut().zip(&comparison.partitions) {
                                                    let Some(partition) = partition else { continue; };
                                                    let revision = deployment_revisions.entry(partition.route_key()).or_insert_with(|| {
                                                        shadow.evaluated_references.as_ref()?.deployment.as_ref()?.partition_revision(partition.route_key())
                                                    });
                                                    if let Some(revision) = revision {
                                                        let mut partition = partition.clone();
                                                        partition.include_registration_revision(revision);
                                                        complete_partition(&binding.service, &partition, witnesses);
                                                        *stamp = Some(partition);
                                                    }
                                                }
                                            }
                                        }
                                        if let (Some(proof), [Some(fixed), Some(unqualified)]) = (proof.as_ref(), current_partitions) {
                                            observation = Some(RelationshipObservation {
                                                binding: binding.clone(),
                                                binding_revision: admitted.revision.clone(),
                                                consumer_claim: receipt.clone(),
                                                consumer_client_type: fact.client_type.clone(),
                                                consumer_framework_version: fact.framework_version.clone(),
                                                consumer_manifest: fact.package_manifest.clone(),
                                                consumer_manifest_hash: fact.package_manifest_hash.clone(),
                                                receiver: byte_range(fact.receiver_span),
                                                method_argument: request.method_span.map(byte_range),
                                                path_argument: byte_range(path_span),
                                                deployment: proof.clone(),
                                                partitions: [fixed, unqualified],
                                            });
                                        }
                                        comparison.outcome
                            }
                    }
                    }
                };
                tracing::trace!(
                    target: "clean_ctx::semantic_http",
                    catalog_epoch = observer.shadow.active.epoch,
                    domain_revision = binding.domain_revision,
                    descriptor = receipt.slot(),
                    profile_origins = ?receipt.origins(),
                    binding_revision = admitted.revision,
                    project = %binding.project.display(),
                    service = %binding.service,
                    source = %fact.invocation.source.display(),
                    source_revision = %fact.invocation.source_hash,
                    invocation_start = fact.invocation.start,
                    conditional = fact.conditional,
                    destination_revision = %binding.destination.source_hash,
                    action_start = binding.destination.start,
                    ?outcome,
                    "HTTP hydration batch shadow comparison"
                );
                observed(outcome, observation.as_ref());
            });
        }
    }
    (literal_selections, comparisons)
}

fn compare<'a>(
    index: &Endpoints<'_>,
    binding: &Binding,
    scope: CandidateScope<'a>,
    method: Option<Method>,
    path: Option<&str>,
    revisions: &mut PartitionRevisions<'a>,
    deployment_matches: impl FnOnce(&EndpointFact<'_>, &[&str]) -> bool,
) -> Comparison {
    let mut partitions = [None, None];
    let outcome = compare_with_partitions(
        index,
        binding,
        scope,
        method,
        path,
        deployment_matches,
        |partition, bucket| {
            let (method, arity) = partition.key;
            let revision = bucket.map(|bucket| {
                revisions
                    .entry((scope, partition.key))
                    .or_insert_with(|| bucket_revision(bucket))
                    .as_str()
            });
            let project_revision = partition.project_revision(revision.unwrap_or("saturated"));
            tracing::trace!(
                target: "clean_ctx::semantic_http",
                domain_revision = partition.domain_revision,
                candidate_scope = ?partition.scope,
                service = partition.service,
                source = %binding.consumer.source.display(),
                source_revision = %binding.consumer.source_hash,
                invocation_start = binding.consumer.start,
                destination_owner = %partition.destination_owner.display(),
                %method,
                ?arity,
                candidates = ?bucket.map(|members| members.len()),
                partition_revision = ?revision,
                project_partition_revision = ?project_revision,
                "HTTP shadow candidate partition"
            );
            partitions[usize::from(arity.is_none())] = project_revision;
        },
    );
    Comparison {
        outcome,
        partitions,
    }
}

fn bucket_revision(bucket: &Bucket<'_>) -> String {
    let mut members: Vec<_> = bucket
        .iter()
        .map(|(_, endpoint)| {
            (
                &endpoint.action.source,
                endpoint.action.source_hash.as_str(),
                endpoint.action.start,
                endpoint.action.end,
                endpoint.action.name.as_str(),
                endpoint.action.kind.as_str(),
                endpoint.attribute_identity,
                endpoint.attribute.start_byte,
                endpoint.attribute.end_byte,
                endpoint.method.as_str(),
                endpoint.template.as_deref(),
            )
        })
        .collect();
    members.sort_unstable();
    crate::cache::content_hash(
        &serde_json::to_vec(&members).expect("native HTTP partition members serialize"),
    )
}

fn compare_with_partitions<'a>(
    index: &Endpoints<'_>,
    binding: &'a Binding,
    scope: CandidateScope<'a>,
    method: Option<Method>,
    path: Option<&str>,
    deployment_matches: impl FnOnce(&EndpointFact<'_>, &[&str]) -> bool,
    mut consulted: impl FnMut(ConsultedPartition<'a>, Option<&Bucket<'_>>),
) -> Outcome {
    let Some(method) = method else {
        return Outcome::Incomplete;
    };
    let path = path.map(|path| HttpPath::from_written(path.to_owned()));
    let Some(path) = path.as_ref().and_then(HttpPath::segments) else {
        return Outcome::UnqualifiedPath;
    };
    let path: Vec<_> = path.collect();
    let fixed = index.get_scoped(&(method, Some(path.len())));
    let unqualified = index.get_scoped(&(method, None));
    let partition = ConsultedPartition {
        scope,
        service: &binding.service,
        destination_owner: &binding.destination.source,
        domain_revision: binding.domain_revision,
        key: (method, Some(path.len())),
    };
    consulted(
        partition,
        fixed.as_ref().ok().map(|bucket| bucket.unwrap_or_default()),
    );
    consulted(
        ConsultedPartition {
            key: (method, None),
            ..partition
        },
        unqualified
            .as_ref()
            .ok()
            .map(|bucket| bucket.unwrap_or_default()),
    );
    let (Ok(fixed), Ok(unqualified)) = (fixed, unqualified) else {
        return Outcome::CandidateLimit;
    };
    let fixed = fixed.unwrap_or_default();
    let unqualified = unqualified.unwrap_or_default();
    if !unqualified.is_empty() {
        return Outcome::UnqualifiedRoute;
    }
    let mut compatible = fixed
        .iter()
        .filter(|(shape, _)| shape.matches_fixed_path(&path));
    let Some((_, endpoint)) = compatible.next() else {
        return Outcome::Incomplete;
    };
    if compatible.next().is_some() {
        return Outcome::Ambiguous;
    }
    if endpoint.action != binding.destination {
        return Outcome::Incomplete;
    }
    if deployment_matches(endpoint, &path) {
        // The captured registration confirms the operation independently.
        // This scoped batch does not establish current deployment coverage.
        return Outcome::CapturedDeploymentMatch;
    }
    Outcome::Potential
}
