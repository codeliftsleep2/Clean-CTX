use super::super::super::java;
use super::{
    Binding, BoundedBuckets, Candidate, CandidateScope, Comparison, HttpPath, Key, Method, Outcome,
    RouteShape, partitions, select_with_partitions,
};

pub(super) fn index_target<'capture, 'artifact>(
    shadow: &'capture super::Shadow,
    project: &std::path::Path,
    domain: u64,
    artifacts: impl IntoIterator<
        Item = &'artifact crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact,
    >,
    current: &mut std::collections::HashMap<&'artifact str, Option<bool>>,
) -> Result<
    BoundedBuckets<Key, Candidate<'capture, java::EndpointOccurrence<'capture>>>,
    crate::semantic_intelligence::Refusal,
> {
    let project = project
        .to_str()
        .ok_or(crate::semantic_intelligence::Refusal::MissingProof)?;
    let project = crate::dictionary::path::canonical_identity_key(project);
    let project = std::path::Path::new(&project);
    let mut index = BoundedBuckets::empty();
    for artifact in artifacts {
        java::endpoint_candidates(
            shadow,
            artifact,
            project,
            domain,
            current.entry(artifact.canonical_owner()).or_default(),
            |(method, shape, evidence)| {
                index.insert_scoped(
                    (method, shape.arity()),
                    (shape, evidence),
                    shadow.http_candidates,
                )
            },
        )?;
    }
    Ok(index)
}

pub(super) fn shaped_partition_revision<'a, Evidence, Member: Ord + serde::Serialize>(
    bucket: &'a [Candidate<'_, Evidence>],
    mut identity: impl FnMut(&'a Evidence) -> Member,
) -> String {
    use crate::layers::meta::http::Segment;
    let members = bucket.iter().map(|(shape, endpoint)| {
        let route = match shape {
            RouteShape::Unqualified => None,
            RouteShape::Fixed(segments) => Some(
                segments
                    .iter()
                    .map(|segment| match segment {
                        Segment::Literal(text) => Some(*text),
                        Segment::Parameter => None,
                    })
                    .collect::<Vec<_>>(),
            ),
        };
        (identity(endpoint), route)
    });
    partitions::revision(members.collect())
}

pub(super) fn compare_without_deployment(
    index: &BoundedBuckets<Key, Candidate<'_, java::EndpointOccurrence<'_>>>,
    binding: &Binding,
    scope: CandidateScope<'_>,
    method: Method,
    path: &HttpPath,
    corroborate: impl FnOnce(&java::EndpointOccurrence<'_>, &RouteShape<'_>, &[&str]),
    mut revision: impl FnMut(
        Key,
        &[Candidate<'_, java::EndpointOccurrence<'_>>],
    ) -> (String, Option<String>),
) -> Comparison {
    let mut partitions = [None, None];
    let outcome = select_with_partitions(
        index,
        binding,
        scope,
        (Some(method), Some(path)),
        java::EndpointOccurrence::same_occurrence,
        |partition, bucket| {
            let revisions = bucket.map(|bucket| revision(partition.key, bucket));
            let project_partition = revisions.as_ref().and_then(|(source, runtime)| {
                partition.jvm_project_revision(source, runtime.as_deref()?)
            });
            tracing::trace!(
                target: "clean_ctx::semantic_http",
                domain_revision = partition.domain_revision,
                candidate_scope = ?partition.scope,
                service = partition.service,
                invocation_start = binding.consumer.start,
                method = %partition.key.0,
                arity = ?partition.key.1,
                candidates = ?bucket.map(<[_]>::len),
                partition_revision = ?revisions.as_ref().map(|(source, _)| source),
                runtime_partition_revision = ?revisions.as_ref().and_then(|(_, runtime)| runtime.as_deref()),
                project_partition = ?project_partition,
                "HTTP shadow artifact candidate partition"
            );
            partitions[usize::from(partition.key.1.is_none())] = project_partition;
        },
        |(route, endpoint), segments| {
            if endpoint.declaration == binding.destination {
                endpoint.trace_provenance(&binding.service);
                corroborate(endpoint, route, segments);
                Outcome::Potential
            } else {
                Outcome::Incomplete
            }
        },
    );
    Comparison {
        outcome,
        partitions,
    }
}
