//! Current direct provider positions of admitted router installation calls.
use crate::ir::typescript_resolution::{
    TypeScriptAuthority,
    declaration_facets::{ExpressionFacet, ExpressionValue},
};
use crate::layers::meta::{
    canonical_endpoint::CanonicalEndpoint,
    semantic::{EntityRef, SemanticEdge, SemanticRelation},
};
use crate::workspace::index::WorkspaceIndex;
use serde_json::{Value, json};
use std::collections::HashMap;

type Placements = HashMap<(usize, usize), Option<Value>>;

pub(crate) fn attach(index: &WorkspaceIndex, edges: &[SemanticEdge], rendered: &mut [Value]) {
    let mut sources = HashMap::new();
    for (edge, value) in edges.iter().zip(rendered) {
        if edge.relation != SemanticRelation::ProvidesRouteConfig {
            continue;
        }
        let Some(CanonicalEndpoint::InvocationOccurrence {
            invocation_occurrence: call,
        }) = edge.subject.canonical.as_ref()
        else {
            continue;
        };
        let Some(file) = edge.subject.file.as_deref() else {
            continue;
        };
        let Some((authority, placements)) = sources
            .entry(file)
            .or_insert_with(|| {
                let authority = index.retained_typescript_authority(file)?;
                Some((authority, collect(authority)))
            })
            .as_ref()
        else {
            continue;
        };
        if call.source != authority.source || call.source_hash != authority.source_hash {
            continue;
        }
        if let Some(Some(placement)) = placements.get(&(call.start, call.end)) {
            value["evidence"]["provider_position"] = placement.clone();
        }
    }
}

fn collect(authority: &TypeScriptAuthority) -> Placements {
    let mut result = Placements::new();
    for (id, providers) in super::super::application_config_providers::registration_roots(authority)
    {
        let owner = super::super::string_token_authority::owner(id, "ApplicationConfig");
        record(authority, providers, &owner, &mut result);
    }
    for facet in &authority.invocation_facets {
        if let Some(args) = super::call(authority, facet)
            && let Some(providers) =
                super::super::bootstrap_inline_providers::registration_root(authority, facet, args)
        {
            record(authority, providers, &super::subject(facet), &mut result);
        }
    }
    result
}

fn record(
    authority: &TypeScriptAuthority,
    providers: &ExpressionFacet,
    owner: &EntityRef,
    result: &mut Placements,
) {
    let ExpressionValue::Array(entries) = &providers.value else {
        return;
    };
    if !authority.admits_demanded_structure(&authority.source, &authority.source_hash, providers) {
        return;
    }
    let field = super::super::bootstrap_references::application_operands().providers_field;
    for entry in entries {
        if !matches!(entry.value, ExpressionValue::Call(..))
            || !super::super::route_objects::contains(providers, entry)
        {
            continue;
        }
        result
            .entry((entry.start, entry.end))
            .and_modify(|entry| *entry = None)
            .or_insert_with(|| {
                Some(json!({
                    "field": field,
                    "owner": owner,
                    "owner_identity": owner.canonical,
                    "source_hash": authority.source_hash,
                    "span": { "start_byte": providers.start, "end_byte": providers.end },
                }))
            });
    }
}
