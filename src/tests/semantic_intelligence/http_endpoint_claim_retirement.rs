use super::{Binding, DeploymentProof, ReferenceEvidence};
use crate::semantic_intelligence::catalog::{
    Package, Plan,
    store::{Revision, Snapshot},
};
use crate::{dotnet_meta::semantic::aspnet_http::EndpointFact, layers::meta::http::Method};
use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};

pub(super) fn check_new_endpoint_identity(
    artifact: &crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact,
    classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
    evaluated: &serde_json::Value,
    log: &serde_json::Value,
    mut receipt: serde_json::Value,
) {
    use super::{AttributeReferences, EvaluatedReferences, Output};
    use crate::dotnet_meta::semantic::aspnet_http::retain_occurrences;
    use serde_json::json;

    let owner = artifact.canonical_owner();
    let retained = retain_occurrences(
        &crate::dotnet_meta::semantic::RoleDecisions::new(classes),
        owner,
        artifact.source_hash(),
        artifact.source_snapshot(),
    );
    let extended = retained
        .iter()
        .find(|entry| entry.occurrence().action.name == "Extended")
        .unwrap();
    assert!(extended.embedded().is_none());
    let occurrence = extended.occurrence();
    let identity = "Microsoft.AspNetCore.Mvc.HttpExtendedAttribute";
    receipt["type"] = json!(identity);
    receipt["start"] = json!(occurrence.attribute.start_byte);
    receipt["end"] = json!(occurrence.attribute.end_byte);
    receipt["action_start"] = json!(occurrence.action.start);
    receipt["action_end"] = json!(occurrence.action.end);
    receipt["operation"] = json!("Example.Orders::Extended()");
    let mut log = log.clone();
    log["runs"][0]["results"][0]["message"]["text"] = json!(receipt.to_string());
    let evidence = ReferenceEvidence {
        evaluated: EvaluatedReferences::decode(evaluated.to_string().as_bytes()).unwrap(),
        symbols: Some(AttributeReferences::decode(log.to_string().as_bytes()).unwrap()),
        deployment: None,
        inputs: Vec::new(),
        runtime_inputs: Vec::new(),
    };
    let sources = BTreeSet::from([owner.to_owned()]);
    let project = evaluated["Properties"]["MSBuildProjectFullPath"]
        .as_str()
        .unwrap();
    let mut enrollment = crate::semantic_intelligence::catalog::shadow::MvcActionEnrollment {
        project: crate::dictionary::path::canonical_identity_key(project).into(),
        domain_revision: 1,
        target_framework: "net8.0".into(),
        configuration: None,
        runtime_identifier: None,
        owners: sources.clone(),
    };
    assert!(evidence.admits_action_owner(&enrollment, owner));
    assert!(!evidence.admits_action_owner(&enrollment, "Other.cs"));
    enrollment.target_framework = "net9.0".into();
    assert!(!evidence.admits_action_owner(&enrollment, owner));
    let mut package = crate::semantic_intelligence::catalog::builtin_roles(
        "aspnet",
        "Microsoft.AspNetCore.App",
        "aspnet:http-endpoint",
        &[(identity, "PATCH")],
    );
    package.descriptors[0].output = Output::HttpEndpoint { domain_revision: 1 };
    let limit = std::num::NonZeroUsize::new(8).unwrap();
    let domain = crate::semantic_intelligence::catalog::http_domain_fixture;
    let absent = Plan::compile([domain(1)], limit, limit, |claim| Some(claim.to_owned())).unwrap();
    let active = Plan::compile([domain(1), package.clone()], limit, limit, |claim| {
        Some(claim.to_owned())
    })
    .unwrap();
    let unrelated = crate::semantic_intelligence::catalog::builtin_roles(
        "unrelated",
        "@fixture/unrelated",
        "unrelated:role",
        &[("Component", "Component")],
    );
    let expanded = Plan::compile([unrelated, package, domain(1)], limit, limit, |claim| {
        Some(claim.to_owned())
    })
    .unwrap();
    assert_ne!(
        absent.mvc_action_plan_digest(1),
        active.mvc_action_plan_digest(1)
    );
    assert_eq!(
        active.mvc_action_plan_digest(1),
        expanded.mvc_action_plan_digest(1)
    );
    assert!(active.mvc_action_plan_digest(2).is_none());
    let mut verified = HashMap::new();
    let mut checked = None;
    let action = (&occurrence.action, occurrence.attribute, None);
    use crate::semantic_intelligence::catalog::shadow::http::endpoint::ActionProofMode;
    assert!(matches!(
        evidence.qualify_action_method(
            &absent,
            ActionProofMode::Ordinary(1),
            action,
            &sources,
            &mut verified,
            &mut checked,
        ),
        Ok(None)
    ));
    assert!(matches!(
        evidence.qualify_action_method(
            &absent,
            ActionProofMode::Ordinary(1),
            (
                &occurrence.action,
                crate::ir::csharp_resolution::CSharpSourceSpan {
                    start_byte: occurrence.attribute.start_byte + 1,
                    ..occurrence.attribute
                },
                None
            ),
            &sources,
            &mut verified,
            &mut checked,
        ),
        Err(crate::semantic_intelligence::Refusal::MissingProof)
    ));
    assert!(verified.is_empty());
    let proof = evidence
        .current_action_method(&active, 1, action, &sources, &mut verified, &mut checked)
        .unwrap();
    assert_eq!(proof.method, Method::Patch);
    assert_eq!(proof.reference.attribute.type_name(), identity);
    use crate::mcp::semantic_compilation::retained::RetainedAuthority;
    use crate::semantic_intelligence::catalog::shadow::http::endpoint::{
        ClrActionEvidence, MvcActionClaim, MvcActionSnapshot,
    };
    let controller = classes
        .iter()
        .find(|class| {
            class.methods.iter().any(|method| {
                method.file == owner
                    && method.span.start_byte == occurrence.action.start
                    && method.span.end_byte == occurrence.action.end
            })
        })
        .unwrap();
    let claim = MvcActionClaim {
        controller: controller.owner.clone(),
        declaration: occurrence.action.clone(),
        evidence: vec![ClrActionEvidence::capture(&proof)],
    };
    let retained = RetainedAuthority {
        mvc_actions: Some(MvcActionSnapshot {
            plan_digest: active.mvc_action_plan_digest(1).unwrap(),
            claims: vec![claim.clone()],
        }),
        mvc_actions_reproved: true,
        ..RetainedAuthority::default()
    };
    assert!(retained.is_current(artifact.source_hash()));
    let encoded = serde_json::to_value(&retained).unwrap();
    let mut decoded: RetainedAuthority = serde_json::from_value(encoded).unwrap();
    assert!(!decoded.is_current(artifact.source_hash()));
    let mut snapshot = decoded.mvc_actions.take().unwrap();
    assert_eq!(
        snapshot.plan_digest,
        active.mvc_action_plan_digest(1).unwrap()
    );
    assert!(!snapshot.matches_projection(artifact.source_hash(), &[]));
    let action_edges = artifact
        .project_csharp_generation_with_actions(
            artifact.csharp_declarations().unwrap(),
            classes,
            crate::compression::Fidelity::High,
            Some(&BTreeSet::from([(
                occurrence.action.start,
                occurrence.action.end,
            )])),
        )
        .unwrap();
    assert!(snapshot.matches_projection(artifact.source_hash(), &action_edges));
    assert!(!snapshot.matches_projection("other revision", &action_edges));
    let decoded = snapshot.claims.pop().unwrap();
    assert_eq!(claim, decoded);
    assert_eq!(occurrence.template.as_deref(), Some("/extended"));
    let hashes_read = verified.len();
    assert!(
        evidence
            .current_action_method(&absent, 1, action, &sources, &mut verified, &mut checked,)
            .is_none()
    );
    assert_eq!(verified.len(), hashes_read);

    use crate::{compression::Fidelity, layers::meta::semantic::SemanticRelation};
    let mut project_actions = |plan| {
        let selection = evidence
            .current_action_method(plan, 1, action, &sources, &mut verified, &mut checked)
            .map(|_| (decoded.declaration.start, decoded.declaration.end))
            .into_iter()
            .collect();
        let mut edges = artifact
            .project_csharp_generation_with_actions(
                artifact.csharp_declarations().unwrap(),
                classes,
                Fidelity::High,
                Some(&selection),
            )
            .unwrap();
        let mut actions = Vec::new();
        edges.retain(|edge| {
            if edge.relation == SemanticRelation::ControllerAction {
                actions.push(edge.object.name.clone());
                return false;
            }
            true
        });
        (actions, serde_json::to_value(edges).unwrap())
    };
    let before = project_actions(&absent);
    let installed = project_actions(&active);
    let retired = project_actions(&absent);
    assert!(before.0.is_empty());
    assert_eq!(installed.0, ["Extended"]);
    assert_eq!(installed.1, before.1);
    assert_eq!(retired, before);
}

pub(super) fn check_other_endpoint_version(
    evidence: &ReferenceEvidence,
    binding: &Binding,
    fact: &EndpointFact<'_>,
    mut competing: Package,
    compile: impl FnOnce(Package) -> Plan<String>,
) {
    use crate::semantic_intelligence::catalog::model::{Atom, Condition};

    let conditions = &mut competing.rules[1].recognition[0];
    conditions.retain(|condition| !matches!(&condition.atom, Atom::ExactVersion(_)));
    conditions.push(Condition {
        atom: Atom::ExactVersion("8.0.13".into()),
        negated: false,
    });
    let plan = compile(competing);
    assert!(
        evidence
            .deployment_matches(
                &plan,
                binding,
                fact,
                (Method::Get, &["orders", "42"]),
                &mut HashMap::new(),
                &mut None,
            )
            .is_some()
    );
}

pub(super) fn check_endpoint_claim_retirement(
    proof: &DeploymentProof,
    mut successor: Package,
    compile: impl FnOnce(Package) -> Plan<String>,
) {
    successor.revision += 1;
    successor.rules.clear();
    let revision = Revision {
        namespace: successor.namespace.clone(),
        revision: successor.revision,
    };
    let mut active = Snapshot {
        epoch: 2,
        revisions: vec![revision],
        plan: Arc::new(compile(successor)),
    };
    assert!(proof.claims_removed_by(&active));
    active.revisions.clear();
    assert!(!proof.claims_removed_by(&active));
}

pub(super) fn check_installed_method(
    evidence: &ReferenceEvidence,
    plan: &Plan<String>,
    binding: &Binding,
    fact: &EndpointFact<'_>,
    sources: &BTreeSet<String>,
    runtime_current: bool,
) {
    let mut verified = HashMap::new();
    let mut checked = None;
    let proof = evidence
        .current_action_method(
            plan,
            binding.domain_revision,
            (&fact.action, fact.attribute, Some(&fact.attribute_identity)),
            sources,
            &mut verified,
            &mut checked,
        )
        .unwrap();
    assert_eq!(fact.method, Method::Get);
    assert_eq!(proof.method, Method::Post);
    let from_occurrence = evidence
        .current_action_method(
            plan,
            binding.domain_revision,
            (&fact.action, fact.attribute, None),
            sources,
            &mut verified,
            &mut checked,
        )
        .unwrap();
    assert_eq!(from_occurrence.method, proof.method);
    assert_eq!(from_occurrence.claims, proof.claims);
    for (method, established) in [(Method::Get, false), (Method::Post, runtime_current)] {
        assert_eq!(
            evidence
                .prove_deployment(
                    binding,
                    fact,
                    (method, &["orders", "42"]),
                    &proof,
                    &mut verified,
                    &mut checked
                )
                .is_some(),
            established,
        );
    }
}
