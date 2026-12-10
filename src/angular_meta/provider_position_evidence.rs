//! Query-time strategy evidence replayed from the exact provider registration position.

use super::Position;
use crate::angular_meta::{
    application_config_providers, bootstrap_inline_providers, bootstrap_references,
    provider_composition::{Entry, proved_entries, qualified_entries},
    provider_pair_authority::{Strategy, pair_entry},
    route_providers,
    string_token_authority::{owner, provider_array_at},
};
use crate::ir::typescript_resolution::{
    TypeScriptAuthority,
    declaration_facets::{ExpressionFacet, ExpressionValue},
};
use crate::layers::meta::{
    canonical_endpoint::{CanonicalDeclaration, CanonicalEndpoint},
    semantic::{EntityRef, SemanticEdge, SemanticRelation},
};
use crate::workspace::{index::WorkspaceIndex, scope::WorkspaceScope};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Eq, Hash, PartialEq)]
enum Token {
    Declaration(CanonicalDeclaration),
    StringValue(Vec<u16>),
}

impl Token {
    fn from_entity(entity: &EntityRef) -> Option<Self> {
        match entity.canonical.as_ref()? {
            CanonicalEndpoint::Declaration { declaration, .. } => {
                Some(Self::Declaration(declaration.clone()))
            }
            CanonicalEndpoint::StringValue { string_value, .. } => {
                Some(Self::StringValue(string_value.clone()))
            }
            _ => None,
        }
    }
}

type SourceRevision<'a> = (&'a Path, &'a str);
type Roots<'a> = HashMap<CanonicalEndpoint, (SourceRevision<'a>, &'a ExpressionFacet)>;

#[derive(Default)]
struct StrategyEvidence {
    canonical: Vec<Value>,
    written: Vec<Value>,
}

pub(crate) fn attach(
    index: &WorkspaceIndex,
    scope: Option<&WorkspaceScope>,
    edges: &[SemanticEdge],
    rendered: &mut [Value],
) {
    let mut results = HashMap::new();
    let mut roots = HashMap::new();
    for (edge, value) in edges.iter().zip(rendered) {
        let position = match edge.relation {
            SemanticRelation::RegistersProvider => Position::Ordinary,
            SemanticRelation::RegistersViewProvider => Position::View,
            _ => continue,
        };
        let (Some(file), Some(actual), Some(token)) = (
            edge.subject.file.as_deref(),
            edge.subject.canonical.as_ref(),
            Token::from_entity(&edge.object),
        ) else {
            continue;
        };
        let Some(proof) = results
            .entry((file, actual, edge.relation))
            .or_insert_with(|| collect(index, scope, file, &edge.subject, position, &mut roots))
            .as_ref()
        else {
            continue;
        };
        let Some(entries) = proof.get(&token) else {
            continue;
        };
        if !entries.canonical.is_empty() {
            value["evidence"]["provider_strategies"] = json!({
                "position": position.field(), "exhaustive": false, "entries": entries.canonical,
            });
        }
        if !entries.written.is_empty() {
            value["evidence"]["written_provider_strategies"] = json!({
                "position": position.field(), "exhaustive": false, "entries": entries.written,
            });
        }
    }
}

fn collect<'a>(
    index: &'a WorkspaceIndex,
    scope: Option<&WorkspaceScope>,
    file: &'a str,
    subject: &EntityRef,
    position: Position,
    roots: &mut HashMap<(&'a str, &'static str), Roots<'a>>,
) -> Option<HashMap<Token, StrategyEvidence>> {
    let authority = index.retained_typescript_authority(file)?;
    let actual = subject.canonical.as_ref()?;
    let (revision, array, strict) = match subject.entity_type {
        family @ ("Route" | "ApplicationConfig" | "ApplicationBootstrap")
            if position == Position::Ordinary =>
        {
            let catalog = roots.entry((file, family)).or_insert_with(|| match family {
                "Route" => route_providers::registration_roots(authority)
                    .into_iter()
                    .filter_map(|(subject, id, array)| {
                        Some((
                            subject.canonical?,
                            ((id.source.as_path(), id.source_hash.as_str()), array),
                        ))
                    })
                    .collect(),
                "ApplicationBootstrap" => authority
                    .invocation_facets
                    .iter()
                    .filter_map(|facet| {
                        let args = bootstrap_references::call(authority, facet)?;
                        let array =
                            bootstrap_inline_providers::registration_root(authority, facet, args)?;
                        Some((
                            bootstrap_references::subject(facet).canonical?,
                            ((facet.source.as_path(), facet.source_hash.as_str()), array),
                        ))
                    })
                    .collect(),
                _ => application_config_providers::registration_roots(authority)
                    .into_iter()
                    .filter_map(|(id, array)| {
                        Some((
                            owner(id, "ApplicationConfig").canonical?,
                            ((id.source.as_path(), id.source_hash.as_str()), array),
                        ))
                    })
                    .collect(),
            });
            let &(revision, array) = catalog.get(actual)?;
            (revision, array, true)
        }
        _ => {
            let (id, array) = provider_array_at(authority, &subject.name, position)?;
            let kind = position.owner_type(authority, id)?;
            if array.start >= array.end
                || array.end > id.end
                || owner(id, kind).canonical.as_ref() != Some(actual)
            {
                return None;
            }
            ((id.source.as_path(), id.source_hash.as_str()), array, false)
        }
    };
    let mut by_token = HashMap::<Token, StrategyEvidence>::new();
    let mut observed = HashSet::new();
    let entries = if strict {
        proved_entries(authority, array)
    } else {
        qualified_entries(authority, array)
    };
    for entry in entries {
        if scope.is_some_and(|scope| !entry.source.to_str().is_some_and(|path| scope.admits(path)))
        {
            continue;
        }
        if let Some((token, strategy, kind, target)) =
            written_strategy(authority, scope, revision, entry)
            && observed.insert((
                entry.source,
                entry.hash,
                entry.facet.start,
                entry.facet.end,
                strategy,
            ))
        {
            by_token.entry(token).or_default().written.push(json!({
                "strategy": strategy, "expression_kind": kind,
                "entry": { "file": entry.source, "source_hash": entry.hash,
                    "span": {"start_byte": entry.facet.start, "end_byte": entry.facet.end} },
                "expression_span": {"start_byte": target.start, "end_byte": target.end},
            }));
        }
        for (written, strategy) in [
            ("useClass", Strategy::Class),
            ("useFactory", Strategy::Factory),
            ("useExisting", Strategy::Existing),
        ] {
            let Some((token, target)) = pair_entry(authority, revision, entry, strategy) else {
                continue;
            };
            let Some(token) = Token::from_entity(&token) else {
                continue;
            };
            if scope.is_some_and(|scope| {
                target
                    .file
                    .as_deref()
                    .is_some_and(|path| !scope.admits(path))
            }) {
                continue;
            }
            if observed.insert((
                entry.source,
                entry.hash,
                entry.facet.start,
                entry.facet.end,
                written,
            )) {
                by_token.entry(token).or_default().canonical.push(json!({
                    "strategy": written,
                    "target": target,
                    "target_identity": target.canonical,
                    "entry": { "file": entry.source, "source_hash": entry.hash,
                        "span": {"start_byte":entry.facet.start,"end_byte":entry.facet.end} },
                }));
            }
        }
    }
    Some(by_token)
}

fn written_strategy<'a>(
    authority: &TypeScriptAuthority,
    scope: Option<&WorkspaceScope>,
    revision: SourceRevision<'_>,
    entry: Entry<'a>,
) -> Option<(Token, &'static str, &'static str, &'a ExpressionFacet)> {
    let ExpressionValue::Object(fields) = &entry.facet.value else {
        return None;
    };
    let (field, expression) = fields
        .iter()
        .find(|(key, _)| matches!(key.as_str(), "useValue" | "useFactory"))?;
    let (strategy, kind) = if let Some(reference) = entry.reference(authority, expression) {
        if scope.is_some_and(|scope| {
            !reference
                .source
                .to_str()
                .is_some_and(|path| scope.admits(path))
        }) {
            return None;
        }
        match field.as_str() {
            "useValue" => ("useValue", "reference"),
            "useFactory" if reference.kind == "variable_declarator" => {
                ("useFactory", "variable_reference")
            }
            _ => return None,
        }
    } else if field == "useValue" && entry.literal(authority, expression).is_some() {
        ("useValue", "literal")
    } else {
        return None;
    };
    let registration = super::registration_entry(authority, revision, entry)?;
    Some((
        Token::from_entity(&registration)?,
        strategy,
        kind,
        expression,
    ))
}
