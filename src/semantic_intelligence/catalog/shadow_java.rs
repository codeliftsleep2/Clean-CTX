//! Read explicitly enrolled javac evidence at the artifact boundary.
use super::http;
#[path = "shadow_java_receipt.rs"]
mod receipt;
use receipt::Pin;
#[cfg(feature = "csharp")]
pub(super) use receipt::deployment::{
    corroborate, target_capture_coverage, target_identity, target_sources, verify_service_inventory,
};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

pub(super) fn target_memberships_agree(captures: &HashMap<String, Capture>) -> bool {
    let mut memberships = HashMap::new();
    captures.values().all(|capture| {
        let (Some(project), Some(target)) = (&capture.project_file, &capture.evaluated_target)
        else {
            return true;
        };
        *memberships
            .entry((project, &target.identity))
            .or_insert(&target.membership_revision)
            == &target.membership_revision
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Enrollment {
    path: PathBuf,
    sha256: [u8; 32],
    resolved_dependencies: Option<Pin>,
    #[cfg(feature = "csharp")]
    deployment: Option<Pin>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DependencyReceipt {
    schema: u32,
    compiler_capture_sha256: String,
    project_file: String,
    dependencies: Vec<ResolvedDependency>,
    inputs: Vec<crate::layers::meta::semantic::SemanticDependency>,
    evaluated_target: Option<receipt::EvaluatedTarget>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResolvedDependency {
    archive: String,
    sha256: String,
    artifact: String,
    version: String,
}

#[derive(Debug, PartialEq, Eq)]
struct Occurrence {
    span: (usize, usize),
    name: String,
    archive: String,
    class_digest: String,
    owner: Option<AnnotationOwner>,
    members: HashMap<String, Member>,
}

#[derive(Debug, PartialEq, Eq)]
enum AnnotationOwner {
    Type(TypeOwner),
    Method(MethodOwner),
    Field(FieldOwner),
}

#[derive(Debug, PartialEq, Eq)]
struct FieldOwner {
    start: usize,
    end: usize,
    binary_type: String,
    name: String,
}

impl Occurrence {
    fn method_owner(&self) -> Option<&MethodOwner> {
        match self.owner.as_ref()? {
            AnnotationOwner::Method(owner) => Some(owner),
            _ => None,
        }
    }

    fn type_owner(&self) -> Option<&TypeOwner> {
        match self.owner.as_ref()? {
            AnnotationOwner::Type(owner) => Some(owner),
            _ => None,
        }
    }

    fn field_owner(&self) -> Option<&FieldOwner> {
        match self.owner.as_ref()? {
            AnnotationOwner::Field(owner) => Some(owner),
            _ => None,
        }
    }
}

/// Pair one retained annotation with the resolved dependency from the same
/// compiler capture. This observation conveys no deployment authority or
/// assertion that the enclosing capture is current.
#[derive(Clone, Copy)]
struct AnnotationObservation<'a> {
    occurrence: &'a Occurrence,
    dependency: &'a ResolvedDependency,
}

#[derive(Debug, PartialEq, Eq)]
struct TypeOwner {
    start: usize,
    end: usize,
    binary_type: String,
}

impl TypeOwner {
    #[cfg(feature = "csharp")]
    fn owns(&self, method: &MethodOwner) -> bool {
        self.binary_type == method.binary_type
            && self.start <= method.start
            && method.end <= self.end
    }
}

#[derive(Debug, PartialEq, Eq)]
struct MethodOwner {
    start: usize,
    end: usize,
    binary_type: String,
    name: String,
    direct_type: bool,
    parameters: Vec<String>,
    descriptor: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
struct Member {
    explicit: bool,
    value: MemberValue,
}

#[cfg(feature = "csharp")]
impl Member {
    fn eligible_value(&self, allow_default: bool) -> Option<&MemberValue> {
        (self.explicit || allow_default).then_some(&self.value)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum MemberValue {
    String(String),
    Strings(Vec<String>),
    Boolean(bool),
    Unprojected,
}

pub(super) struct Capture {
    #[cfg(feature = "csharp")]
    release: u16,
    source: crate::layers::meta::semantic::SemanticDependency,
    demand_hash: String,
    inputs: Vec<crate::layers::meta::semantic::SemanticDependency>,
    occurrences: Vec<Occurrence>,
    demands: HashSet<String>,
    archives: HashMap<String, String>,
    artifacts: HashMap<String, ResolvedDependency>,
    dependency_witnesses: Vec<crate::layers::meta::semantic::SemanticDependency>,
    evaluated_target: Option<receipt::EvaluatedTarget>,
    #[cfg(feature = "csharp")]
    deployment: Option<receipt::Deployment>,
    project_file: Option<PathBuf>,
}

impl Capture {
    fn annotation_observation(&self, index: usize) -> Option<AnnotationObservation<'_>> {
        let occurrence = self.occurrences.get(index)?;
        let dependency = self.artifacts.get(&occurrence.archive)?;
        Some(AnnotationObservation {
            occurrence,
            dependency,
        })
    }

    #[cfg(feature = "csharp")]
    fn candidate_inputs_current(&self) -> bool {
        use crate::layers::meta::semantic::SemanticDependency;
        !self.dependency_witnesses.is_empty()
            && SemanticDependency::revisions_current(
                std::iter::once(&self.source)
                    .chain(&self.inputs)
                    .chain(&self.dependency_witnesses)
                    .map(|input| (input.file_path.as_str(), input.source_hash.as_deref())),
            )
    }

    fn matches_source(&self, owner: &str, revision: &str) -> bool {
        self.source.file_path == owner && self.source.source_hash.as_deref() == Some(revision)
    }

    fn covers_source_spans(&self, source: &str) -> bool {
        self.occurrences.iter().all(|occurrence| {
            let (start, end) = occurrence.span;
            source.get(start..end).is_some()
                && occurrence.owner.as_ref().is_none_or(|owner| {
                    let (start, end) = match owner {
                        AnnotationOwner::Type(owner) => (owner.start, owner.end),
                        AnnotationOwner::Method(owner) => (owner.start, owner.end),
                        AnnotationOwner::Field(owner) => (owner.start, owner.end),
                    };
                    source.get(start..end).is_some()
                })
        })
    }
}

pub(crate) fn observe(owner: &str, revision: &str, source: &str) {
    // This entry point only reports standalone compilation diagnostics.
    // Batch composition independently opens its pinned evidence snapshot.
    if !tracing::enabled!(target: "clean_ctx::semantic_java", tracing::Level::TRACE) {
        return;
    }
    let Some(shadow) = http::reader().and_then(|reader| reader.pin(owner)) else {
        return;
    };
    let Some(capture) = shadow.java_captures.get(owner) else {
        return;
    };
    if !capture.matches_source(owner, revision)
        || !capture.covers_source_spans(source)
        || !crate::layers::meta::semantic::SemanticDependency::all_current(&capture.inputs)
    {
        return;
    }
    let version_current = !capture.dependency_witnesses.is_empty()
        && crate::layers::meta::semantic::SemanticDependency::all_current(
            &capture.dependency_witnesses,
        );
    for (index, occurrence) in capture.occurrences.iter().enumerate() {
        let (start, end) = occurrence.span;
        let annotation = occurrence.name.as_str();
        let method = occurrence.method_owner();
        let method_owned = method.is_some();
        tracing::trace!(target: "clean_ctx::semantic_java", owner, revision, start, end, annotation,
            method_owned,
            evaluated_target = capture.evaluated_target.as_ref().filter(|_| version_current).map(|target| target.identity.as_str()),
            method_identity = ?method.map(|method| (&method.binary_type, &method.name, &method.parameters, method.start, method.end, method.direct_type)),
            type_owner = ?occurrence.type_owner().map(|owner| (&owner.binary_type, owner.start, owner.end)),
            field_owner = ?occurrence.field_owner().map(|owner| (&owner.binary_type, &owner.name, owner.start, owner.end)),
            annotation_class_hash = occurrence.class_digest.as_str(),
            "Admitted javac annotation occurrence");
        if version_current && let Some(observation) = capture.annotation_observation(index) {
            tracing::trace!(target: "clean_ctx::semantic_java", owner, revision, start, end, annotation = observation.occurrence.name.as_str(),
                artifact = observation.dependency.artifact.as_str(), version = observation.dependency.version.as_str(),
                "Javac annotation joined to enrolled resolved dependency");
            #[cfg(feature = "csharp")]
            if method_owned {
                project_endpoint(
                    &shadow.active.plan,
                    observation,
                    None,
                    false,
                    |_, _, _| {},
                );
            }
        }
    }
}

#[cfg(feature = "csharp")]
#[path = "shadow_java_projection.rs"]
mod projection;
#[cfg(feature = "csharp")]
use projection::project_endpoint;

#[cfg(feature = "csharp")]
pub(super) type EndpointCandidate<'a> = (
    crate::layers::meta::http::Method,
    crate::layers::meta::http::RouteShape<'a>,
    EndpointOccurrence<'a>,
);

#[cfg(feature = "csharp")]
pub(super) struct EndpointOccurrence<'a> {
    pub(super) declaration: crate::layers::meta::canonical_endpoint::CanonicalDeclaration,
    operation: &'a MethodOwner,
    method: AnnotationProof<'a>,
    prefix: Option<AnnotationProof<'a>>,
}

#[cfg(feature = "csharp")]
#[derive(Clone)]
struct AnnotationProof<'a> {
    observation: AnnotationObservation<'a>,
    origins: std::collections::BTreeSet<&'a super::super::Origin>,
    claims: Vec<super::super::receipt::CatalogClaimReceipt>,
}

#[cfg(feature = "csharp")]
impl EndpointOccurrence<'_> {
    pub(super) fn catalog_claims(
        &self,
    ) -> impl Iterator<Item = &super::super::receipt::CatalogClaimReceipt> {
        std::iter::once(&self.method)
            .chain(self.prefix.iter())
            .flat_map(|proof| &proof.claims)
    }

    pub(super) fn partition_member(&self) -> impl Ord + serde::Serialize + '_ {
        let declaration = &self.declaration;
        (
            declaration.source.as_path(),
            declaration.source_hash.as_str(),
            declaration.start,
            declaration.end,
            declaration.name.as_str(),
            self.operation.binary_type.as_str(),
            self.operation.parameters.as_slice(),
            self.operation.descriptor.as_deref(),
            self.method.observation.occurrence.span,
            self.method.observation.dependency.sha256.as_str(),
            self.method.observation.dependency.version.as_str(),
            self.prefix.as_ref().map(|proof| {
                (
                    proof.observation.occurrence.span,
                    proof.observation.dependency.sha256.as_str(),
                    proof.observation.dependency.version.as_str(),
                )
            }),
        )
    }

    pub(super) fn same_occurrence(&self, other: &Self) -> bool {
        self.method.observation.occurrence.span == other.method.observation.occurrence.span
            && self.declaration == other.declaration
            && self.operation.binary_type == other.operation.binary_type
            && self.operation.parameters == other.operation.parameters
            && self.operation.descriptor == other.operation.descriptor
    }

    pub(super) fn trace_provenance(&self, service: &str) {
        for (target, proof) in std::iter::once(("method", &self.method))
            .chain(self.prefix.as_ref().map(|proof| ("type_prefix", proof)))
        {
            tracing::trace!(target: "clean_ctx::semantic_http", service,
                action_start = self.declaration.start,
                binary_type = self.operation.binary_type.as_str(),
                erased_parameters = ?self.operation.parameters,
                jvm_descriptor = self.operation.descriptor.as_deref(),
                source = %self.declaration.source.display(),
                source_revision = self.declaration.source_hash.as_str(),
                recipe_target = target,
                annotation_start = proof.observation.occurrence.span.0,
                annotation_end = proof.observation.occurrence.span.1,
                annotation = proof.observation.occurrence.name.as_str(),
                annotation_class_hash = proof.observation.occurrence.class_digest.as_str(),
                reference_sha256 = proof.observation.dependency.sha256.as_str(),
                artifact = proof.observation.dependency.artifact.as_str(),
                version = proof.observation.dependency.version.as_str(),
                profile_origins = ?proof.origins,
                retained_catalog_claims = proof.claims.len(),
                "HTTP artifact destination catalog provenance");
        }
    }
}

#[cfg(feature = "csharp")]
fn endpoint_demand_coverage(
    plan: &super::super::Plan<String>,
    domain: u64,
    packages: HashSet<(&str, &str)>,
    demands: &HashSet<String>,
    allow_empty: bool,
) -> bool {
    use crate::semantic_intelligence::Refusal;
    let output = super::super::Output::HttpEndpoint {
        domain_revision: domain,
    };
    let mut has_covered_dispatch = false;
    let uncovered = packages.into_iter().any(|(package, version)| {
        plan.http_endpoint_demands(domain, package)
            .any(|(export, mut slots)| {
                // Assume a matching occurrence only to decide whether proof is needed.
                let applicable = slots.any(|slot| {
                    !matches!(
                        plan.resolve(package, export, slot, output, |atom| {
                            atom.reference_applicability(
                                crate::semantic_intelligence::recognition::Evidence::Proved,
                                version,
                            )
                        }),
                        Err(Refusal::NoApplicableRule)
                    )
                });
                if !applicable {
                    return false;
                }
                let covered = demands.contains(export);
                has_covered_dispatch |= covered;
                !covered
            })
    });
    (has_covered_dispatch || allow_empty) && !uncovered
}

#[cfg(feature = "csharp")]
pub(super) fn endpoint_candidates<'a>(
    shadow: &'a super::Shadow,
    artifact: &crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact,
    project: &std::path::Path,
    domain: u64,
    capture_current: &mut Option<bool>,
    mut candidate: impl FnMut(EndpointCandidate<'a>),
) -> Result<(), crate::semantic_intelligence::Refusal> {
    use crate::layers::meta::{canonical_endpoint::CanonicalDeclaration, http::RouteShape};
    use crate::semantic_intelligence::Refusal;
    let owner = artifact.canonical_owner();
    let capture = shadow
        .java_captures
        .get(owner)
        .ok_or(Refusal::MissingProof)?;
    let revision = artifact.source_hash();
    if !shadow.scope.admits(owner)
        || !capture
            .project_file
            .as_deref()
            .is_some_and(|file| file == project || file.parent() == Some(project))
        || !capture.matches_source(owner, revision)
    {
        return Err(Refusal::MissingProof);
    }
    let packages: HashSet<_> = capture
        .artifacts
        .values()
        .map(|entry| (entry.artifact.as_str(), entry.version.as_str()))
        .collect();
    let plan = &shadow.active.plan;
    let retain_claim = capture
        .deployment
        .as_ref()
        .is_some_and(|deployment| deployment.inventory.is_some());
    if !endpoint_demand_coverage(plan, domain, packages, &capture.demands, retain_claim) {
        return Err(Refusal::MissingProof);
    }
    // The enclosing operation pins one capture. The checks above establish
    // exact source and scope before sharing its validation across domains.
    if !*capture_current.get_or_insert_with(|| {
        tracing::trace!(target: "clean_ctx::semantic_http", owner, revision,
            "Java HTTP candidate capture validation");
        capture.covers_source_spans(artifact.source_snapshot())
            && capture.candidate_inputs_current()
    }) {
        return Err(Refusal::MissingProof);
    }
    let mut type_routes = HashMap::new();
    for (index, occurrence) in capture.occurrences.iter().enumerate() {
        let Some(type_owner) = occurrence.type_owner() else {
            continue;
        };
        let observation = capture
            .annotation_observation(index)
            .ok_or(Refusal::MissingProof)?;
        let mut projected = None;
        let mut origins = std::collections::BTreeSet::new();
        let mut claims = Vec::new();
        project_endpoint(
            plan,
            observation,
            Some(domain),
            retain_claim,
            |projection, proofs, claim| {
                if projection == Err(Refusal::NoApplicableRule) {
                    return;
                }
                let route = match projection {
                    Ok((method, Some(prefixes))) => Some((method, prefixes)),
                    _ => None,
                };
                if *projected.get_or_insert(route) != route {
                    projected = Some(None);
                }
                origins.extend(proofs.iter().copied());
                claims.extend(claim);
            },
        );
        if let Some(route) = projected {
            // Distinct written type annotations remain competing even if
            // their projections happen to agree.
            type_routes
                .entry(type_owner.binary_type.as_str())
                .and_modify(|route| *route = None)
                .or_insert_with(|| {
                    route.map(|(method, paths)| {
                        (
                            type_owner,
                            method,
                            distinct_written_routes(paths)
                                .map(RouteShape::from_written)
                                .collect::<Vec<_>>(),
                            AnnotationProof {
                                observation,
                                origins,
                                claims,
                            },
                        )
                    })
                });
        }
    }
    let mut refusal = None;
    for (index, occurrence) in capture.occurrences.iter().enumerate() {
        let Some(method_owner) = occurrence.method_owner() else {
            continue;
        };
        let observation = capture
            .annotation_observation(index)
            .ok_or(Refusal::MissingProof)?;
        let mut routes = std::collections::BTreeMap::new();
        project_endpoint(
            &shadow.active.plan,
            observation,
            Some(domain),
            retain_claim,
            |projection, proofs, claim| match projection {
                Ok((method, route)) => {
                    let (selected, origins, claims) = routes
                        .entry(method)
                        .or_insert_with(|| (route, std::collections::BTreeSet::new(), Vec::new()));
                    merge_written_route(selected, route);
                    origins.extend(proofs.iter().copied());
                    claims.extend(claim);
                }
                Err(Refusal::NoApplicableRule) => {}
                Err(Refusal::CompetingProof) => refusal = Some(Refusal::CompetingProof),
                Err(reason) => {
                    refusal.get_or_insert(reason);
                }
            },
        );
        let type_route = type_routes.get(method_owner.binary_type.as_str());
        for (method, (written, origins, claims)) in routes {
            let (prefix, prefix_proof, unresolved_prefix) = match type_route {
                None => (None, None, false),
                Some(Some((type_owner, prefix_method, prefix, proof)))
                    if *prefix_method == method && type_owner.owns(method_owner) =>
                {
                    (Some(prefix), Some(proof.clone()), false)
                }
                Some(_) => {
                    // A present but unresolved prefix cannot establish a route.
                    (None, None, true)
                }
            };
            let method_proof = AnnotationProof {
                observation,
                origins,
                claims,
            };
            let mut push = |shape| {
                candidate((
                    method,
                    shape,
                    EndpointOccurrence {
                        operation: method_owner,
                        method: method_proof.clone(),
                        prefix: prefix_proof.clone(),
                        declaration: CanonicalDeclaration {
                            source: owner.into(),
                            source_hash: revision.into(),
                            start: method_owner.start,
                            end: method_owner.end,
                            name: method_owner.name.clone(),
                            kind: "method_declaration".into(),
                        },
                    },
                ))
            };
            if !method_owner.direct_type || unresolved_prefix {
                push(RouteShape::Unqualified);
                continue;
            }
            if let Some(written) = written {
                project_route_alternatives(
                    written,
                    prefix.map(Vec::as_slice),
                    shadow.http_candidates,
                    push,
                )?;
            } else {
                push(RouteShape::Unqualified);
            }
        }
    }
    refusal.map_or(Ok(()), Err)
}

#[cfg(feature = "csharp")]
#[path = "shadow_java_routes.rs"]
mod routes;
#[cfg(feature = "csharp")]
use routes::{
    distinct_written_routes, merge_written_route, project_route_alternatives,
};

#[cfg(test)]
#[path = "../../tests/semantic_intelligence/java_annotation_receipt.rs"]
mod tests;
