//! Scope installed MVC method projection to the pinned domain candidate index.
use super::{Candidate, Key, partitions};
use crate::{
    dotnet_meta::semantic::aspnet_http::{EndpointFact, EndpointOccurrence},
    layers::meta::http::Method,
    semantic_intelligence::candidates::BoundedBuckets,
};
use std::num::NonZeroUsize;

pub(super) struct ClrCandidate<'a> {
    pub(super) occurrence: &'a EndpointOccurrence<'static>,
    identity: &'a str,
    method: Method,
    pub(super) proof: Option<super::super::EndpointMethodProof<'a>>,
}

pub(super) type Endpoints<'a> = BoundedBuckets<Key, Candidate<'a, ClrCandidate<'a>>>;
pub(super) type Bucket<'a> = [Candidate<'a, ClrCandidate<'a>>];

#[cfg(all(test, feature = "dotnet"))]
pub(super) fn endpoints(
    artifact: &super::SemanticCompilationArtifact,
    bound: NonZeroUsize,
) -> Endpoints<'_> {
    index_facts(
        artifact.http_endpoints().iter().map(embedded_occurrence),
        bound,
        |_| None,
    )
}

pub(super) type Occurrence<'a> = (
    &'a EndpointOccurrence<'static>,
    Option<&'a EndpointFact<'static>>,
);

pub(super) fn embedded_occurrence<'a>(fact: &'a EndpointFact<'static>) -> Occurrence<'a> {
    (&fact.occurrence, Some(fact))
}

pub(super) fn index_facts<'a>(
    facts: impl IntoIterator<Item = Occurrence<'a>>,
    bound: NonZeroUsize,
    mut resolve: impl FnMut(Occurrence<'a>) -> Option<super::super::EndpointMethodProof<'a>>,
) -> Endpoints<'a> {
    BoundedBuckets::compile_scoped(
        facts.into_iter().filter_map(|(occurrence, embedded)| {
            let shape = occurrence.shape();
            let proof = resolve((occurrence, embedded));
            let (method, identity) = if let Some(proof) = &proof {
                (proof.method, proof.reference.attribute.type_name())
            } else {
                let fact = embedded?;
                (fact.method, fact.attribute_identity.as_str())
            };
            if proof.is_some() {
                tracing::trace!(
                    target: "clean_ctx::semantic_http",
                    owner = %occurrence.action.source.display(),
                    action_start = occurrence.action.start,
                    action_end = occurrence.action.end,
                    attribute_start = occurrence.attribute.start_byte,
                    attribute_end = occurrence.attribute.end_byte,
                    attribute_identity = %identity,
                    embedded_identity = %embedded.map_or("", |fact| fact.attribute_identity.as_str()),
                    embedded_method = %embedded.map_or("", |fact| fact.method.as_str()),
                    catalog_method = %method,
                    "Installed CLR endpoint method selected"
                );
            }
            let candidate = ClrCandidate {
                occurrence,
                identity,
                method,
                proof,
            };
            Some(((method, shape.arity()), (shape, candidate)))
        }),
        bound,
    )
}

pub(super) fn bucket_revision(bucket: &Bucket<'_>) -> String {
    let members = bucket
        .iter()
        .map(|(_, candidate)| {
            let endpoint = candidate.occurrence;
            (
                &endpoint.action.source,
                endpoint.action.source_hash.as_str(),
                endpoint.action.start,
                endpoint.action.end,
                endpoint.action.name.as_str(),
                endpoint.action.kind.as_str(),
                candidate.identity,
                endpoint.attribute.start_byte,
                endpoint.attribute.end_byte,
                candidate.method.as_str(),
                endpoint.template.as_deref(),
            )
        })
        .collect();
    partitions::revision(members)
}
