use super::super::http;
#[cfg(feature = "csharp")]
use super::projection::project_endpoint_with_members;

#[cfg(feature = "spring_boot")]
pub(crate) fn demands_parser_metadata(owner: Option<&str>) -> bool {
    tracing::enabled!(target: "clean_ctx::semantic_java", tracing::Level::TRACE)
        && http::reader().is_some_and(|reader| owner.is_none_or(|owner| reader.may_have_java_capture(owner)))
}

pub(crate) fn observe(
    owner: &str,
    revision: &str,
    source: &str,
    #[cfg(feature = "spring_boot")] ordinary: &[crate::layers::meta::semantic::SemanticEdge],
    #[cfg(feature = "spring_boot")] syntax: &crate::ir::java_field_evidence::JavaMetadataSyntax,
    #[cfg(feature = "spring_boot")] fidelity: crate::compression::Fidelity,
) {
    // This entry point only reports standalone compilation diagnostics.
    // Batch composition independently opens its pinned evidence snapshot.
    if !tracing::enabled!(target: "clean_ctx::semantic_java", tracing::Level::TRACE) {
        return;
    }
    let Some(reader) = http::reader() else {
        return;
    };
    let Some(shadow) = reader.pin(owner) else {
        return;
    };
    let Some(capture) = shadow.java_captures.get(owner) else {
        return;
    };
    if !capture.matches_source(owner, revision) || !capture.covers_source_spans(source) {
        return;
    }
    use crate::layers::meta::semantic::SemanticDependency;

    let mut observed = std::collections::HashMap::new();
    if !SemanticDependency::revisions_current_in(capture.inputs.iter().map(SemanticDependency::revision), &mut observed) {
        return;
    }
    let version_current = !capture.dependency_witnesses.is_empty()
        && SemanticDependency::revisions_current_in(
            capture.dependency_witnesses.iter().map(SemanticDependency::revision),
            &mut observed,
        );
    #[cfg(feature = "spring_boot")]
    let roles = reader.jvm_role_plan(&shadow);
    #[cfg(feature = "spring_boot")]
    let mut qualified_roles = Vec::new();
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
            field_owner = ?occurrence.field_owner().map(|owner| (&owner.binary_type, &owner.name, owner.start, owner.end, owner.descriptor.as_deref())),
            annotation_class_hash = occurrence.class_digest.as_str(),
            "Admitted javac annotation occurrence");
        if version_current && let Some(observation) = capture.annotation_observation(index) {
            #[cfg(any(feature = "spring_boot", feature = "csharp"))]
            let mut read_member = super::annotation::member_reader(occurrence);
            tracing::trace!(target: "clean_ctx::semantic_java", owner, revision, start, end, annotation = observation.occurrence.name.as_str(),
                artifact = observation.dependency.artifact.as_str(), version = observation.dependency.version.as_str(),
                "Javac annotation joined to enrolled resolved dependency");
            #[cfg(feature = "spring_boot")]
            if let Some(role) = super::annotation::resolve_role_with_members(roles, observation, &mut read_member) {
                let origins: Vec<_> = std::iter::once(&role.resolved.primary.origin)
                    .chain(role.resolved.equivalent_origins.iter().copied()).collect();
                tracing::trace!(target: "clean_ctx::semantic_java", owner, revision, start, end, annotation,
                    recipe = ?role.recipe, knowledge_revision = ?role.revision, ?origins,
                    "Java annotation catalog role comparison");
                qualified_roles.push(role);
            }
            #[cfg(feature = "csharp")]
            if method_owned {
                project_endpoint_with_members(&shadow.active.plan, observation, None, false, &mut read_member, |_, _, _| {});
            }
        }
    }
    #[cfg(feature = "spring_boot")]
    {
        use crate::layers::meta::semantic::SemanticRelation;
        let mut remaining = std::collections::HashMap::new();
        for edge in ordinary.iter().filter(|edge| {
            matches!(
                edge.relation,
                SemanticRelation::BeanProduces | SemanticRelation::ConfigurationProperties | SemanticRelation::Autowired
            )
        }) {
            *remaining.entry(metadata_edge_key(edge)).or_insert(0usize) += 1;
        }
        let mut unmatched_native = 0;
        super::annotation::metadata_relationships(
            &qualified_roles,
            source,
            owner,
            revision,
            syntax,
            fidelity,
            |edge, roles| {
                let matched = remaining.get_mut(&metadata_edge_key(&edge)).is_some_and(|count| {
                    if *count == 0 {
                        return false;
                    }
                    *count -= 1;
                    true
                });
                unmatched_native += usize::from(!matched);
                let origins: Vec<_> = roles
                    .iter()
                    .flat_map(|role| std::iter::once(&role.resolved.primary.origin)
                        .chain(role.resolved.equivalent_origins.iter().copied()))
                    .collect();
                let knowledge_revisions: Vec<_> = roles.iter().map(|role| role.revision).collect();
                tracing::trace!(target: "clean_ctx::semantic_java", owner, revision, relation = ?edge.relation,
                    subject = edge.subject.name.as_str(), object = edge.object.name.as_str(),
                    matched, ?origins, ?knowledge_revisions, "Java native metadata relationship comparison");
            },
        );
        let unmatched_ordinary: usize = remaining.values().sum();
        tracing::trace!(target: "clean_ctx::semantic_java", owner, revision, version_current,
            unmatched_ordinary, unmatched_native,
            shadow_catalog_epoch = shadow.active.epoch,
            checked_input_paths = observed.len(),
            "Java native metadata parity totals");
    }
}

#[cfg(feature = "spring_boot")]
type MetadataEndpointKey<'a> = (&'static str, &'static str, &'a str);

#[cfg(feature = "spring_boot")]
type MetadataEdgeKey<'a> = (
    crate::layers::meta::semantic::SemanticRelation,
    MetadataEndpointKey<'a>,
    MetadataEndpointKey<'a>,
    &'static str,
);

/// Compare the public relationship shape. The native side independently
/// retains the canonical declaration positions and source revision.
#[cfg(feature = "spring_boot")]
fn metadata_edge_key(edge: &crate::layers::meta::semantic::SemanticEdge) -> MetadataEdgeKey<'_> {
    (
        edge.relation,
        (edge.subject.domain, edge.subject.entity_type, edge.subject.name.as_str()),
        (edge.object.domain, edge.object.entity_type, edge.object.name.as_str()),
        edge.layer,
    )
}
