//! Exact written argument occurrences for already established configuration pairs.
use crate::ir::typescript_resolution::{Resolution, declaration_facets::ExpressionValue};
use crate::layers::meta::canonical_endpoint::CanonicalEndpoint;
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};
use crate::workspace::index::WorkspaceIndex;
use serde_json::{Value, json};
use std::collections::HashMap;

pub(crate) fn attach(index: &WorkspaceIndex, edges: &[SemanticEdge], rendered: &mut [Value]) {
    let mut results = HashMap::new();
    for (edge, rendered) in edges.iter().zip(rendered) {
        if edge.relation != SemanticRelation::IncludesApplicationConfig {
            continue;
        }
        let (Some(file), Some(owner), Some(input)) = (
            edge.subject.file.as_deref(),
            edge.subject.canonical.as_ref(),
            edge.object.canonical.as_ref(),
        ) else {
            continue;
        };
        let Some(arguments) = results
            .entry((file, owner))
            .or_insert_with(|| collect(index, file, &edge.subject))
            .as_ref()
            .and_then(|by_input| by_input.get(input))
        else {
            continue;
        };
        rendered["evidence"]["configuration_arguments"] =
            json!({"exhaustive": false, "entries": arguments});
    }
}

fn collect(
    index: &WorkspaceIndex,
    file: &str,
    subject: &EntityRef,
) -> Option<HashMap<CanonicalEndpoint, Vec<Value>>> {
    let authority = index.retained_typescript_authority(file)?;
    let owner = subject.canonical.as_ref()?;
    let CanonicalEndpoint::Declaration { declaration, .. } = owner else {
        return None;
    };
    let facet = authority.declaration_facets.iter().find(|facet| {
        let id = &facet.declaration;
        id.source == authority.source
            && id.name == declaration.name
            && id.start == declaration.start
    })?;
    let id = &facet.declaration;
    if super::super::string_token_authority::owner(id, "ApplicationConfig")
        .canonical
        .as_ref()
        != Some(owner)
    {
        return None;
    }
    let mut by_input = HashMap::<CanonicalEndpoint, Vec<Value>>::new();
    for (index, argument) in super::result_args(authority, facet)?.iter().enumerate() {
        let ExpressionValue::Reference(Resolution::Resolved(input)) = &argument.value else {
            continue;
        };
        if authority.demanded_reference_at(
            &id.source,
            &id.source_hash,
            argument.start,
            argument.end,
        ) != Some(input)
        {
            continue;
        }
        let Some(input) =
            super::super::string_token_authority::owner(input, "ApplicationConfig").canonical
        else {
            continue;
        };
        by_input.entry(input).or_default().push(json!({
            "argument_index": index,
            "file": id.source,
            "source_hash": id.source_hash,
            "span": {"start_byte": argument.start, "end_byte": argument.end},
        }));
    }
    Some(by_input)
}
