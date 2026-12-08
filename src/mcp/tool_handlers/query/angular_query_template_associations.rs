//! Joins written query locators to the typed matches already admitted by the catalog.

use crate::dictionary::path::canonical_identity_key;
use crate::ir::typescript_resolution::TypeScriptAuthority;
use crate::layers::meta::{
    canonical_endpoint::{CanonicalDeclaration, CanonicalEndpoint},
    semantic::EntityRef,
};
use crate::workspace::scope::WorkspaceScope;
use serde_json::{Value, json};
use std::{collections::HashMap, path::PathBuf};

#[derive(Eq, Hash, PartialEq)]
struct Site {
    file: PathBuf,
    hash: String,
    name: String,
    start: u64,
    end: u64,
}

impl From<&CanonicalDeclaration> for Site {
    fn from(value: &CanonicalDeclaration) -> Self {
        Self {
            file: value.source.clone(),
            hash: value.source_hash.clone(),
            name: value.name.clone(),
            start: value.start as u64,
            end: value.end as u64,
        }
    }
}

impl Site {
    fn locator(locator: &Value) -> Option<Self> {
        (locator["kind"] == "declaration").then_some(())?;
        Some(Self {
            file: PathBuf::from(locator["file"].as_str()?),
            hash: locator["source_hash"].as_str()?.to_owned(),
            name: locator["name"].as_str()?.to_owned(),
            start: locator["declaration_span"]["start_byte"].as_u64()?,
            end: locator["declaration_span"]["end_byte"].as_u64()?,
        })
    }
}

#[derive(Default)]
pub(super) struct Catalog {
    owners: HashMap<Site, Option<usize>>,
    templates: Vec<Template>,
}

struct Template {
    identity: String,
    template_hash: String,
    inline_owner: Option<PathBuf>,
    source_hash: String,
    matches: HashMap<Site, Matches>,
}

struct Matches {
    declaration: CanonicalDeclaration,
    edges: Vec<usize>,
}

impl Catalog {
    pub(super) fn template(
        &mut self,
        owner: &CanonicalDeclaration,
        template: &EntityRef,
        source: &str,
        inline_source_hash: Option<&str>,
    ) -> usize {
        let slot = self.templates.len();
        self.owners
            .entry(owner.into())
            .and_modify(|entry| *entry = None)
            .or_insert(Some(slot));
        let template_hash = crate::cache::content_hash(source.as_bytes());
        self.templates.push(Template {
            identity: template.name.clone(),
            source_hash: inline_source_hash.map_or_else(|| template_hash.clone(), str::to_owned),
            inline_owner: inline_source_hash.map(|_| owner.source.clone()),
            template_hash,
            matches: HashMap::new(),
        });
        slot
    }

    pub(super) fn record(&mut self, template: usize, candidate: &EntityRef, edge: usize) {
        let Some(CanonicalEndpoint::Declaration { declaration, .. }) = &candidate.canonical else {
            return;
        };
        self.templates[template]
            .matches
            .entry(declaration.into())
            .or_insert_with(|| Matches {
                declaration: declaration.clone(),
                edges: Vec::new(),
            })
            .edges
            .push(edge);
    }

    pub(super) fn refine(
        &self,
        typed_edges: &[Value],
        authority: &TypeScriptAuthority,
        scope: Option<&WorkspaceScope>,
        queries: &mut [Value],
    ) {
        let mut physical_sources = HashMap::new();
        for query in queries
            .iter_mut()
            .filter(|edge| edge["relation"] == "HasViewQuery")
        {
            let Some(locator) = Site::locator(&query["evidence"]["locator"]) else {
                continue;
            };
            let Some(template) = self.querying_template(query, authority) else {
                continue;
            };
            let Some(matched) = template.matches.get(&locator) else {
                continue;
            };
            let Some(file) = physical_sources
                .entry(template.identity.as_str())
                .or_insert_with(|| template.current_file(scope))
                .as_ref()
            else {
                continue;
            };
            let declaration = &matched.declaration;
            query["evidence"]["template_occurrences"] = json!({
                "state": "observed",
                "exhaustive": false,
                "template": template.identity,
                "declaration": {
                    "name": declaration.name, "file": declaration.source,
                    "source_hash": declaration.source_hash, "kind": declaration.kind,
                    "span": {"start_byte": declaration.start, "end_byte": declaration.end},
                },
                "source": {
                    "file": file, "source_hash": template.source_hash,
                    "template_hash": template.template_hash, "span_basis": "template",
                },
                "occurrences": matched.edges.iter().map(|index| {
                    &typed_edges[*index]["evidence"]["template_occurrence"]
                }).collect::<Vec<_>>(),
            });
        }
    }

    fn querying_template(
        &self,
        query: &Value,
        authority: &TypeScriptAuthority,
    ) -> Option<&Template> {
        let evidence = &query["evidence"];
        let span = evidence
            .pointer("/inheritance/owner/span")
            .unwrap_or(&evidence["owner_span"]);
        let owner = Site {
            file: authority.source.clone(),
            hash: authority.source_hash.clone(),
            name: query["subject"]["name"].as_str()?.to_owned(),
            start: span["start_byte"].as_u64()?,
            end: span["end_byte"].as_u64()?,
        };
        let slot = (*self.owners.get(&owner)?)?;
        self.templates.get(slot)
    }
}

impl Template {
    fn current_file(&self, scope: Option<&WorkspaceScope>) -> Option<PathBuf> {
        if let Some(inline) = &self.inline_owner {
            // The exact owner key was matched against a freshly hashed TS snapshot.
            return Some(inline.clone());
        }
        let file = std::fs::canonicalize(&self.identity).ok()?;
        let key = canonical_identity_key(file.to_str()?);
        if !scope?.admits(&key) {
            return None;
        }
        // The selector catalog may have reused an mtime/size cache entry.
        // Require the external bytes used for this association to match disk.
        let current = std::fs::read(&file).ok()?;
        (crate::cache::content_hash(&current) == self.source_hash).then_some(file)
    }
}
