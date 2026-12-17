//! Endpoint catalog comparison against compiler evidence.
use super::{CapturedReference, Evidence};
use crate::layers::meta::http::{EndpointRecipeTarget, Method};
use crate::semantic_intelligence::{
    Refusal,
    catalog::{Output, Plan, Resolved, receipt::CatalogClaimReceipt},
};

const CONTRACT: &str = "docs/architecture/contracts/http-durable-relationships.md";
const MVC_AUTHORITY_SOURCE: &[u8] =
    include_bytes!("../../../docs/architecture/contracts/http-durable-relationships.md");

pub(crate) fn mvc_action_plan_identity(
    owner: &str,
) -> Option<crate::mcp::compatibility::identity::MvcActionPlanIdentity> {
    use crate::mcp::compatibility::identity::MvcActionPlanIdentity;

    let reader = super::reader()?;
    if !reader.mvc_action_enrolled(owner) {
        return None;
    }
    let admitted = reader.pin(owner).and_then(|shadow| {
        shadow
            .mvc_actions
            .as_ref()
            .map(|actions| actions.plan_digest)
    });
    Some(admitted.map_or(
        MvcActionPlanIdentity::Withheld,
        MvcActionPlanIdentity::Admitted,
    ))
}

struct PreparedMvcActions {
    shadow: std::sync::Arc<super::Shadow>,
    authority: crate::pcg::documents::knowledge::ProtectedAuthority,
    dependencies: Vec<crate::layers::meta::semantic::SemanticDependency>,
    snapshot: MvcActionSnapshot,
    dispatch_absences: usize,
    unproved_attributes: usize,
}

impl PreparedMvcActions {
    fn with_current<R>(
        &self,
        state: &crate::mcp::McpState,
        owner: &str,
        consume: impl FnOnce(
            &MvcActionSnapshot,
            &[crate::layers::meta::semantic::SemanticDependency],
        ) -> R,
    ) -> Option<R> {
        use crate::layers::meta::semantic::SemanticDependency;

        let enrollment = &self.shadow.mvc_actions.as_ref()?.enrollment;
        let project = self
            .shadow
            .evaluated_references
            .as_ref()?
            .evaluated
            .project_sources(&enrollment.project, owner)?;
        super::reader()?.with_current(&self.shadow, |ticket_current| {
            let protected = self
                .authority
                .source_dependencies(&self.shadow.workspace, CONTRACT)?;
            let membership_current =
                crate::mcp::tool_handlers::hydration::csharp_project_membership_is_current(
                    state,
                    project.project.parent()?,
                    project.sources,
                );
            let mut dependencies = self.dependencies.clone();
            dependencies.extend(protected);
            dependencies.sort_unstable_by(|left, right| {
                (&left.file_path, &left.source_hash).cmp(&(&right.file_path, &right.source_hash))
            });
            dependencies.dedup();
            (membership_current
                && SemanticDependency::all_current(&dependencies)
                && ticket_current())
            .then(|| consume(&self.snapshot, &dependencies))
        })?
    }
}

fn prepare_mvc_actions(
    state: &crate::mcp::McpState,
    artifact: &crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact,
    classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
) -> Option<PreparedMvcActions> {
    use crate::dotnet_meta::semantic::{aspnet_http, is_resolved_aspnet_controller};
    use crate::layers::meta::semantic::SemanticDependency;
    use std::collections::{BTreeMap, HashMap};

    let reader = super::reader()?;
    let owner = artifact.canonical_owner();
    if !reader.mvc_action_enrolled(owner) {
        return None;
    }
    let shadow = reader.pin(owner)?;
    let admitted = shadow.mvc_actions.as_ref()?;
    let enrollment = &admitted.enrollment;
    let action_plan_digest = admitted.plan_digest;
    let references = shadow.evaluated_references.as_ref()?;
    let project = references
        .evaluated
        .project_sources(&enrollment.project, owner)?;
    if project.sources.len() > state.config.resource_limits.max_workspace_files {
        return None;
    }
    let mut verified = HashMap::new();
    let mut compilation_current = None;
    let symbols = references.symbols.as_ref()?;
    if !symbols.compilation_current(
        symbols.compilation_identity()?,
        project.sources,
        references.inputs.iter(),
        &mut verified,
        &mut compilation_current,
    ) {
        return None;
    }
    let authority = state
        .pcg
        .documents
        .as_ref()?
        .protected_authority(
            &shadow.workspace,
            "AUTH.HTTP_DURABLE_RELATIONSHIPS",
            CONTRACT,
        )
        .ok()??;
    if !authority.matches_contract_source(MVC_AUTHORITY_SOURCE) {
        return None;
    }
    let mut actions = BTreeMap::<_, MvcActionClaim>::new();
    let mut dispatch_absences = 0;
    let mut unproved_attributes = 0;
    for class in classes
        .iter()
        .filter(|class| is_resolved_aspnet_controller(class))
    {
        for method in class.methods.iter().filter(|method| method.file == owner) {
            let mut attributes =
                aspnet_http::action_attributes(method.span, owner, &method.attributes).peekable();
            if attributes.peek().is_none() {
                continue;
            }
            let action = aspnet_http::canonical_action(
                owner,
                artifact.source_hash(),
                method.span,
                &method.name,
            );
            for attribute in attributes {
                let proof = match references.qualify_action_method(
                    &shadow.active.plan,
                    ActionProofMode::Ordinary(enrollment.domain_revision),
                    (&action, attribute.span, None),
                    project.sources,
                    &mut verified,
                    &mut compilation_current,
                ) {
                    Ok(Some(proof)) => proof,
                    Ok(None) => {
                        dispatch_absences += 1;
                        continue;
                    }
                    Err(_) => {
                        unproved_attributes += 1;
                        continue;
                    }
                };
                let claim = actions
                    .entry((action.start, action.end))
                    .or_insert_with(|| MvcActionClaim {
                        controller: class.owner.clone(),
                        declaration: action.clone(),
                        evidence: Vec::new(),
                    });
                if claim.controller != class.owner || claim.declaration != action {
                    return None;
                }
                claim.evidence.push(ClrActionEvidence::capture(&proof));
            }
        }
    }
    let mut dependencies = reader.activation_dependencies(&shadow)?;
    dependencies.extend(
        verified
            .into_iter()
            .map(|(path, source_hash)| SemanticDependency {
                file_path: path.to_owned(),
                source_hash,
            }),
    );
    Some(PreparedMvcActions {
        shadow,
        authority,
        dependencies,
        snapshot: MvcActionSnapshot {
            plan_digest: action_plan_digest,
            claims: actions.into_values().collect(),
        },
        dispatch_absences,
        unproved_attributes,
    })
}

pub(crate) fn reprove_mvc_actions(
    state: &crate::mcp::McpState,
    artifact: &crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact,
    classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
    historical: &MvcActionSnapshot,
) -> Option<Vec<crate::layers::meta::semantic::SemanticDependency>> {
    let prepared = prepare_mvc_actions(state, artifact, classes)?;
    if &prepared.snapshot != historical {
        return None;
    }
    prepared.with_current(state, artifact.canonical_owner(), |_, dependencies| {
        dependencies.to_vec()
    })
}

type MvcGeneration = (
    Vec<crate::layers::meta::semantic::SemanticEdge>,
    Option<MvcActionSnapshot>,
);

pub(crate) fn project_mvc_generation(
    state: &crate::mcp::McpState,
    artifact: &crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact,
    declarations: &[crate::ir::csharp_exact_calls::Declaration],
    classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
    dependencies: &mut Vec<crate::layers::meta::semantic::SemanticDependency>,
    fidelity: crate::compression::Fidelity,
) -> Result<MvcGeneration, String> {
    use crate::layers::meta::semantic::SemanticRelation;
    use std::collections::BTreeSet;

    let owner = artifact.canonical_owner();
    if !super::reader().is_some_and(|reader| reader.mvc_action_enrolled(owner)) {
        return artifact
            .project_csharp_generation_semantics_for_fidelity(declarations, classes, fidelity)
            .map(|edges| (edges, None));
    }
    let prepared = (fidelity != crate::compression::Fidelity::Low)
        .then(|| prepare_mvc_actions(state, artifact, classes))
        .flatten();
    let spans = prepared
        .as_ref()
        .map(|prepared| prepared.snapshot.action_spans())
        .unwrap_or_default();
    let projected = artifact.project_csharp_generation_with_actions(
        declarations,
        classes,
        fidelity,
        Some(&spans),
    )?;
    let Some(prepared) = prepared else {
        return Ok((projected, None));
    };
    if !prepared
        .snapshot
        .matches_projection(artifact.source_hash(), &projected)
    {
        return Err("Enrolled MVC claims disagree with their projection".into());
    }
    let embedded = tracing::enabled!(target: "clean_ctx::semantic_http", tracing::Level::TRACE)
        .then(|| {
            crate::dotnet_meta::semantic::project_resolved_aspnet_edges(
                classes,
                owner,
                artifact.source_snapshot(),
                fidelity,
            )
        });
    prepared
        .with_current(state, owner, |snapshot, checked_dependencies| {
            if let Some(embedded) = &embedded {
                let installed: BTreeSet<_> = projected
                    .iter()
                    .filter(|edge| edge.relation == SemanticRelation::ControllerAction)
                    .map(|edge| (edge.subject.name.as_str(), edge.object.name.as_str()))
                    .collect();
                let embedded: BTreeSet<_> = embedded
                    .iter()
                    .filter(|edge| edge.relation == SemanticRelation::ControllerAction)
                    .map(|edge| (edge.subject.name.as_str(), edge.object.name.as_str()))
                    .collect();
                tracing::trace!(
                    target: "clean_ctx::semantic_http",
                    owner,
                    catalog_epoch = prepared.shadow.active.epoch,
                    action_plan_digest = ?snapshot.plan_digest,
                    selected_actions = snapshot.claims.len(),
                    current_dependencies = checked_dependencies.len(),
                    dispatch_absences = prepared.dispatch_absences,
                    unproved_attributes = prepared.unproved_attributes,
                    catalog_only = installed.difference(&embedded).count(),
                    embedded_only = embedded.difference(&installed).count(),
                    catalog_claims = snapshot.claims.iter().flat_map(|action| &action.evidence)
                        .map(|evidence| evidence.claims.len()).sum::<usize>(),
                    "Enrolled MVC action comparison"
                );
            }
            dependencies.extend_from_slice(checked_dependencies);
            (projected, Some(snapshot.clone()))
        })
        .ok_or_else(|| "Enrolled MVC authority changed during reconciliation".to_owned())
}

/// Retained claims are historical evidence until the current owner has reproved them.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MvcActionSnapshot {
    pub(super) plan_digest: [u8; 32],
    pub(super) claims: Vec<MvcActionClaim>,
}

impl MvcActionSnapshot {
    fn action_spans(&self) -> std::collections::BTreeSet<(usize, usize)> {
        self.claims
            .iter()
            .map(|claim| (claim.declaration.start, claim.declaration.end))
            .collect()
    }

    pub(crate) fn plan_digest(&self) -> &[u8; 32] {
        &self.plan_digest
    }

    pub(crate) fn matches_projection(
        &self,
        source_hash: &str,
        edges: &[crate::layers::meta::semantic::SemanticEdge],
    ) -> bool {
        use crate::layers::meta::semantic::SemanticRelation;
        use std::collections::BTreeSet;

        let mut spans = BTreeSet::new();
        let mut claims = BTreeSet::new();
        for claim in &self.claims {
            let declaration = &claim.declaration;
            let Some(source) = declaration.source.to_str() else {
                return false;
            };
            if declaration.source_hash != source_hash
                || declaration.start >= declaration.end
                || declaration.kind != "method_declaration"
                || claim.evidence.is_empty()
                || !spans.insert((source, declaration.start, declaration.end))
            {
                return false;
            }
            claims.insert((claim.controller.as_str(), source, declaration.name.as_str()));
        }
        let mut projected = BTreeSet::new();
        for edge in edges
            .iter()
            .filter(|edge| edge.relation == SemanticRelation::ControllerAction)
        {
            let Some(source) = edge.object.file.as_deref() else {
                return false;
            };
            if edge.subject.domain != "dotnet"
                || edge.subject.entity_type != "Controller"
                || edge.object.domain != "dotnet"
                || edge.object.entity_type != "Action"
            {
                return false;
            }
            projected.insert((
                edge.subject.name.as_str(),
                source,
                edge.object.name.as_str(),
            ));
        }
        claims == projected
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MvcActionClaim {
    pub(super) controller: String,
    pub(super) declaration: crate::layers::meta::canonical_endpoint::CanonicalDeclaration,
    pub(super) evidence: Vec<ClrActionEvidence>,
}

/// Source-owned ordinary action claim. Runtime deployment evidence belongs to
/// the HTTP relationship and is intentionally independent of this projection.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ClrActionEvidence {
    pub(super) reference: crate::ir::csharp_resolution::attribute_references::AttributeReference,
    pub(super) reference_owner: crate::ir::csharp_resolution::evaluated_references::ReferenceOwner,
    pub(super) claims: Vec<CatalogClaimReceipt>,
}

impl ClrActionEvidence {
    pub(super) fn capture(proof: &super::EndpointMethodProof<'_>) -> Self {
        Self {
            reference: proof.reference.attribute.clone(),
            reference_owner: proof.reference.ownership.clone(),
            claims: proof.claims.clone(),
        }
    }
}

pub(super) type ActionOccurrence<'a> = (
    &'a crate::layers::meta::canonical_endpoint::CanonicalDeclaration,
    crate::ir::csharp_resolution::CSharpSourceSpan,
    Option<&'a str>,
);

#[derive(Clone, Copy)]
pub(super) enum ActionProofMode {
    Relationship(u64),
    Ordinary(u64),
}

impl super::ReferenceEvidence {
    pub(super) fn current_action_method<'a>(
        &'a self,
        plan: &Plan<String>,
        domain_revision: u64,
        occurrence: ActionOccurrence<'_>,
        sources: &std::collections::BTreeSet<String>,
        verified: &mut std::collections::HashMap<&'a str, Option<String>>,
        checked: &mut Option<bool>,
    ) -> Option<super::EndpointMethodProof<'a>> {
        self.qualify_action_method(
            plan,
            ActionProofMode::Relationship(domain_revision),
            occurrence,
            sources,
            verified,
            checked,
        )
        .ok()
        .flatten()
    }

    pub(super) fn qualify_action_method<'a>(
        &'a self,
        plan: &Plan<String>,
        mode: ActionProofMode,
        (action, attribute, expected_identity): ActionOccurrence<'_>,
        sources: &std::collections::BTreeSet<String>,
        verified: &mut std::collections::HashMap<&'a str, Option<String>>,
        checked: &mut Option<bool>,
    ) -> Result<Option<super::EndpointMethodProof<'a>>, Refusal> {
        let domain_revision = match mode {
            ActionProofMode::Relationship(revision) | ActionProofMode::Ordinary(revision) => {
                revision
            }
        };
        let slots = |identity: &str| {
            method_slots(plan, identity)
                .filter(move |(_, _, output)| *output == (Output::HttpEndpoint { domain_revision }))
        };
        let mut dispatch_absent = false;
        let reference = self.bind_selected_occurrence(
            action.source.to_str().ok_or(Refusal::MissingProof)?,
            &action.source_hash,
            attribute,
            |identity| {
                if expected_identity.is_some_and(|expected| expected != identity) {
                    return false;
                }
                dispatch_absent = slots(identity).next().is_none();
                !dispatch_absent
            },
            (action.start, action.end),
            verified,
        );
        if dispatch_absent {
            return Ok(None);
        }
        let reference = reference.ok_or(Refusal::MissingProof)?;
        let identity = reference.attribute.type_name();
        let Some((method, claims)) = reconcile_method_qualified(
            plan,
            identity,
            slots(identity),
            &reference,
            matches!(mode, ActionProofMode::Ordinary(_)),
        )?
        else {
            return Ok(None);
        };
        let proof = super::EndpointMethodProof {
            method,
            claims,
            reference,
        };
        let (_, identity) = proof
            .reference
            .action_operation
            .ok_or(Refusal::MissingProof)?;
        self.symbols
            .as_ref()
            .ok_or(Refusal::MissingProof)?
            .compilation_current(identity, sources, self.inputs.iter(), verified, checked)
            .then_some(Some(proof))
            .ok_or(Refusal::Stale)
    }

    pub(in crate::semantic_intelligence::catalog::shadow) fn admits_action_owner(
        &self,
        enrollment: &super::super::MvcActionEnrollment,
        owner: &str,
    ) -> bool {
        self.symbols.is_some()
            && self
                .evaluated
                .project_sources(&enrollment.project, owner)
                .is_some_and(|project| {
                    project.target.framework == enrollment.target_framework
                        && project.target.configuration == enrollment.configuration.as_deref()
                        && project.target.runtime_identifier
                            == enrollment.runtime_identifier.as_deref()
                })
    }
}

pub(super) fn method_slots<'a>(
    plan: &'a Plan<String>,
    identity: &str,
) -> impl Iterator<Item = (&'a str, &'a str, Output)> + use<'a> {
    plan.http_endpoint_slots_for_target(identity, EndpointRecipeTarget::Method)
}

pub(super) fn evaluate<'a>(
    plan: &'a Plan<String>,
    identity: &str,
    (package, slot, output): (&str, &str, Output),
    bound: Option<&CapturedReference<'_>>,
) -> Result<(Resolved<'a, String>, Option<Method>), Refusal> {
    let resolved = plan.resolve(package, identity, slot, output, |atom| {
        bound.map_or(Evidence::Unknown, |proof| proof.prove(package, atom))
    })?;
    let method = plan.http_endpoint_method(&resolved.primary.claim);
    Ok((resolved, method))
}

#[cfg(all(test, feature = "dotnet"))]
pub(super) fn reconcile_method<'a>(
    plan: &Plan<String>,
    identity: &str,
    slots: impl IntoIterator<Item = (&'a str, &'a str, Output)>,
    bound: &CapturedReference<'_>,
) -> Result<(Method, Vec<CatalogClaimReceipt>), Refusal> {
    reconcile_method_qualified(plan, identity, slots, bound, false)?.ok_or(Refusal::MissingProof)
}

fn reconcile_method_qualified<'a>(
    plan: &Plan<String>,
    identity: &str,
    slots: impl IntoIterator<Item = (&'a str, &'a str, Output)>,
    bound: &CapturedReference<'_>,
    require_complete: bool,
) -> Result<Option<(Method, Vec<CatalogClaimReceipt>)>, Refusal> {
    let mut method = None;
    let mut receipts = Vec::new();
    for slot @ (package, descriptor, output) in slots {
        match evaluate(plan, identity, slot, Some(bound)) {
            Ok((resolved, Some(projected))) => {
                if method.is_some_and(|prior| prior != projected) {
                    return Err(Refusal::CompetingProof);
                }
                method = Some(projected);
                receipts.push(CatalogClaimReceipt::capture(
                    package, identity, descriptor, output, &resolved,
                ));
            }
            Err(Refusal::CompetingProof) => return Err(Refusal::CompetingProof),
            Err(Refusal::NoApplicableRule) => {}
            Err(reason) if require_complete => return Err(reason),
            Ok((_, None)) if require_complete => return Err(Refusal::MissingProof),
            _ => {}
        }
    }
    Ok(method.map(|method| (method, receipts)))
}
