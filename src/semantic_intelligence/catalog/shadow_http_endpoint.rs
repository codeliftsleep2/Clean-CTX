//! Endpoint catalog comparison against compiler evidence.
use super::{CapturedReference, Evidence, HashMap, ReferenceOwner, reader};
use crate::layers::meta::http::EndpointRecipeTarget;

pub(crate) fn observe_endpoints(
    owner: &str,
    facts: &[crate::dotnet_meta::semantic::aspnet_http::EndpointFact<'_>],
) {
    // This comparison emits diagnostics only. Durable authorization obtains
    // its own pinned evidence through the publication path.
    if facts.is_empty()
        || !tracing::enabled!(target: "clean_ctx::semantic_http", tracing::Level::TRACE)
    {
        return;
    }
    let Some(shadow) = reader().and_then(|reader| reader.pin(owner)) else {
        return;
    };
    let plan = &shadow.active.plan;
    let mut verified = HashMap::new();
    let mut capture_current = None;
    for fact in facts {
        if fact.action.source.to_str() != Some(owner) {
            continue;
        }
        let mut slots = plan
            .http_endpoint_slots_for_target(fact.attribute_identity, EndpointRecipeTarget::Method)
            .peekable();
        if slots.peek().is_none() {
            continue;
        }
        let bound = shadow.evaluated_references.as_ref().and_then(|evidence| {
            if !*capture_current.get_or_insert_with(|| {
                crate::layers::meta::semantic::SemanticDependency::all_current(&evidence.inputs)
            }) {
                return None;
            }
            evidence.bind(owner, fact, &mut verified)
        });
        for (package, slot, output) in slots {
            let result = plan.resolve(package, fact.attribute_identity, slot, output, |atom| {
                bound
                    .as_ref()
                    .map_or(Evidence::Unknown, |bound| bound.prove(package, atom))
            });
            if let Some(CapturedReference {
                target,
                ownership,
                attribute,
                action_operation,
            }) = &bound
            {
                let pack = match ownership {
                    ReferenceOwner::FrameworkPack { pack, .. } => Some(pack.as_str()),
                    ReferenceOwner::Package { .. } => None,
                };
                tracing::trace!(
                    target: "clean_ctx::semantic_http",
                    descriptor = slot,
                    target_framework = target,
                    assembly_identity = attribute.assembly_identity.as_str(),
                    ?action_operation,
                    reference_pack = ?pack,
                    catalog_applicable = result.is_ok(),
                    method_agreed = result.as_ref().is_ok_and(|resolved| {
                        plan.http_endpoint_method(&resolved.primary.claim) == Some(fact.method)
                    }),
                    "ASP.NET endpoint comparison against captured compiler evidence"
                );
            }
            if let Err(reason) = result {
                tracing::trace!(
                    target: "clean_ctx::semantic_http",
                    catalog_epoch = shadow.active.epoch,
                    descriptor = slot,
                    action_start = fact.action.start,
                    action_revision = %fact.action.source_hash,
                    attribute_identity = fact.attribute_identity,
                    ?reason,
                    "HTTP endpoint catalog proof unavailable"
                );
            }
        }
    }
}
