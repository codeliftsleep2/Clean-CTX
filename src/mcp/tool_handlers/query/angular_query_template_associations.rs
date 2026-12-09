//! Joins written query locators to the typed matches already admitted by the catalog.

use crate::angular_meta::template_occurrences::{SelectorOccurrence, SourceSpan};
use crate::dictionary::path::canonical_identity_key;
use crate::ir::typescript_resolution::TypeScriptAuthority;
use crate::layers::meta::{
    canonical_endpoint::{CanonicalDeclaration, CanonicalEndpoint},
    semantic::EntityRef,
};
use crate::workspace::scope::WorkspaceScope;
use serde_json::{Value, json};
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone, Eq, Hash, PartialEq)]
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
    projected: HashMap<(Site, ContentLocator), Vec<Projected>>,
}

#[derive(Eq, Hash, PartialEq)]
enum ContentLocator {
    Declaration(Site),
    Reference(String),
}

struct Projected {
    template: usize,
    receiver: usize,
    child: usize,
    receiver_declaration: CanonicalDeclaration,
    declaration: CanonicalDeclaration,
    reference: Option<SourceSpan>,
}

struct Template {
    identity: String,
    owner: CanonicalDeclaration,
    template_hash: String,
    inline_owner: Option<PathBuf>,
    source_hash: String,
    matches: HashMap<Site, Matches>,
    receivers: HashMap<usize, (CanonicalDeclaration, usize)>,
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
            owner: owner.clone(),
            source_hash: inline_source_hash.map_or_else(|| template_hash.clone(), str::to_owned),
            inline_owner: inline_source_hash.map(|_| owner.source.clone()),
            template_hash,
            matches: HashMap::new(),
            receivers: HashMap::new(),
        });
        slot
    }

    pub(super) fn record(
        &mut self,
        template: usize,
        candidate: &EntityRef,
        edge: usize,
        element: &SelectorOccurrence,
    ) {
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
        if !element.control_ancestry.is_empty() {
            return;
        }
        let template_entry = &mut self.templates[template];
        let site = Site::from(declaration);
        if let Some((receiver, parent_edge)) = element
            .parent_element_start
            .and_then(|parent| template_entry.receivers.get(&parent))
        {
            let projected = |reference| Projected {
                template,
                receiver: *parent_edge,
                child: edge,
                receiver_declaration: receiver.clone(),
                declaration: declaration.clone(),
                reference,
            };
            self.projected
                .entry((Site::from(receiver), ContentLocator::Declaration(site)))
                .or_default()
                .push(projected(None));
            if candidate.entity_type == "Component"
                && let Some(facts) = &element.element
            {
                for (name, span) in &facts.references {
                    self.projected
                        .entry((
                            Site::from(receiver),
                            ContentLocator::Reference(name.clone()),
                        ))
                        .or_default()
                        .push(projected(Some(*span)));
                }
            }
        }
        if candidate.entity_type == "Component" {
            template_entry
                .receivers
                .insert(element.span.start_byte, (declaration.clone(), edge));
        }
    }

    pub(super) fn refine(
        &self,
        typed_edges: &[Value],
        authority: &TypeScriptAuthority,
        scope: Option<&WorkspaceScope>,
        queries: &mut [Value],
    ) {
        let mut physical_sources = HashMap::new();
        for query in queries.iter_mut() {
            let relation = query["relation"].as_str().unwrap_or_default();
            if !matches!(relation, "HasViewQuery" | "HasContentQuery") {
                continue;
            }
            let raw_locator = &query["evidence"]["locator"];
            let Some(owner) = Self::querying_owner(query, authority) else {
                continue;
            };
            if relation == "HasContentQuery" {
                let locator = if raw_locator["kind"] == "template_reference_name" {
                    raw_locator["name"]
                        .as_str()
                        .map(|name| ContentLocator::Reference(name.to_owned()))
                } else {
                    Site::locator(raw_locator).map(ContentLocator::Declaration)
                };
                let Some(locator) = locator else { continue };
                let Some(matches) = self.projected.get(&(owner, locator)) else {
                    continue;
                };
                let occurrences: Vec<_> = matches.iter().filter_map(|matched| {
                    let template = &self.templates[matched.template];
                    if self.owners.get(&Site::from(&template.owner)).copied().flatten() != Some(matched.template) {
                        return None;
                    }
                    let file = physical_sources.entry(matched.template)
                        .or_insert_with(|| template.current_file(scope)).as_ref()?;
                    Some(json!({
                        "template": template.identity,
                        "source": template.source_evidence(file),
                        "template_owner": template.owner,
                        "receiver": typed_edges[matched.receiver]["evidence"]["template_occurrence"],
                        "receiver_declaration": matched.receiver_declaration,
                        "occurrence": typed_edges[matched.child]["evidence"]["template_occurrence"],
                        "declaration": matched.declaration,
                        "reference_span": matched.reference,
                    }))
                }).collect();
                if !occurrences.is_empty() {
                    query["evidence"]["written_content_occurrences"] =
                        json!({"state":"observed","exhaustive":false,"occurrences":occurrences});
                }
                continue;
            }
            let Some(locator) = Site::locator(raw_locator) else {
                continue;
            };
            let Some(slot) = self.owners.get(&owner).copied().flatten() else {
                continue;
            };
            let template = &self.templates[slot];
            let Some(matched) = template.matches.get(&locator) else {
                continue;
            };
            let Some(file) = physical_sources
                .entry(slot)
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

    fn querying_owner(query: &Value, authority: &TypeScriptAuthority) -> Option<Site> {
        let evidence = &query["evidence"];
        let span = evidence
            .pointer("/inheritance/owner/span")
            .unwrap_or(&evidence["owner_span"]);
        Some(Site {
            file: authority.source.clone(),
            hash: authority.source_hash.clone(),
            name: query["subject"]["name"].as_str()?.to_owned(),
            start: span["start_byte"].as_u64()?,
            end: span["end_byte"].as_u64()?,
        })
    }
}

impl Template {
    fn source_evidence(&self, file: &std::path::Path) -> Value {
        json!({"file":file,"source_hash":self.source_hash,"template_hash":self.template_hash,"span_basis":"template"})
    }

    fn current_file(&self, scope: Option<&WorkspaceScope>) -> Option<PathBuf> {
        let file = if let Some(inline) = &self.inline_owner {
            inline.clone()
        } else {
            std::fs::canonicalize(&self.identity).ok()?
        };
        let key = canonical_identity_key(file.to_str()?);
        if (self.inline_owner.is_none() && scope.is_none())
            || scope.is_some_and(|scope| !scope.admits(&key))
        {
            return None;
        }
        // The selector catalog may have reused an mtime/size cache entry.
        // Require the external bytes used for this association to match disk.
        let current = std::fs::read(&file).ok()?;
        (crate::cache::content_hash(&current) == self.source_hash).then_some(file)
    }
}
