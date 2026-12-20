use super::super::http;
#[cfg(feature = "csharp")]
use super::project_endpoint;

pub(crate) fn observe(
    owner: &str,
    revision: &str,
    source: &str,
    #[cfg(feature = "spring_boot")] ordinary: &[crate::layers::meta::semantic::SemanticEdge],
) {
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
    #[cfg(feature = "spring_boot")]
    let roles = if shadow.active.plan.has_jvm_annotation_roles() {
        shadow.active.plan.as_ref()
    } else {
        crate::spring_meta::annotations::native_role_plan()
    };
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
            tracing::trace!(target: "clean_ctx::semantic_java", owner, revision, start, end, annotation = observation.occurrence.name.as_str(),
                artifact = observation.dependency.artifact.as_str(), version = observation.dependency.version.as_str(),
                "Javac annotation joined to enrolled resolved dependency");
            #[cfg(feature = "spring_boot")]
            if let Some((recipe, resolved)) = super::annotation::resolve_role(roles, observation) {
                let origins = &resolved.equivalent_origins;
                tracing::trace!(target: "clean_ctx::semantic_java", owner, revision, start, end, annotation,
                    ?recipe, ?origins, "Java annotation catalog role comparison");
                qualified_roles.push(super::annotation::NativeRole {
                    observation,
                    recipe,
                    resolved,
                });
            }
            #[cfg(feature = "csharp")]
            if method_owned {
                project_endpoint(&shadow.active.plan, observation, None, false, |_, _, _| {});
            }
        }
    }
    #[cfg(feature = "spring_boot")]
    let ordinary_keys: std::collections::HashSet<_> = ordinary
        .iter()
        .map(|edge| {
            (
                edge.relation,
                edge.subject.name.as_str(),
                edge.object.name.as_str(),
            )
        })
        .collect();
    #[cfg(feature = "spring_boot")]
    super::annotation::metadata_relationships(
        &qualified_roles,
        source,
        owner,
        revision,
        |edge, roles| {
            let matched = ordinary_keys.contains(&(
                edge.relation,
                edge.subject.name.as_str(),
                edge.object.name.as_str(),
            ));
            let origins: Vec<_> = roles
                .iter()
                .map(|role| &role.resolved.equivalent_origins)
                .collect();
            tracing::trace!(target: "clean_ctx::semantic_java", owner, revision, relation = ?edge.relation,
            subject = edge.subject.name.as_str(), object = edge.object.name.as_str(),
            matched, ?origins, "Java native metadata relationship comparison");
        },
    );
}
