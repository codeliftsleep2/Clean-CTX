//! Read explicitly enrolled javac evidence at the artifact boundary.
use super::http;
#[path = "shadow_java_receipt.rs"]
mod receipt;
use receipt::Pin;
#[cfg(feature = "csharp")]
pub(super) use receipt::deployment::{corroborate, target_capture_coverage, target_identity, target_sources, verify_service_inventory};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

pub(super) fn target_memberships_agree(captures: &HashMap<String, Capture>) -> bool {
    let mut memberships = HashMap::new();
    captures.values().all(|capture| {
        let (Some(project), Some(target)) = (&capture.project_file, &capture.evaluated_target) else {
            return true;
        };
        *memberships.entry((project, &target.identity)).or_insert(&target.membership_revision)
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
    type_owner: Option<TypeOwner>,
    members: HashMap<String, Member>,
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
    values: Vec<String>,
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
    methods: HashMap<usize, MethodOwner>,
    artifacts: HashMap<String, ResolvedDependency>,
    dependency_witnesses: Vec<crate::layers::meta::semantic::SemanticDependency>,
    evaluated_target: Option<receipt::EvaluatedTarget>,
    #[cfg(feature = "csharp")]
    deployment: Option<receipt::Deployment>,
    project_file: Option<PathBuf>,
}

impl Capture {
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
                && occurrence
                    .type_owner
                    .as_ref()
                    .is_none_or(|owner| source.get(owner.start..owner.end).is_some())
                && self
                    .methods
                    .get(&start)
                    .is_none_or(|owner| source.get(owner.start..owner.end).is_some())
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
    for occurrence in &capture.occurrences {
        let (start, end) = occurrence.span;
        let annotation = occurrence.name.as_str();
        let method = capture.methods.get(&start);
        let method_owned = method.is_some();
        tracing::trace!(target: "clean_ctx::semantic_java", owner, revision, start, end, annotation,
            method_owned,
            evaluated_target = capture.evaluated_target.as_ref().filter(|_| version_current).map(|target| target.identity.as_str()),
            method_identity = ?method.map(|method| (&method.binary_type, &method.name, &method.parameters, method.start, method.end, method.direct_type)),
            type_owner = ?occurrence.type_owner.as_ref().map(|owner| (&owner.binary_type, owner.start, owner.end)),
            annotation_class_hash = occurrence.class_digest.as_str(),
            "Admitted javac annotation occurrence");
        if version_current && let Some(dependency) = capture.artifacts.get(&occurrence.archive) {
            tracing::trace!(target: "clean_ctx::semantic_java", owner, revision, start, end, annotation,
                artifact = dependency.artifact.as_str(), version = dependency.version.as_str(),
                "Javac annotation joined to enrolled resolved dependency");
            #[cfg(feature = "csharp")]
            if method_owned {
                project_endpoint(&shadow.active.plan, occurrence, dependency, None, false, |_, _, _| {});
            }
        }
    }
}

#[cfg(feature = "csharp")]
#[path = "shadow_java_projection.rs"]
mod projection;
#[cfg(feature = "csharp")]
use projection::{annotation_applicability, project_endpoint};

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
    occurrence: &'a Occurrence,
    dependency: &'a ResolvedDependency,
    origins: std::collections::BTreeSet<&'a super::super::Origin>,
    claims: Vec<super::super::receipt::CatalogClaimReceipt>,
}

#[cfg(feature = "csharp")]
impl EndpointOccurrence<'_> {
    pub(super) fn catalog_claims(&self) -> impl Iterator<Item = &super::super::receipt::CatalogClaimReceipt> {
        std::iter::once(&self.method).chain(self.prefix.iter()).flat_map(|proof| &proof.claims)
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
            self.method.occurrence.span,
            self.method.dependency.sha256.as_str(),
            self.method.dependency.version.as_str(),
            self.prefix.as_ref().map(|proof| (
                proof.occurrence.span,
                proof.dependency.sha256.as_str(),
                proof.dependency.version.as_str(),
            )),
        )
    }

    pub(super) fn same_occurrence(&self, other: &Self) -> bool {
        self.method.occurrence.span == other.method.occurrence.span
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
                annotation_start = proof.occurrence.span.0,
                annotation_end = proof.occurrence.span.1,
                annotation = proof.occurrence.name.as_str(),
                annotation_class_hash = proof.occurrence.class_digest.as_str(),
                reference_sha256 = proof.dependency.sha256.as_str(),
                artifact = proof.dependency.artifact.as_str(),
                version = proof.dependency.version.as_str(),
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
                            annotation_applicability(atom, version)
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
    let capture = shadow.java_captures.get(owner).ok_or(Refusal::MissingProof)?;
    let revision = artifact.source_hash();
    if !shadow.scope.admits(owner)
        || !capture.project_file.as_deref().is_some_and(|file| {
            file == project || file.parent() == Some(project)
        })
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
    let retain_claim = capture.deployment.as_ref().is_some_and(|deployment| deployment.inventory.is_some());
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
    for occurrence in &capture.occurrences {
        let Some(type_owner) = &occurrence.type_owner else {
            continue;
        };
        let dependency = &capture.artifacts[&occurrence.archive];
        let mut projected = None;
        let mut origins = std::collections::BTreeSet::new();
        let mut claims = Vec::new();
        project_endpoint(
            plan,
            occurrence,
            dependency,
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
                            {
                                let mut seen = HashSet::new();
                                paths.iter().map(String::as_str)
                                    .chain(paths.is_empty().then_some("/"))
                                    .filter(|path| seen.insert(*path))
                                    .map(RouteShape::from_written)
                                    .collect::<Vec<_>>()
                            },
                            AnnotationProof {
                                occurrence,
                                dependency,
                                origins,
                                claims,
                            },
                        )
                    })
                });
        }
    }
    let mut refusal = None;
    for occurrence in &capture.occurrences {
        let Some(method_owner) = capture.methods.get(&occurrence.span.0) else {
            continue;
        };
        let dependency = &capture.artifacts[&occurrence.archive];
        let mut routes = std::collections::BTreeMap::new();
        project_endpoint(
            &shadow.active.plan,
            occurrence,
            dependency,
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
                occurrence,
                dependency,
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
                    written, prefix.map(Vec::as_slice), shadow.http_candidates, push,
                )?;
            } else {
                push(RouteShape::Unqualified);
            }
        }
    }
    refusal.map_or(Ok(()), Err)
}

#[cfg(feature = "csharp")]
fn project_route_alternatives<'a>(
    written: &'a [String],
    prefixes: Option<&[crate::layers::meta::http::RouteShape<'a>]>,
    bound: std::num::NonZeroUsize,
    mut push: impl FnMut(crate::layers::meta::http::RouteShape<'a>),
) -> Result<(), crate::semantic_intelligence::Refusal> {
    use crate::layers::meta::http::RouteShape;

    let routes = written.iter().map(String::as_str).chain(written.is_empty().then_some("/"));
    let mut seen = HashSet::new();
    let routes = routes.filter(|route| seen.insert(*route));
    if let Some(prefixes) = prefixes.filter(|prefixes| prefixes.len() > 1) {
        // Preflight the fan-out before emitting candidates. The index still
        // applies its own limit to each method and arity partition.
        let route_limit = bound.get() / prefixes.len();
        let routes: Vec<_> = routes.take(route_limit + 1).collect();
        if routes.len() > route_limit {
            return Err(crate::semantic_intelligence::Refusal::CandidateLimit);
        }
        for route in routes {
            let shape = RouteShape::from_written(route);
            for prefix in prefixes {
                push(shape.clone().prefixed(prefix.clone()));
            }
        }
    } else {
        for route in routes {
            let shape = RouteShape::from_written(route);
            push(match prefixes.and_then(|prefixes| prefixes.first()) {
                Some(prefix) => shape.prefixed(prefix.clone()),
                None => shape,
            });
        }
    }
    Ok(())
}

#[cfg(feature = "csharp")]
fn merge_written_route<'a>(selected: &mut Option<&'a [String]>, route: Option<&'a [String]>) {
    if *selected != route {
        *selected = None;
    }
}

#[cfg(feature = "csharp")]
fn select_written_route<'a>(
    occurrence: &'a Occurrence,
    recipe: &crate::layers::meta::http::EndpointRecipe,
) -> Option<&'a [String]> {
    let members = &recipe.path_members;
    if occurrence
        .members
        .iter()
        .any(|(name, member)| member.explicit && !members.contains(name))
    {
        return None;
    }
    let mut explicit = members
        .iter()
        .filter_map(|name| occurrence.members.get(name))
        .filter(|member| member.explicit);
    if let Some(member) = explicit.next() {
        return (!member.values.is_empty()
            && explicit
                .all(|other| recipe.allow_equal_path_aliases && other.values == member.values))
        .then_some(member.values.as_slice());
    }
    (recipe.empty_default_path
        && members.iter().all(|name| {
            occurrence.members.get(name).is_some_and(|member| {
                member.values.is_empty()
                    || matches!(member.values.as_slice(), [value] if value.is_empty())
            })
        }))
    .then_some(&[])
}

#[cfg(test)]
#[path = "../../tests/semantic_intelligence/java_annotation_receipt.rs"]
mod tests;
