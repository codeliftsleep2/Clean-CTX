//! Operation-local HTTP shadow join over current hydration artifacts.
use super::{Binding, DeploymentProof, Observer, Shadow};
use crate::{
    layers::meta::http::{Method, Path as HttpPath, RouteShape},
    layers::meta::semantic::SemanticDependency,
    mcp::semantic_compilation::{
        artifact::SemanticCompilationArtifact, executor::CompilationBatchResult,
    },
    semantic_intelligence::{Refusal, candidates::BoundedBuckets},
    workspace::index::ResolvedHttpEndpoints,
};
#[cfg(all(test, feature = "dotnet"))]
use std::num::NonZeroUsize;
use std::{collections::HashMap, path::Path, sync::Arc};

#[cfg(all(test, feature = "dotnet"))]
#[path = "../../tests/semantic_intelligence/http_shadow_batch.rs"]
mod tests;

#[path = "shadow_http_partition.rs"]
mod partitions;
use partitions::{CandidateScope, ConsultedPartition, Key, ProjectPartitionRevision};
type Candidate<'a, Evidence> = (RouteShape<'a>, Evidence);
#[path = "shadow_http_clr_candidates.rs"]
mod clr_candidates;
#[cfg(all(test, feature = "dotnet"))]
use clr_candidates::endpoints;
use clr_candidates::{
    Bucket, ClrCandidate, Endpoints, bucket_revision, embedded_occurrence, index_facts,
};
type PartitionRevisions<'a> = HashMap<(CandidateScope<'a>, u64, Key), String>;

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

#[path = "shadow_http_acquisition.rs"]
mod acquisition;
pub(crate) use acquisition::prepare_restore_artifacts;
pub(crate) use acquisition::{prepare_artifact, prepare_batch, restore_project_sources};

fn compare_batch<'a>(
    compiled: impl Iterator<Item = &'a SemanticCompilationArtifact> + Clone,
    retained: impl IntoIterator<Item = &'a SemanticCompilationArtifact>,
    published: &HashMap<String, ResolvedHttpEndpoints>,
    shadow: Arc<Shadow>,
    source_work_limit: usize,
    mut observed: impl FnMut(Outcome, Option<&RelationshipObservation>),
    mut complete_partition: impl FnMut(
        &str,
        &ProjectPartitionRevision,
        &[SemanticDependency],
        Option<&super::MembershipGuard>,
    ),
) -> (usize, usize, usize, usize) {
    if shadow.http_bindings.0.is_empty() {
        return (0, 0, 0, 0);
    }
    let mut literal_selections = 0;
    let mut literal_decodes = 0;
    let mut invocation_slots = 0;
    let mut comparisons = 0;
    let mut artifacts = HashMap::new();
    for artifact in compiled.clone().chain(retained) {
        artifacts
            .entry(Path::new(artifact.canonical_owner()))
            .and_modify(|value| *value = None)
            .or_insert(Some(artifact));
    }

    let mut indexed = HashMap::new();
    #[cfg(feature = "java")]
    let mut java_indexes = HashMap::new();
    #[cfg(feature = "java")]
    let mut java_capture_current = HashMap::new();
    #[cfg(feature = "java")]
    let mut java_deployment_current = HashMap::<&str, Option<bool>>::new();
    #[cfg(feature = "java")]
    let mut java_target_coverage = HashMap::new();
    #[cfg(feature = "java")]
    let mut java_service_coverage = HashMap::new();
    let mut manifests = HashMap::new();
    let mut verified_references = HashMap::new();
    let mut checked_compilation = None;
    let mut partition_revisions = HashMap::new();
    let mut verified_services = HashMap::<_, Option<Vec<_>>>::new();
    let mut deployment_revisions = HashMap::new();
    for artifact in compiled {
        let bound: Vec<_> = artifact
            .http_requests()
            .iter()
            .filter(|fact| {
                super::consumer::find_bound_dispatch(&shadow, fact, |_| Some(())).is_some()
            })
            .collect();
        if bound.is_empty() {
            continue;
        }
        let source = artifact.source_snapshot();
        let Some(view) = artifact
            .invocation_evidence()
            .and_then(|evidence| evidence.view(artifact.canonical_owner(), source).ok())
        else {
            continue;
        };
        let demanded: std::collections::HashSet<_> = bound
            .iter()
            .map(|fact| (fact.invocation.start, fact.invocation.end))
            .collect();
        let Some(observer) =
            Observer::with_shadow(shadow.clone(), &view, |span| demanded.contains(&span))
        else {
            continue;
        };
        invocation_slots += observer.invocations.len();
        for fact in bound {
            let current = || {
                let hash = manifests
                    .entry(fact.package_manifest.as_path())
                    .or_insert_with(|| {
                        fact.package_manifest
                            .to_str()
                            .and_then(SemanticDependency::read_hash)
                    });
                let current = hash.as_deref() == Some(fact.package_manifest_hash.as_str());
                if !current {
                    tracing::trace!(target: "clean_ctx::semantic_http", invocation_start = fact.invocation.start,
                        "HTTP consumer package witness superseded");
                }
                current
            };
            let mut compared = HashMap::<_, HashMap<String, _>>::new();
            let work = observer.project(fact, source, true, current, |admitted, receipt, request| {
                let binding = &admitted.binding;
                let Some(policy) = shadow.active.plan.http_domain(binding.domain_revision) else {
                    return;
                };
                let destination = artifacts
                    .get(binding.destination.source.as_path())
                    .and_then(|artifact| *artifact)
                    .filter(|artifact| artifact.source_hash() == binding.destination.source_hash);
                #[cfg(feature = "java")]
                if let Some(destination) = destination
                    && crate::mcp::acquisition::SourceKind::from_path(&binding.destination.source)
                        == Some(crate::mcp::acquisition::SourceKind::Java)
                {
                    let (Some(method), Some((path, _))) = (request.method, request.path) else {
                        let outcome = if request.method.is_none() {
                            Outcome::Incomplete
                        } else {
                            Outcome::UnqualifiedPath
                        };
                        observed(outcome, None);
                        return;
                    };
                    let outcomes = compared.entry((binding.domain_revision, method)).or_default();
                    if !outcomes.contains_key(path) {
                        let mut proof = None;
                        let request_path = HttpPath::from_written(path.to_owned());
                        let comparison = if request_path.segments().is_none() {
                            Comparison { outcome: Outcome::UnqualifiedPath, partitions: [None, None] }
                        } else {
                            let capture = shadow.java_captures.get(destination.canonical_owner());
                            let target = if let Some((capture, identity)) = capture.and_then(|capture| super::super::java::target_identity(capture).map(|identity| (capture, identity))) {
                                java_target_coverage.entry(identity).or_insert_with(|| {
                                    let (file, target, membership) = super::super::java::target_capture_coverage(capture, &shadow.java_captures, source_work_limit)?;
                                    let sources = super::super::java::target_sources(capture)
                                        .map(|owner| artifacts.get(Path::new(owner)).copied().flatten())
                                        .collect::<Option<Vec<_>>>()?;
                                    Some((CandidateScope::JvmTarget { workspace: &shadow.workspace, file, target, membership }, sources))
                                }).as_ref()
                            } else { None };
                            let scope = target.map_or(
                                CandidateScope::Artifact(Path::new(destination.canonical_owner())),
                                |(scope, _)| *scope,
                            );
                            let key = (scope, binding.project.clone(), binding.domain_revision);
                            let (index, revisions) = java_indexes.entry(key).or_insert_with(|| {
                                let sources = target.map_or(std::slice::from_ref(&destination), |(_, sources)| sources.as_slice());
                                (java_comparison::index_target(
                                    &shadow, &binding.project, binding.domain_revision,
                                    sources.iter().copied(), &mut java_capture_current,
                                ), HashMap::new())
                            });
                            match index.as_ref() {
                                Ok(index) => {
                                    comparisons += 1;
                                    let membership = match scope { CandidateScope::JvmTarget { membership, .. } => Some(membership), _ => None };
                                    let exact_project = matches!(scope, CandidateScope::JvmTarget { file, .. } if file == binding.project.as_path());
                                    let service = if let Some(capture) = capture.filter(|_| exact_project) {
                                        java_service_coverage.entry((scope, binding.service.clone())).or_insert_with(|| {
                                            super::super::java::verify_service_inventory(capture, &shadow.java_captures, &binding.service, shadow.http_candidates, source_work_limit)
                                        }).as_ref()
                                    } else { None };
                                    let comparison = compare_without_deployment(index, binding, scope, method, &request_path, |endpoint, route, segments| {
                                        if let Some(capture) = capture {
                                            tracing::trace!(target: "clean_ctx::semantic_http", complete = membership.is_some(), "JVM target capture coverage");
                                            if membership.is_some() {
                                                tracing::trace!(target: "clean_ctx::semantic_http", complete = service.is_some(), "JVM service registration coverage");
                                            }
                                            let deployment_current = java_deployment_current.entry(destination.canonical_owner()).or_default();
                                            if service.is_some() { deployment_current.get_or_insert(true); }
                                            if let Some(registration) = super::super::java::corroborate(capture, &endpoint.declaration, &binding.service, method, route, deployment_current)
                                                && let Some(service) = service.filter(|service| service.proves_unique_route(registration, segments))
                                            {
                                                    let endpoint_claims: Vec<_> = endpoint.catalog_claims().cloned().collect();
                                                    if !endpoint_claims.is_empty() {
                                                        proof = Some(DeploymentProof::Jvm(Box::new(super::JvmDeploymentProof {
                                                            jvm_registration: registration.clone(),
                                                            endpoint_claims,
                                                            authority_inputs: service.witnesses().to_vec(),
                                                        })));
                                                    }
                                            }
                                        }
                                    }, |partition, bucket| {
                                        let source_revision = revisions
                                            .entry(partition)
                                            .or_insert_with(|| {
                                                shaped_partition_revision(bucket, |endpoint| endpoint.partition_member())
                                            })
                                            .as_str()
                                            .to_owned();
                                        let runtime_revision = service.and_then(|service| service.partition_revision(partition.0, partition.1)).map(str::to_owned);
                                        (source_revision, runtime_revision)
                                    });
                                    if let Some(service) = service {
                                        for partition in comparison.partitions.iter().flatten() {
                                            complete_partition(&binding.service, partition, service.witnesses(), service.membership_guard());
                                        }
                                    }
                                    comparison
                                }
                                Err(reason) => Comparison {
                                    outcome: match reason {
                                        Refusal::CompetingProof => Outcome::Ambiguous,
                                        Refusal::CandidateLimit => Outcome::CandidateLimit,
                                        _ => Outcome::Incomplete,
                                    },
                                    partitions: [None, None],
                                },
                            }
                        };
                        if comparison.partitions.iter().any(Option::is_none) {
                            proof = None;
                        }
                        outcomes.insert(path.to_owned(), (comparison, proof));
                    }
                    let outcome = if outcomes[path].1.is_some() { Outcome::CapturedDeploymentMatch } else { outcomes[path].0.outcome };
                    tracing::trace!(target: "clean_ctx::semantic_http",
                        catalog_epoch = shadow.active.epoch, domain_revision = binding.domain_revision,
                        profile_origins = ?receipt.origins(),
                        framework_version = fact.framework_version.as_str(),
                        service = binding.service.as_str(), invocation_start = fact.invocation.start,
                        action_start = binding.destination.start, ?outcome,
                        deployment_proof_ready = outcomes[path].1.is_some(),
                        "HTTP artifact candidate comparison");
                    let (comparison, proof) = &outcomes[path];
                    let observation = match (&comparison.partitions, proof) {
                        ([Some(fixed), Some(unqualified)], Some(proof)) => request.path.map(|(_, span)| {
                            RelationshipObservation::capture(admitted, receipt, fact, request.method_span, span, proof, [fixed, unqualified])
                        }),
                        _ => None,
                    };
                    observed(outcome, observation.as_ref());
                    return;
                }
                let mut observation = None;
                let outcome = match (destination, request.method, request.path) {
                    (None, _, _) | (_, None, _) => Outcome::Incomplete,
                    (Some(_), Some(_), None) => Outcome::UnqualifiedPath,
                    (Some(destination), Some(method), Some((path, path_span))) => {
                    let evaluation = shadow.evaluated_references.as_ref().and_then(|evidence| {
                        evidence.evaluated.project_sources(&binding.project, destination.canonical_owner())
                            .filter(|project| project.sources.len() <= source_work_limit)
                    });
                    let key = evaluation.map_or(
                        CandidateScope::Artifact(Path::new(destination.canonical_owner())),
                        |evaluation| CandidateScope::Project { workspace: &shadow.workspace, file: evaluation.project, target: evaluation.target },
                    );
                    let (index, observed_sources, expected_sources) = indexed
                        .entry((key, binding.domain_revision))
                        .or_insert_with(|| {
                            if let Some(evaluation) = evaluation {
                                let sources = evaluation.sources;
                                let peers: Vec<_> = sources.iter()
                                    .filter(|source| shadow.scope.admits(source))
                                    .filter_map(|source| artifacts.get(Path::new(source)).copied().flatten())
                                    .collect();
                                let observed_sources = peers.iter().filter(|peer| published.contains_key(peer.canonical_owner())).count();
                                let facts = peers.into_iter().flat_map(|peer| {
                                    let (record, fallback) = published.get(peer.canonical_owner())
                                        .map_or_else(|| (&[][..], peer.http_endpoints()), |projection| {
                                            (projection.facts.as_ref(), &[][..])
                                        });
                                    record.iter().map(|fact| (fact.occurrence(), fact.embedded()))
                                        .chain(fallback.iter().map(embedded_occurrence))
                                });
                                let index = index_facts(facts, shadow.http_candidates, |(occurrence, embedded)| {
                                    shadow.evaluated_references.as_ref()?.current_action_method(
                                        &shadow.active.plan, binding.domain_revision,
                                        (&occurrence.action, occurrence.attribute,
                                            embedded.map(|fact| fact.attribute_identity.as_str())),
                                        sources,
                                        &mut verified_references, &mut checked_compilation,
                                    )
                                });
                                (index, observed_sources, sources.len())
                            } else {
                                (index_facts(destination.http_endpoints().iter().map(embedded_occurrence), shadow.http_candidates, |_| None), 1, 1)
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
                                                if covers_project && let (Some(evidence), Some(endpoint_proof)) =
                                                    (&shadow.evaluated_references, &endpoint.proof)
                                                {
                                                    proof = evidence.prove_deployment(
                                                        binding, endpoint.occurrence, (method, segments), endpoint_proof,
                                                        &mut verified_references, &mut checked_compilation,
                                                    );
                                                }
                                                proof.is_some()
                                            });
                                            outcomes.insert(path.to_owned(), (comparison, proof));
                                        }
                                        let (comparison, proof) = &outcomes[path];
                                        let mut current_partitions = [None, None];
                                        if covers_project && let Some(project) = evaluation {
                                            // The same service name can appear in different projects.
                                            // Both a witness and its refusal apply only to this target.
                                            let witnesses = verified_services.entry((binding.service.clone(), key)).or_insert_with(|| {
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
                                                        complete_partition(&binding.service, &partition, witnesses, None);
                                                        *stamp = Some(partition);
                                                    }
                                                }
                                            }
                                        }
                                        if let (Some(proof), [Some(fixed), Some(unqualified)]) = (proof.as_ref(), current_partitions) {
                                            observation = Some(RelationshipObservation::capture(admitted, receipt, fact, request.method_span, path_span, proof, [&fixed, &unqualified]));
                                        }
                                        comparison.outcome
                            }
                    }
                    }
                };
                tracing::trace!(
                    target: "clean_ctx::semantic_http",
                    catalog_epoch = shadow.active.epoch,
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
            literal_selections += work.selections;
            literal_decodes += work.decodes;
        }
    }
    tracing::trace!(
        target: "clean_ctx::semantic_http",
        catalog_epoch = shadow.active.epoch,
        literal_selections,
        literal_decodes,
        invocation_slots,
        comparisons,
        manifest_checks = manifests.len(),
        reference_checks = verified_references.len(),
        indexes_built = indexed.len(),
        "HTTP composition work"
    );
    #[cfg(feature = "java")]
    tracing::trace!(
        target: "clean_ctx::semantic_http",
        catalog_epoch = shadow.active.epoch,
        indexes_built = java_indexes.len(),
        target_coverage_checks = java_target_coverage.len(),
        service_inventory_checks = java_service_coverage.len(),
        capture_validations = java_capture_current.values().filter(|result| result.is_some()).count(),
        "Java HTTP candidate work"
    );
    (
        literal_selections,
        comparisons,
        invocation_slots,
        literal_decodes,
    )
}

#[cfg(feature = "java")]
#[path = "shadow_http_java_comparison.rs"]
mod java_comparison;
#[cfg(feature = "java")]
use java_comparison::{compare_without_deployment, shaped_partition_revision};

fn compare<'a, 'endpoint>(
    index: &Endpoints<'endpoint>,
    binding: &Binding,
    scope: CandidateScope<'a>,
    method: Option<Method>,
    path: Option<&str>,
    revisions: &mut PartitionRevisions<'a>,
    deployment_matches: impl FnOnce(&ClrCandidate<'endpoint>, &[&str]) -> bool,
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
                    .entry((scope, partition.domain_revision, partition.key))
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

fn compare_with_partitions<'a, 'endpoint>(
    index: &Endpoints<'endpoint>,
    binding: &'a Binding,
    scope: CandidateScope<'a>,
    method: Option<Method>,
    path: Option<&str>,
    deployment_matches: impl FnOnce(&ClrCandidate<'endpoint>, &[&str]) -> bool,
    consulted: impl FnMut(ConsultedPartition<'a>, Option<&Bucket<'endpoint>>),
) -> Outcome {
    let path = path.map(|path| HttpPath::from_written(path.to_owned()));
    select_with_partitions(
        index,
        binding,
        scope,
        (method, path.as_ref()),
        |_, _| false,
        consulted,
        |(_, endpoint), path| {
            if endpoint.occurrence.action != binding.destination {
                return Outcome::Incomplete;
            }
            if deployment_matches(endpoint, path) {
                return Outcome::CapturedDeploymentMatch;
            }
            Outcome::Potential
        },
    )
}

fn select_with_partitions<'a, 'endpoint, Evidence>(
    index: &BoundedBuckets<Key, Candidate<'endpoint, Evidence>>,
    binding: &'a Binding,
    scope: CandidateScope<'a>,
    request: (Option<Method>, Option<&HttpPath>),
    same_occurrence: impl Fn(&Evidence, &Evidence) -> bool,
    mut consulted: impl FnMut(ConsultedPartition<'a>, Option<&[Candidate<'endpoint, Evidence>]>),
    selected: impl FnOnce(&Candidate<'endpoint, Evidence>, &[&str]) -> Outcome,
) -> Outcome {
    let (method, path) = request;
    let Some(method) = method else {
        return Outcome::Incomplete;
    };
    let Some(path) = path.and_then(HttpPath::segments) else {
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
    match select_candidate(fixed, unqualified, &path, same_occurrence) {
        Ok(endpoint) => selected(endpoint, &path),
        Err(outcome) => outcome,
    }
}

/// Select a unique compatible route from indexed domain facts, independently
/// of the framework witness carried by each endpoint.
fn select_candidate<'a, 'endpoint, Evidence>(
    fixed: Result<Option<&'a [Candidate<'endpoint, Evidence>]>, Refusal>,
    unqualified: Result<Option<&[Candidate<'_, Evidence>]>, Refusal>,
    path: &[&str],
    same_occurrence: impl Fn(&Evidence, &Evidence) -> bool,
) -> Result<&'a Candidate<'endpoint, Evidence>, Outcome> {
    let (Ok(fixed), Ok(unqualified)) = (fixed, unqualified) else {
        return Err(Outcome::CandidateLimit);
    };
    if !unqualified.unwrap_or_default().is_empty() {
        return Err(Outcome::UnqualifiedRoute);
    }
    let compatible = fixed
        .unwrap_or_default()
        .iter()
        .filter(|(shape, _)| shape.matches_fixed_path(path));
    crate::semantic_intelligence::reconcile_equivalent_by(compatible, |left, right| {
        same_occurrence(&left.1, &right.1)
    })
    .map_err(|reason| match reason {
        Refusal::CompetingProof => Outcome::Ambiguous,
        _ => Outcome::Incomplete,
    })
}
