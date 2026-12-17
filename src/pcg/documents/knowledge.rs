//! First-class exact knowledge interface. Legacy whole-source operations stay separate.
pub(crate) use super::content::ROLES;
pub use super::knowledge_acquisition::ComponentReference as Reference;
pub(crate) use super::model::{KINDS, RELATIONS, STATUSES};
use super::{Session, knowledge_acquisition, knowledge_query, model, scan, store, validate};
use crate::pcg::{Error, Result, identity, require};
use rusqlite::TransactionBehavior;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Request {
    pub workspace_root: PathBuf,
    pub mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_nodes: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_edges: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub references: Option<Vec<Reference>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(default)]
    pub historical: bool,
}
impl Request {
    fn completeness_scope(&self) -> &'static str {
        match self.mode.as_str() {
            "search" => "discovery_over_all_declared_units",
            "get" if self.role.is_some() => {
                "requested_component_descriptors_with_required_qualification_references"
            }
            "get" => "complete_declared_knowledge_unit_structure",
            "related" => "requested_typed_incident_relationships_and_endpoint_metadata",
            "context" => "complete_declared_transitive_authority_graph",
            "source" => "complete_original_source_artifact",
            "acquire" => "requested_exact_components_with_required_qualifications",
            _ => unreachable!("validated operation"),
        }
    }
    fn validate(&self) -> Result<()> {
        require(
            self.mode == "source" || (self.revision.is_none() && !self.historical),
            "invalid_request",
        )?;
        require(
            !self.historical || self.revision.is_some(),
            "invalid_request",
        )?;
        require(
            ["search", "get", "related", "context", "source", "acquire"]
                .contains(&self.mode.as_str()),
            "invalid_request",
        )?;
        if self.mode == "acquire" {
            require(
                self.id.is_none() && self.references.as_ref().is_some_and(|r| !r.is_empty()),
                "invalid_request",
            )?;
        } else {
            require(self.references.is_none(), "invalid_request")?;
        }
        if ["search", "acquire"].contains(&self.mode.as_str()) {
            require(self.id.is_none(), "invalid_request")?;
        } else {
            identity::id(self.id.as_deref().ok_or(Error("invalid_request"))?)?;
        }
        for value in [
            &self.text,
            &self.track,
            &self.kind,
            &self.status,
            &self.role,
            &self.label,
            &self.edge_kind,
            &self.direction,
            &self.path,
        ]
        .into_iter()
        .flatten()
        {
            require(!value.trim().is_empty(), "invalid_request")?;
        }
        require(
            self.mode == "search"
                || (self.text.is_none()
                    && self.track.is_none()
                    && self.kind.is_none()
                    && self.status.is_none()),
            "invalid_request",
        )?;
        require(
            ["search", "get"].contains(&self.mode.as_str())
                || (self.role.is_none() && self.label.is_none()),
            "invalid_request",
        )?;
        require(
            self.label.is_none() || self.role.is_some(),
            "invalid_request",
        )?;
        require(
            self.mode == "related" || (self.edge_kind.is_none() && self.direction.is_none()),
            "invalid_request",
        )?;
        require(
            self.mode == "source" || (self.path.is_none() && self.source_sha256.is_none()),
            "invalid_request",
        )?;
        require(
            self.source_sha256.as_ref().is_none_or(|s| {
                s.len() == 64
                    && s.bytes()
                        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            }),
            "invalid_request",
        )?;
        require(
            self.mode == "context" || (self.max_nodes.is_none() && self.max_edges.is_none()),
            "invalid_request",
        )?;
        require(
            self.role
                .as_ref()
                .is_none_or(|r| super::content::ROLES.contains(&r.as_str())),
            "invalid_request",
        )?;
        require(
            self.edge_kind
                .as_ref()
                .is_none_or(|r| model::RELATIONS.contains(&r.as_str())),
            "invalid_request",
        )?;
        require(
            self.direction
                .as_ref()
                .is_none_or(|r| ["incoming", "outgoing", "both"].contains(&r.as_str())),
            "invalid_request",
        )?;
        require(
            self.kind
                .as_ref()
                .is_none_or(|r| model::KINDS.contains(&r.as_str())),
            "invalid_request",
        )?;
        require(
            self.status
                .as_ref()
                .is_none_or(|r| model::STATUSES.contains(&r.as_str())),
            "invalid_request",
        )
    }
}
#[cfg(feature = "angular")]
#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub(crate) struct ProtectedAuthority {
    generation: String,
    revision: String,
    source_sha256: String,
    #[serde(default)]
    controlling_revisions: std::collections::BTreeMap<String, String>,
    #[serde(skip)]
    registries: [String; 2],
    #[serde(skip)]
    controlling_sources: std::collections::BTreeMap<String, String>,
}

const PROTECTED_REGISTRIES: [&str; 2] = [
    super::membership::REGISTRY,
    super::governance_state::PROTECTED,
];

#[cfg(feature = "angular")]
impl ProtectedAuthority {
    #[cfg(feature = "csharp")]
    pub(crate) fn matches_contract_source(&self, source: &[u8]) -> bool {
        self.source_sha256 == identity::sha(source)
    }

    #[cfg(feature = "csharp")]
    pub(crate) fn same_contract(&self, other: &Self) -> bool {
        self.revision == other.revision
            && self.source_sha256 == other.source_sha256
            && self.controlling_revisions == other.controlling_revisions
    }

    #[cfg(feature = "csharp")]
    pub(crate) fn source_is_current(&self, workspace: &std::path::Path, contract: &str) -> bool {
        self.source_dependencies(workspace, contract)
            .is_some_and(|dependencies| {
                crate::layers::meta::semantic::SemanticDependency::all_current(&dependencies)
            })
    }

    pub(crate) fn source_dependencies(
        &self,
        workspace: &std::path::Path,
        contract: &str,
    ) -> Option<Vec<crate::layers::meta::semantic::SemanticDependency>> {
        std::iter::once((contract, &self.source_sha256))
            .chain(PROTECTED_REGISTRIES.into_iter().zip(&self.registries))
            .chain(
                self.controlling_sources
                    .iter()
                    .map(|(path, hash)| (path.as_str(), hash)),
            )
            .map(|(path, expected)| {
                let path = workspace.join(path);
                if !crate::pcg::trusted_catalog_input(&path, false) {
                    return None;
                }
                Some(crate::layers::meta::semantic::SemanticDependency {
                    file_path: path.to_str()?.to_owned(),
                    source_hash: Some(expected.clone()),
                })
            })
            .collect()
    }
}

impl Session {
    pub fn knowledge(&self, q: &Request) -> Result<Value> {
        self.knowledge_checked(q, None).map(|(payload, _)| payload)
    }

    /// Read an operative whole-source authority through the existing governed
    /// document checker and publication transaction.
    #[cfg(feature = "angular")]
    pub(crate) fn protected_authority(
        &self,
        workspace: &std::path::Path,
        id: &str,
        path: &str,
    ) -> Result<Option<ProtectedAuthority>> {
        let request = Request {
            workspace_root: workspace.to_owned(),
            mode: "context".into(),
            id: Some(id.into()),
            ..Request::default()
        };
        let (payload, registries) = self.knowledge_checked(&request, Some(path))?;
        let Some(registries) = registries else {
            return Ok(None);
        };
        if payload["result_state"].as_str() != Some("ready")
            || payload["catalog_current"].as_bool() != Some(true)
            || payload["complete"].as_bool() != Some(true)
        {
            return Ok(None);
        }
        Ok((|| {
            let units = payload["units"].as_array()?;
            let unit = units.iter().find(|unit| unit["id"].as_str() == Some(id))?;
            let controlling_revisions = units
                .iter()
                .filter(|unit| unit["id"].as_str() != Some(id))
                .map(|unit| {
                    Some((
                        unit["id"].as_str()?.to_owned(),
                        unit["revision"].as_str()?.to_owned(),
                    ))
                })
                .collect::<Option<_>>()?;
            let controlling_sources = units
                .iter()
                .filter(|unit| unit["id"].as_str() != Some(id))
                .map(|unit| {
                    Some((
                        unit["path"].as_str()?.to_owned(),
                        unit["source_sha256"].as_str()?.to_owned(),
                    ))
                })
                .collect::<Option<_>>()?;
            (unit["id"].as_str() == Some(id)
                && unit["path"].as_str() == Some(path)
                && unit["kind"].as_str() == Some("AUTHORITY")
                && unit["status"].as_str() == Some("IMPLEMENTED")
                && unit["scope"].as_str() == Some("authority"))
            .then_some(ProtectedAuthority {
                generation: payload["generation"].as_str()?.to_owned(),
                revision: unit["revision"].as_str()?.to_owned(),
                source_sha256: unit["source_sha256"].as_str()?.to_owned(),
                controlling_revisions,
                registries,
                controlling_sources,
            })
        })())
    }

    fn knowledge_checked(
        &self,
        q: &Request,
        protected_path: Option<&str>,
    ) -> Result<(Value, Option<[String; 2]>)> {
        q.validate()?;
        let trusted = self
            .trusted
            .as_ref()
            .map_err(|_| Error("document_profile_unavailable"))?;
        trusted.recheck()?;
        crate::pcg::security::no_links(&q.workspace_root, false)?;
        require(
            q.workspace_root
                .canonicalize()
                .map_err(|_| Error("scope_refused"))?
                == trusted.profile.workspace_root,
            "scope_refused",
        )?;
        let max_nodes = q.max_nodes.unwrap_or(trusted.profile.max_nodes);
        let max_edges = q.max_edges.unwrap_or(trusted.profile.max_edges);
        require(
            max_nodes > 0
                && max_nodes <= trusted.profile.max_nodes
                && max_edges > 0
                && max_edges <= trusted.profile.max_edges,
            "request_limits",
        )?;
        let mut phase_start = (protected_path.is_some()
            && tracing::enabled!(target: "clean_ctx::pcg::protected_lookup", tracing::Level::TRACE))
        .then(std::time::Instant::now);
        let mut record_phase = |phase: &str| {
            if let Some(started) = phase_start {
                let now = std::time::Instant::now();
                tracing::trace!(
                    target: "clean_ctx::pcg::protected_lookup",
                    authority = q.id.as_deref().unwrap_or_default(),
                    phase,
                    duration_ns = now.duration_since(started).as_nanos() as u64,
                    "Governed authority lookup phase"
                );
                phase_start = Some(now);
            }
        };
        let mut connection = store::open(trusted)?;
        let tx = store::sql(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        store::initialize(&tx, trusted)?;
        record_phase("open_transaction");
        let angular_lookup = protected_path
            == Some("docs/architecture/contracts/angular-class-role-catalog.md")
            && q.id.as_deref() == Some("AUTH.ANGULAR_CLASS_ROLE_CATALOG");
        let retained = if angular_lookup {
            self.protected_capture
                .lock()
                .ok()
                .and_then(|mut slot| slot.take())
        } else {
            None
        };
        let observed = retained
            .as_ref()
            .and_then(|capture| capture.reobserve(trusted).ok());
        if angular_lookup {
            tracing::trace!(
                target: "clean_ctx::pcg::protected_lookup",
                reused = observed.is_some(),
                "Angular protected document capture"
            );
        }
        let (mut capture, reusable) = match observed {
            Some(capture) => (capture, retained),
            None => {
                let capture = scan::scan(trusted)?;
                let reusable =
                    (angular_lookup && capture.diagnostics.is_empty()).then(|| capture.clone());
                (capture, reusable)
            }
        };
        capture
            .diagnostics
            .extend(validate::validate(&capture.nodes));
        capture
            .diagnostics
            .extend(store::missing(&tx, &capture.nodes)?);
        record_phase("scan_and_validate");
        let governance_started =
            tracing::enabled!(target: "clean_ctx::pcg::protected_lookup", tracing::Level::TRACE)
                .then_some(protected_path)
                .flatten()
                .map(|_| std::time::Instant::now());
        let governance = super::governance::prepare(&tx, trusted, &mut capture)?;
        if let Some(started) = governance_started {
            tracing::trace!(
                target: "clean_ctx::pcg::protected_lookup",
                duration_ns = started.elapsed().as_nanos() as u64,
                "Governed authority state prepared"
            );
        }
        let protected = protected_path.is_some_and(|path| {
            governance.as_ref().is_some_and(|governance| {
                governance.state["protected"]["components"]
                    .as_array()
                    .is_some_and(|components| {
                        components.iter().any(|component| {
                            let selection = &component["selection"];
                            selection["id"].as_str() == q.id.as_deref()
                                && selection["role"].as_str() == Some("statement")
                                && selection["selector"].as_str() == Some("whole")
                                && component["path"].as_str() == Some(path)
                        })
                    })
            })
        });
        super::admission::attach_authorities(&tx, &q.workspace_root, &mut capture.diagnostics)?;
        let valid = capture.diagnostics.is_empty();
        let generation = if valid {
            Some(store::publish_knowledge(
                &tx,
                trusted,
                &capture.nodes,
                governance.as_ref(),
            )?)
        } else {
            store::head(&tx)?
        };
        record_phase("governance_and_publication");
        let mut payload = json!({"contract":"pcg_knowledge_v1","version":2,"operation":q.mode,"workspaceRoot":q.workspace_root,
            "generation":generation,"result_state":if valid {"ready"}else{"blocked"},"catalog_current":valid,
            "complete":valid,"units":[],"relationships":[],"paths":[],"sources":[],"diagnostics":capture.diagnostics,
            "completeness_scope":q.completeness_scope(),"inferred_applicability":false,
            "authority_assurance":"source_attributed","verification_execution":"not_executed_by_parser",
            "freshness":"observed_boundaries_only","atomic_filesystem_snapshot":false,"continuous_currentness":false,
            "evidence_delivery":"exact_current_artifact_references_retrievable_by_source_operation",
            "token_budget_enforced":false,"content_acquired":false,"query_roots":q.id.iter().collect::<Vec<_>>()});
        if valid {
            let unrepresented: Vec<_> = capture
                .nodes
                .iter()
                .filter(|(_, n)| n.knowledge.is_none())
                .map(|(id, _)| id.clone())
                .collect();
            payload["catalog_coverage"] = json!({"identities":capture.nodes.len(),"represented":capture.nodes.len()-unrepresented.len(),"unrepresented":unrepresented});
            if q.mode == "search" && !unrepresented.is_empty() {
                payload["complete"] = false.into();
                payload["result_state"] = "incomplete".into();
                payload["diagnostics"] = json!([{"code":"E_KNOWLEDGE_UNDECLARED","message":"Discovery cannot claim completeness over unrepresented identities"}]);
            } else if q.mode == "acquire" {
                knowledge_acquisition::execute(
                    &tx,
                    generation.as_deref().ok_or(Error("document_database"))?,
                    q.references.as_deref().ok_or(Error("invalid_request"))?,
                    &mut payload,
                )?;
                payload["content_acquired"] = true.into();
            } else {
                knowledge_query::execute(
                    &tx,
                    generation.as_deref().ok_or(Error("document_database"))?,
                    q,
                    &capture,
                    max_nodes,
                    max_edges,
                    &mut payload,
                )?;
                payload["content_acquired"] = (q.mode == "source").into();
            }
        } else if q.mode == "source" && q.historical {
            super::knowledge_source::historical(&tx, q, &mut payload)?;
            payload["content_acquired"] = true.into();
        } else if q.mode == "acquire"
            && q.references
                .as_ref()
                .is_some_and(|refs| refs.iter().all(|reference| reference.historical))
        {
            if let Some(generation) = generation.as_deref() {
                knowledge_acquisition::execute(
                    &tx,
                    generation,
                    q.references.as_deref().ok_or(Error("invalid_request"))?,
                    &mut payload,
                )?;
                payload["freshness"] = "historical_snapshot".into();
                payload["content_acquired"] = true.into();
            }
        }
        for unit in payload["units"]
            .as_array_mut()
            .ok_or(Error("knowledge_corruption"))?
        {
            for field in ["source_request", "acquire_request"] {
                if let Some(reference) = unit.get_mut(field) {
                    reference["workspaceRoot"] = json!(q.workspace_root);
                }
            }
            let id = unit["id"].clone();
            let unit_revision = unit["revision"].clone();
            if let Some(source_request) = unit.get_mut("source_request") {
                source_request["revision"] = unit_revision.clone();
            }
            if let Some(components) = unit.get_mut("components").and_then(Value::as_array_mut) {
                for component in components {
                    component["source_request"] = json!({"workspaceRoot":q.workspace_root,"mode":"source","id":id,"revision":unit_revision,"path":component["path"],"sourceSha256":component["source_sha256"]});
                    let reference =
                        knowledge_acquisition::reference(&id, &unit_revision, component);
                    component["reference"] = reference.clone();
                    component["acquire_request"] = json!({"workspaceRoot":q.workspace_root,"mode":"acquire","references":[reference]});
                }
            }
            if let Some(evidence) = unit.get_mut("evidence").and_then(Value::as_array_mut) {
                for association in evidence {
                    association["source_request"]["workspaceRoot"] = json!(q.workspace_root);
                    association["source_request"]["revision"] = unit_revision.clone();
                }
            }
            if let Some(components) = unit.get("components").and_then(Value::as_array) {
                let references: Vec<_> = components
                    .iter()
                    .map(|component| component["reference"].clone())
                    .collect();
                unit["get_request"] =
                    json!({"workspaceRoot":q.workspace_root,"mode":"get","id":id});
                unit["acquire_request"] = json!({"workspaceRoot":q.workspace_root,"mode":"acquire","references":references});
            }
        }
        let registries = if protected && valid {
            let [membership, protection] = PROTECTED_REGISTRIES;
            Some([
                identity::sha(capture.source(membership)?),
                identity::sha(capture.source(protection)?),
            ])
        } else {
            None
        };
        record_phase("context_materialization");
        capture.completion(trusted)?;
        if protected && valid {
            capture.recheck_document_paths(trusted)?;
        }
        if valid {
            store::sql(tx.commit())?;
        }
        if valid
            && protected
            && let Some(reusable) = reusable
            && let Ok(mut slot) = self.protected_capture.lock()
        {
            *slot = Some(reusable);
        }
        record_phase("completion_and_commit");
        Ok((payload, registries))
    }
}
