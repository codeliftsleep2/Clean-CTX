//! Ephemeral Angular Template selector relationships.
//!
//! This request-local catalog reads current Template sources and current
//! Component declarations. Nothing here is stored in WorkspaceIndex.

use crate::angular_meta::template_occurrences::SourceSpan;
use crate::compression::Fidelity;
use crate::layers::meta::semantic::{EntityRef, SemanticRelation};
use crate::mcp::McpState;
use crate::workspace::index::WorkspaceIndex;
use crate::workspace::scope::WorkspaceScope;
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[cfg(feature = "angular")]
#[path = "angular_query_template_associations.rs"]
mod associations;
#[cfg(feature = "angular")]
#[path = "angular_template_bindings.rs"]
mod bindings;

pub(super) struct Catalog {
    edges: Vec<Value>,
    diagnostics: Vec<Value>,
    sources: Vec<TemplateSourceStatus>,
    #[cfg(feature = "angular")]
    associations: associations::Catalog,
}

struct TemplateSourceStatus {
    component: EntityRef,
    template: EntityRef,
    available: bool,
}

pub(super) struct SelectorMatch<'a> {
    pub(super) selector: &'a str,
    pub(super) span: SourceSpan,
    pub(super) candidates: &'a [EntityRef],
    pub(super) uncertain: bool,
}

impl Catalog {
    pub(super) fn build(
        state: &McpState,
        index: &WorkspaceIndex,
        scope: Option<&WorkspaceScope>,
        discovery_complete: bool,
    ) -> Self {
        #[cfg(test)]
        super::work_metrics::record_angular_catalog_build();
        let mut component_keys = BTreeSet::new();
        for keys in index.file_map().values() {
            for key in keys {
                if key.0 == "angular" && key.1 == "Component" {
                    component_keys.insert(key.clone());
                }
            }
        }

        let mut edges = Vec::new();
        let mut diagnostics = Vec::new();
        let mut sources = Vec::new();
        let mut seen_links = BTreeSet::new();
        #[cfg(feature = "angular")]
        let mut associations = associations::Catalog::default();
        #[cfg(feature = "angular")]
        let mut binding_evidence = bindings::Cache::default();
        #[cfg(feature = "angular")]
        let mut visibility_evidence = Default::default();
        for (_, _, component_name) in component_keys {
            #[cfg(test)]
            super::work_metrics::record_angular_component_considered();
            let links = match scope {
                Some(scope) => index.forward_edges_by_identity_in_scope(
                    "angular",
                    "Component",
                    &component_name,
                    scope,
                ),
                None => index.forward_edges_by_identity("angular", "Component", &component_name),
            };
            for link in links
                .into_iter()
                .filter(|edge| edge.relation == SemanticRelation::HasTemplate)
            {
                let link_key = (
                    link.subject.name.clone(),
                    link.subject.file.clone(),
                    link.object.name.clone(),
                );
                if !seen_links.insert(link_key) {
                    continue;
                }
                let Some((source, inline_source_hash)) = template_source(state, link) else {
                    sources.push(TemplateSourceStatus {
                        component: link.subject.clone(),
                        template: link.object.clone(),
                        available: false,
                    });
                    diagnostics.push(json!({
                        "code": "linked_template_missing",
                        "component": link.subject.clone(),
                        "template": link.object.clone(),
                    }));
                    continue;
                };
                #[cfg(test)]
                super::work_metrics::record_angular_template_processed(
                    link.object.name.starts_with("inline:"),
                );
                let ordered = crate::angular_meta::template_ordered::extract(&source);
                let available = ordered.is_supported();
                let selectors = ordered.selector_occurrences();
                #[cfg(feature = "angular")]
                let visibility = if available
                    && (!selectors.is_empty() || !ordered.pipe_occurrences().is_empty())
                {
                    super::angular_visibility::for_owner(
                        index,
                        &link.subject,
                        scope,
                        inline_source_hash.as_deref(),
                        &mut visibility_evidence,
                    )
                    .unwrap_or_default()
                } else {
                    Default::default()
                };
                #[cfg(not(feature = "angular"))]
                let visibility = {
                    let _ = inline_source_hash;
                    UnavailableVisibility
                };
                let visibility_complete = visibility.complete();
                let mut source_complete =
                    available && (selectors.is_empty() || visibility_complete);
                if !available {
                    sources.push(TemplateSourceStatus {
                        component: link.subject.clone(),
                        template: link.object.clone(),
                        available: false,
                    });
                    diagnostics.push(json!({
                        "code": "template_parse_unsupported",
                        "component": link.subject.clone(),
                        "template": link.object.clone(),
                    }));
                    continue;
                }
                #[cfg(feature = "angular")]
                let association_source = visibility.owner.as_ref().map(|owner| {
                    associations.template(
                        owner,
                        &link.object,
                        &source,
                        inline_source_hash.as_deref(),
                    )
                });
                #[cfg(feature = "angular")]
                let mut checked_source = None;
                #[cfg(feature = "angular")]
                if !ordered.pipe_occurrences().is_empty() {
                    let pipe_source = checked_source.get_or_insert_with(|| {
                        current_template_source(link, &source, inline_source_hash.as_deref(), scope)
                    });
                    for (ordinal, occurrence) in ordered.pipe_occurrences().iter().enumerate() {
                        let candidates = visibility.pipes(&occurrence.name);
                        if let ([candidate], Some(source), Some(owner)) =
                            (candidates, pipe_source.as_ref(), visibility.owner.as_ref())
                            && visibility.pipes_complete
                        {
                            edges.push(json!({
                                "relation": "UsesPipe", "subject": link.subject, "object": candidate,
                                "layer": "angular", "occurrence": ordinal,
                                "evidence": {
                                    "template": link.object, "owner_declaration": owner,
                                    "pipe_occurrence": occurrence, "source": source,
                                    "declaration": candidate.canonical,
                                },
                            }));
                        } else {
                            source_complete = false;
                            diagnostics.push(json!({
                                "code": if candidates.len() > 1 { "pipe_ambiguous" } else { "pipe_unresolved" },
                                "component": link.subject, "template": link.object,
                                "pipe_occurrence": occurrence, "candidates": candidates,
                            }));
                        }
                    }
                }
                let mut ordinal = 0;
                for element in selectors {
                    let matches = visibility.matches(element);
                    let (components, uncertain_component) = component_matches(&matches);
                    for matched in matches {
                        let selector = matched.selector;
                        let component_candidate = matched
                            .candidates
                            .iter()
                            .any(|candidate| candidate.entity_type == "Component");
                        let visibility_complete =
                            visibility_complete && !element.non_bindable && !matched.uncertain;
                        let component_incomplete = component_candidate && uncertain_component;
                        source_complete &= visibility_complete && !component_incomplete;
                        let candidates = if element.non_bindable {
                            &[]
                        } else {
                            matched.candidates
                        };
                        let status = if component_candidate
                            && !element.non_bindable
                            && !matched.uncertain
                            && components.len() > 1
                        {
                            "ambiguous"
                        } else if !visibility_complete || component_incomplete {
                            "incomplete"
                        } else {
                            match candidates.len() {
                                0 => "unresolved",
                                1 => "unique",
                                _ => "multiple",
                            }
                        };
                        let visibility_status = if !visibility_complete || component_incomplete {
                            "unresolved"
                        } else if candidates.is_empty() {
                            "excluded"
                        } else {
                            "established"
                        };
                        if matches!(status, "unresolved" | "ambiguous" | "incomplete") {
                            let code = match status {
                                "unresolved" => "selector_unresolved",
                                "ambiguous" => "selector_ambiguous",
                                _ => "template_visibility_unresolved",
                            };
                            diagnostics.push(json!({
                                "code": code,
                                "component": link.subject.clone(),
                                "template": link.object.clone(),
                                "selector": selector,
                                "occurrence": ordinal,
                                "candidates": if status == "ambiguous" { json!(components) } else { json!(candidates) },
                            }));
                        }
                        let evidence = json!({
                            "template_occurrence": {
                                "written_selector": selector,
                                "span": matched.span,
                                "control_ancestry": element.control_ancestry,
                            },
                            "resolution": {
                                "status": status,
                                "discovery_complete": discovery_complete,
                                "candidates": candidates,
                                "visibility": visibility_status,
                                "owner": link.subject.clone(),
                            }
                        });
                        edges.push(json!({
                            "relation": "UsesSelector",
                            "subject": link.object.clone(),
                            "object": EntityRef::new(
                                "angular",
                                "SelectorRef",
                                selector,
                            ),
                            "layer": "angular",
                            "occurrence": ordinal,
                            "evidence": evidence.clone(),
                        }));
                        for candidate in candidates {
                            let relation =
                                if visibility_complete && candidate.entity_type == "Directive" {
                                    "UsesDirective"
                                } else if visibility_complete
                                    && candidate.entity_type == "Component"
                                    && components.len() == 1
                                    && !component_incomplete
                                {
                                    "UsesComponent"
                                } else {
                                    continue;
                                };
                            #[cfg(feature = "angular")]
                            if let Some(source) = association_source {
                                associations.record(source, candidate, edges.len(), element);
                            }
                            let typed_edge = json!({
                                "relation": relation,
                                "subject": link.subject.clone(),
                                "object": candidate,
                                "layer": "angular",
                                "occurrence": ordinal,
                                "evidence": evidence,
                            });
                            #[cfg(feature = "angular")]
                            let typed_edge = {
                                let mut typed_edge = typed_edge;
                                if let Some(facts) = &element.element
                                    && (!facts.bindings.is_empty()
                                        || (relation == "UsesComponent"
                                            && !facts.references.is_empty()))
                                    && let Some(template_source) = checked_source
                                        .get_or_insert_with(|| {
                                            current_template_source(
                                                link,
                                                &source,
                                                inline_source_hash.as_deref(),
                                                scope,
                                            )
                                        })
                                        .as_ref()
                                {
                                    bindings::attach(
                                        index,
                                        candidate,
                                        scope,
                                        (&facts.bindings, template_source),
                                        &mut binding_evidence,
                                        &mut typed_edge["evidence"],
                                    );
                                    if relation == "UsesComponent" && !facts.references.is_empty() {
                                        typed_edge["evidence"]["written_element_references"] = json!({
                                            "source": template_source,
                                            "occurrences": facts.references.iter().map(|(name, span)| {
                                                json!({"name":name, "span":span})
                                            }).collect::<Vec<_>>(),
                                        });
                                    }
                                }
                                typed_edge
                            };
                            edges.push(typed_edge);
                        }
                        ordinal += 1;
                    }
                }
                sources.push(TemplateSourceStatus {
                    component: link.subject.clone(),
                    template: link.object.clone(),
                    available: source_complete,
                });
            }
        }
        Self {
            edges,
            diagnostics,
            sources,
            #[cfg(feature = "angular")]
            associations,
        }
    }

    #[cfg(feature = "angular")]
    pub(super) fn associate_queries(
        &self,
        authority: &crate::ir::typescript_resolution::TypeScriptAuthority,
        scope: Option<&WorkspaceScope>,
        queries: &mut [Value],
    ) {
        self.associations
            .refine(&self.edges, authority, scope, queries);
    }

    pub(super) fn diagnostics(&self, domain: &str, entity_type: &str, name: &str) -> Vec<Value> {
        if domain != "angular" {
            return Vec::new();
        }
        let field = match entity_type {
            "Component" => "component",
            "Template" => "template",
            "SelectorRef" => "selector",
            _ => return Vec::new(),
        };
        self.diagnostics
            .iter()
            .filter(|diagnostic| {
                if field == "selector" {
                    diagnostic[field] == name
                } else {
                    identity_matches(&diagnostic[field], domain, entity_type, name)
                }
            })
            .cloned()
            .collect()
    }

    pub(super) fn source_complete(
        &self,
        domain: &str,
        entity_type: &str,
        name: &str,
        discovery_complete: bool,
    ) -> bool {
        if !discovery_complete || domain != "angular" {
            return false;
        }
        let matching: Vec<_> = self
            .sources
            .iter()
            .filter(|source| match entity_type {
                "Component" => identity_ref_matches(&source.component, domain, entity_type, name),
                "Template" => identity_ref_matches(&source.template, domain, entity_type, name),
                _ => false,
            })
            .collect();
        !matching.is_empty() && matching.iter().all(|source| source.available)
    }

    pub(super) fn selectors(&self) -> BTreeSet<String> {
        self.edges
            .iter()
            .filter(|edge| edge["relation"] == "UsesSelector")
            .filter_map(|edge| edge["object"]["name"].as_str().map(str::to_string))
            .collect()
    }

    pub(super) fn forward(&self, domain: &str, entity_type: &str, name: &str) -> Vec<Value> {
        self.edges
            .iter()
            .filter(|edge| identity_matches(&edge["subject"], domain, entity_type, name))
            .cloned()
            .collect()
    }

    pub(super) fn reverse(&self, domain: &str, entity_type: &str, name: &str) -> Vec<Value> {
        self.edges
            .iter()
            .filter(|edge| identity_matches(&edge["object"], domain, entity_type, name))
            .cloned()
            .collect()
    }
}

fn component_matches<'a>(matches: &[SelectorMatch<'a>]) -> (Vec<&'a EntityRef>, bool) {
    let mut components = Vec::new();
    let mut uncertain = false;
    for matched in matches {
        let candidates = matched
            .candidates
            .iter()
            .filter(|candidate| candidate.entity_type == "Component");
        if matched.uncertain {
            uncertain |= candidates.count() > 0;
        } else {
            components.extend(candidates);
        }
    }
    (components, uncertain)
}

fn identity_matches(entity: &Value, domain: &str, entity_type: &str, name: &str) -> bool {
    entity["domain"] == domain && entity["entity_type"] == entity_type && entity["name"] == name
}

fn identity_ref_matches(entity: &EntityRef, domain: &str, entity_type: &str, name: &str) -> bool {
    entity.domain == domain && entity.entity_type == entity_type && entity.name == name
}

#[cfg(not(feature = "angular"))]
struct UnavailableVisibility;

#[cfg(not(feature = "angular"))]
impl UnavailableVisibility {
    fn complete(&self) -> bool {
        false
    }
    fn matches<'a>(
        &self,
        _: &'a crate::angular_meta::template_occurrences::SelectorOccurrence,
    ) -> Vec<SelectorMatch<'a>> {
        Vec::new()
    }
}

fn template_source(
    state: &McpState,
    link: &crate::layers::meta::semantic::SemanticEdge,
) -> Option<(String, Option<String>)> {
    if link.object.name.starts_with("inline:") {
        let declaring_file = link.subject.file.as_deref()?;
        let source = state.read_source(declaring_file).ok()?;
        let template = inline_template(&source, &link.subject.name)?;
        Some((
            template,
            Some(crate::cache::content_hash(source.as_bytes())),
        ))
    } else {
        state
            .read_source(&link.object.name)
            .ok()
            .map(|source| (source.to_string(), None))
    }
}

#[cfg(feature = "angular")]
fn current_template_source(
    link: &crate::layers::meta::semantic::SemanticEdge,
    template: &str,
    inline_source_hash: Option<&str>,
    scope: Option<&WorkspaceScope>,
) -> Option<Value> {
    let template_hash = crate::cache::content_hash(template.as_bytes());
    let (path, expected) = if let Some(hash) = inline_source_hash {
        (link.subject.file.as_deref()?, hash)
    } else {
        (link.object.name.as_str(), template_hash.as_str())
    };
    let file = std::fs::canonicalize(path).ok()?;
    let key = crate::dictionary::path::canonical_identity_key(file.to_str()?);
    if !scope?.admits(&key) {
        return None;
    }
    let current = std::fs::read(&file).ok()?;
    if crate::cache::content_hash(&current) != expected {
        return None;
    }
    Some(
        json!({"file": file, "source_hash": expected, "template_hash": template_hash, "span_basis":"template"}),
    )
}

fn inline_template(source: &str, component_name: &str) -> Option<String> {
    let captures = crate::compression::capture_pipeline::run_registered_capture_pipeline_nodes(
        crate::compression::capture_pipeline::RegisteredQuery::TypeScript,
        source,
        Fidelity::Low,
        |_, raw, _| Some(raw.to_string()),
    )
    .ok()?;
    captures
        .iter()
        .filter(|capture| capture.name == "class.root")
        .find_map(|capture| {
            let entry = capture.to_entry();
            let raw_class = crate::meta_util::class_source_from_capture(source, &entry);
            let (name, kind, _, _, _) =
                crate::angular_meta::decorators::extract_graph_entries(raw_class)?;
            if name != component_name
                || kind != crate::angular_meta::decorators::ClassKind::Component
            {
                return None;
            }
            crate::angular_meta::decorators::extract_decorators(raw_class, Fidelity::Low)?
                .inline_template
        })
}
