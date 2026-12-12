use super::*;
use crate::{
    angular_meta::rx::compile_http_fixture,
    dotnet_meta::semantic::aspnet_http::tests::compile_orders,
    semantic_intelligence::catalog::{Package, Plan, http_domain_fixture, store::Snapshot},
    workspace::scope::WorkspaceScope,
};

#[test]
fn semantic_http_batch_comparison_uses_artifact_facts_and_refuses_overstatement() {
    let workspace = tempfile::tempdir().unwrap();
    let client = workspace.path().join("client");
    let server = workspace.path().join("server");
    std::fs::create_dir(&client).unwrap();
    std::fs::create_dir(&server).unwrap();
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter("clean_ctx::semantic_http=trace")
        .with_writer(std::io::sink)
        .finish();
    let (frontend, artifact) = tracing::subscriber::with_default(subscriber, || {
        let source = r#"
import { HttpClient } from '@angular/common/http';
export class Orders {
    constructor(private http: HttpClient) {}
    orders$ = this.http.request('POST', '/orders', '/other');
}"#;
        (
            compile_http_fixture(&client, "20.1.2", source),
            compile_orders(&server),
        )
    });
    let facts = artifact.http_endpoints();
    assert_eq!(facts.len(), 7);
    let write = facts
        .iter()
        .find(|fact| fact.action.name == "Write")
        .unwrap();
    let consumer = frontend
        .http_requests()
        .iter()
        .find(|fact| fact.method == Some(Method::Post) && fact.path.is_some())
        .unwrap();
    let mut binding = Binding {
        consumer: consumer.invocation.clone(),
        destination: write.action.clone(),
        project: server.clone(),
        service: "orders".into(),
        domain_revision: 1,
    };
    let path = consumer.path.as_ref().map(HttpPath::as_str);
    let candidate_scope = CandidateScope::Artifact(Path::new(artifact.canonical_owner()));
    let bounded = endpoints(&artifact, NonZeroUsize::MIN);
    let mut revisions = HashMap::new();
    assert_eq!(
        compare(
            &bounded,
            &binding,
            candidate_scope,
            Some(Method::Get),
            Some("/orders/42"),
            &mut revisions,
            |_, _| false
        )
        .outcome,
        Outcome::CandidateLimit
    );
    assert_eq!(
        compare(
            &bounded,
            &binding,
            candidate_scope,
            consumer.method,
            path,
            &mut revisions,
            |_, _| false
        )
        .outcome,
        Outcome::Potential
    );
    let index = endpoints(&artifact, NonZeroUsize::new(8).unwrap());
    revisions.clear();
    assert_eq!(
        compare(
            &index,
            &binding,
            candidate_scope,
            consumer.method,
            path,
            &mut revisions,
            |_, _| false
        )
        .outcome,
        Outcome::Potential
    );
    binding.destination.source_hash.push_str("-stale");
    assert_eq!(
        compare(
            &index,
            &binding,
            candidate_scope,
            consumer.method,
            path,
            &mut revisions,
            |_, _| false
        )
        .outcome,
        Outcome::Incomplete
    );
    assert_eq!(
        compare(
            &index,
            &binding,
            candidate_scope,
            Some(Method::Put),
            Some("/archive/42"),
            &mut revisions,
            |_, _| false
        )
        .outcome,
        Outcome::UnqualifiedRoute
    );
    let mut partitions = Vec::new();
    assert_eq!(
        compare_with_partitions(
            &index,
            &binding,
            candidate_scope,
            Some(Method::Delete),
            Some("/orders"),
            |_, _| false,
            |key, bucket| partitions.push((key, bucket.map(|members| members.len()))),
        ),
        Outcome::Incomplete
    );
    assert_eq!(
        partitions,
        [Some(1), None].map(|arity| (
            ConsultedPartition {
                scope: candidate_scope,
                service: &binding.service,
                destination_owner: &binding.destination.source,
                domain_revision: binding.domain_revision,
                key: (Method::Delete, arity),
            },
            Some(0),
        ))
    );
    drop(partitions);
    let post = index.get_scoped(&(Method::Post, Some(1))).unwrap().unwrap();
    assert_ne!(bucket_revision(post), bucket_revision(&[]));
    let project = server.join("Orders.csproj");
    let project_partition = ConsultedPartition {
        scope: CandidateScope::Project {
            workspace: workspace.path(),
            file: &project,
            target: crate::ir::csharp_resolution::evaluated_references::EvaluatedTarget {
                framework: "net8.0",
                configuration: Some("Debug"),
                runtime_identifier: None,
            },
        },
        service: &binding.service,
        destination_owner: &binding.destination.source,
        domain_revision: binding.domain_revision,
        key: (Method::Post, Some(1)),
    };
    let empty = project_partition
        .project_revision(&bucket_revision(&[]))
        .unwrap();
    assert!(!super::covers_project(candidate_scope, 1, 1));
    assert!(!super::covers_project(project_partition.scope, 0, 0));
    assert!(!super::covers_project(project_partition.scope, 1, 2));
    assert!(super::covers_project(project_partition.scope, 2, 2));
    let comparison = compare(
        &index,
        &binding,
        project_partition.scope,
        Some(Method::Post),
        Some("/orders"),
        &mut revisions,
        |_, _| false,
    );
    let [Some(fixed_stamp), Some(unqualified_stamp)] = comparison.partitions else {
        panic!("project consultation must retain both partition revisions");
    };
    assert_ne!(fixed_stamp.key, unqualified_stamp.key);
    let populated = project_partition
        .project_revision(&bucket_revision(post))
        .unwrap();
    assert_ne!(empty, populated);
    assert_eq!(empty.key, populated.key);
    let unqualified = ConsultedPartition {
        key: (Method::Post, None),
        ..project_partition
    }
    .project_revision(&bucket_revision(&[]))
    .unwrap();
    assert_ne!(empty.key, unqualified.key);
    let serialized = serde_json::to_vec(&empty).unwrap();
    let restored: super::partitions::ProjectPartitionRevision =
        serde_json::from_slice(&serialized).unwrap();
    assert_eq!(restored, empty);
    assert!(
        ConsultedPartition {
            scope: candidate_scope,
            ..project_partition
        }
        .project_revision(&bucket_revision(&[]))
        .is_none()
    );
    binding.destination = write.action.clone();
    let mut package: Package = serde_json::from_value(serde_json::json!({
        "schema": 1,
        "operator_abi": 1,
        "namespace": "example",
        "revision": 1,
        "descriptors": [{
            "name": "example:http",
            "revision": 1,
            "output": {"http_consumer_to_endpoint": {"domain_revision": 1, "destination": "declaration"}},
            "subject": "invocation",
            "cardinality": "unique_per_slot"
        }],
        "rules": [{
            "id": "request",
            "native_package": "@angular/common",
            "export": "HttpClient.request",
            "descriptor": "example:http",
            "descriptor_revision": 1,
            "claim": r#"{"method":0,"path_argument":1}"#,
            "recognition": [[
                {"atom": {"kind": "package_export"}, "negated": false},
                {"atom": {"kind": "exact_version", "value": "20.1.2"}, "negated": false}
            ]]
        }]
    }))
    .unwrap();
    let mut second_slot = package.descriptors[0].clone();
    second_slot.name = "example:http-second".into();
    let mut second_rule = package.rules[0].clone();
    second_rule.id = "request-second".into();
    second_rule.descriptor.clone_from(&second_slot.name);
    let mut unrelated = second_rule.clone();
    unrelated.id = "unrelated".into();
    unrelated.export = "HttpClient.unrelated".into();
    unrelated.claim = r#"{"method":"GET","path_argument":7}"#.into();
    let mut overlap_slot = second_slot.clone();
    overlap_slot.name = "example:http-overlap".into();
    let mut overlap = second_rule.clone();
    overlap.id = "request-overlap".into();
    overlap.descriptor.clone_from(&overlap_slot.name);
    overlap.claim = r#"{"method":0,"path_argument":2}"#.into();
    let mut incompatible_slot = second_slot.clone();
    incompatible_slot.name = "example:http-incompatible".into();
    let mut incompatible = second_rule.clone();
    incompatible.id = "request-incompatible".into();
    incompatible.descriptor.clone_from(&incompatible_slot.name);
    incompatible.claim = r#"{"method":"GET","path_argument":9}"#.into();
    incompatible.recognition[0][1].atom =
        crate::semantic_intelligence::catalog::Atom::ExactVersion("21.0.0".into());
    package.descriptors.push(second_slot);
    package
        .descriptors
        .extend([overlap_slot, incompatible_slot]);
    package
        .rules
        .extend([second_rule, unrelated, overlap, incompatible]);
    let limit = NonZeroUsize::new(8).unwrap();
    let plan = Plan::compile(
        [package.clone(), http_domain_fixture(1)],
        limit,
        limit,
        |claim| Some(claim.to_owned()),
    )
    .unwrap();
    let scope = WorkspaceScope::new(workspace.path().to_str(), &[]).unwrap();
    let mut shadow = Arc::new(Shadow {
        workspace: workspace.path().into(),
        database: workspace.path().join("catalog.sqlite"),
        http_bindings: super::super::Bindings::admit(vec![binding], &scope).unwrap(),
        scope,
        active: Snapshot {
            epoch: 1,
            revisions: Vec::new(),
            plan: Arc::new(plan),
        },
        http_candidates: limit,
        evaluated_references: None,
    });
    let batch = [frontend, artifact].map(|artifact| CompilationBatchResult {
        file_path: artifact.canonical_owner().to_owned(),
        result: Ok(artifact),
    });
    let mut outcomes = Vec::new();
    let work = compare_batch(
        batch
            .iter()
            .filter_map(|result| result.result.as_ref().ok()),
        [],
        &HashMap::new(),
        Arc::clone(&shadow),
        |outcome, observation| {
            assert!(observation.is_none());
            outcomes.push(outcome);
        },
        |_, _, _| {},
    );
    assert_eq!(outcomes.len(), 3);
    assert_eq!(
        outcomes
            .iter()
            .filter(|&&outcome| outcome == Outcome::Potential)
            .count(),
        2
    );
    assert!(outcomes.contains(&Outcome::Incomplete));
    assert_eq!(work, (3, 2));
    let mut warm_outcomes = Vec::new();
    let warm_work = compare_batch(
        std::iter::once(batch[0].result.as_ref().unwrap()),
        [batch[1].result.as_ref().unwrap()],
        &HashMap::new(),
        Arc::clone(&shadow),
        |outcome, observation| {
            assert!(observation.is_none());
            warm_outcomes.push(outcome);
        },
        |_, _, _| {},
    );
    assert_eq!(warm_outcomes, outcomes);
    assert_eq!(warm_work, work);

    // A missing argument must qualify the consumer before the destination's
    // overflowing bucket can affect the outcome.
    package.descriptors.truncate(1);
    package.rules.truncate(1);
    package.rules[0].claim = r#"{"method":0,"path_argument":9}"#.into();
    let plan = Plan::compile([package, http_domain_fixture(1)], limit, limit, |claim| {
        Some(claim.to_owned())
    })
    .unwrap();
    let enrollment = Arc::get_mut(&mut shadow).unwrap();
    enrollment.active.plan = Arc::new(plan);
    enrollment.http_candidates = NonZeroUsize::MIN;
    outcomes.clear();
    let work = compare_batch(
        batch
            .iter()
            .filter_map(|result| result.result.as_ref().ok()),
        [],
        &HashMap::new(),
        shadow,
        |outcome, observation| {
            assert!(observation.is_none());
            outcomes.push(outcome);
        },
        |_, _, _| {},
    );
    assert_eq!(outcomes, [Outcome::UnqualifiedPath]);
    assert_eq!(work, (2, 0));
}
