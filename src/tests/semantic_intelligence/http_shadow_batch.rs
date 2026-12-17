use super::*;

#[test]
fn issue_192_http_candidate_selection_is_independent_of_native_witness_type() {
    let facts = [
        (RouteShape::from_written("/orders/{id}"), "java-method"),
        (RouteShape::from_written("/archive/{id}"), "other-method"),
    ];
    assert_eq!(
        select_candidate(Ok(Some(&facts)), Ok(None), &["orders", "42"], PartialEq::eq),
        Ok(&facts[0])
    );
    let competing = [
        (RouteShape::from_written("/orders/{id}"), "java-method"),
        (RouteShape::from_written("/orders/42"), "other-method"),
    ];
    assert_eq!(
        select_candidate(
            Ok(Some(&competing)),
            Ok(None),
            &["orders", "42"],
            PartialEq::eq
        ),
        Err(Outcome::Ambiguous)
    );
    let alternatives = [
        (RouteShape::from_written("/orders/{id}"), "java-method"),
        (RouteShape::from_written("/orders/42"), "java-method"),
    ];
    assert_eq!(
        select_candidate(
            Ok(Some(&alternatives)),
            Ok(None),
            &["orders", "42"],
            PartialEq::eq
        ),
        Ok(&alternatives[0])
    );
    let unqualified = [(RouteShape::Unqualified, "unresolved-method")];
    assert_eq!(
        select_candidate(
            Ok(Some(&facts)),
            Ok(Some(&unqualified)),
            &["orders", "42"],
            PartialEq::eq
        ),
        Err(Outcome::UnqualifiedRoute)
    );
    assert_eq!(
        select_candidate::<&str>(Ok(None), Ok(None), &["orders", "42"], PartialEq::eq),
        Err(Outcome::Incomplete)
    );
    #[cfg(feature = "java")]
    {
        let revision = |bucket: &[(RouteShape<'_>, &str)]| {
            shaped_partition_revision(bucket, |method| (*method).to_owned())
        };
        let reordered = [facts[1].clone(), facts[0].clone()];
        assert_eq!(revision(&facts), revision(&reordered));
        assert_ne!(revision(&facts), revision(&competing));
        assert_ne!(revision(&facts), revision(&[]));
        assert_ne!(revision(&[]), revision(&unqualified));
        let mut index = BoundedBuckets::empty();
        let bound = NonZeroUsize::MIN;
        for (shape, method_owner) in competing {
            index.insert_scoped((Method::Get, shape.arity()), (shape, method_owner), bound);
        }
        index.insert_scoped((Method::Post, Some(2)), facts[0].clone(), bound);
        assert!(matches!(
            index.get_scoped(&(Method::Get, Some(2))),
            Err(Refusal::CandidateLimit)
        ));
        assert_eq!(
            index.get_scoped(&(Method::Post, Some(2))).unwrap(),
            Some(&facts[..1])
        );
    }
}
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
    archive$ = this.http.request('GET', '/archive', '/unbound');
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
    assert_eq!(frontend.http_requests().len(), 2);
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
    let manifest = consumer.package_manifest.clone();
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
    let declaration = &binding.destination;
    let compare_declarations =
        |candidates: Vec<_>, written_path: &str, expected_counts: &[Option<usize>]| {
            let index = BoundedBuckets::compile_scoped(
                candidates
                    .into_iter()
                    .map(|(shape, endpoint): (RouteShape<'_>, _)| {
                        ((Method::Get, shape.arity()), (shape, endpoint))
                    }),
                NonZeroUsize::new(4).unwrap(),
            );
            let mut counts = Vec::new();
            let path = HttpPath::from_written(written_path.into());
            let outcome = select_with_partitions(
                &index,
                &binding,
                candidate_scope,
                (Some(Method::Get), Some(&path)),
                |_, _| false,
                |partition, bucket| counts.push((partition.key, bucket.map(<[_]>::len))),
                |(_, endpoint), _| {
                    assert_eq!(*endpoint, declaration);
                    Outcome::Potential
                },
            );
            assert_eq!(
                counts,
                [(Method::Get, Some(2)), (Method::Get, None)]
                    .into_iter()
                    .zip(expected_counts.iter().copied())
                    .collect::<Vec<_>>(),
            );
            outcome
        };
    let fixed = (RouteShape::from_written("/orders/{id}"), declaration);
    assert_eq!(
        compare_declarations(vec![fixed.clone()], "/orders/42", &[Some(1), Some(0)]),
        Outcome::Potential
    );
    assert_eq!(
        compare_declarations(
            vec![fixed.clone(), fixed.clone()],
            "/orders/42",
            &[Some(2), Some(0)]
        ),
        Outcome::Ambiguous
    );
    assert_eq!(
        compare_declarations(Vec::new(), "/orders/42", &[Some(0), Some(0)]),
        Outcome::Incomplete
    );
    assert_eq!(
        compare_declarations(vec![fixed], "/orders/%34%32", &[]),
        Outcome::UnqualifiedPath
    );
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
    assert!(!empty.subscription().unwrap().0.contains("jvm_target"));
    #[cfg(feature = "java")]
    {
        let jvm_partition = |membership, revision, runtime| ConsultedPartition {
            scope: CandidateScope::JvmTarget {
                workspace: workspace.path(),
                file: &project,
                target: "orders:main",
                membership,
            },
            ..project_partition
        }.jvm_project_revision(revision, runtime).unwrap();
        let prior = jvm_partition("old membership", "old revision", "old runtime");
        let current = jvm_partition("new membership", "old revision", "old runtime");
        assert_eq!(prior.subscription().unwrap().0, current.subscription().unwrap().0);
        assert_eq!(prior.subscription().unwrap().1, current.subscription().unwrap().1);
        let changed_source = jvm_partition("new membership", "new revision", "old runtime");
        let changed_runtime = jvm_partition("new membership", "old revision", "new runtime");
        for changed in [changed_source, changed_runtime] {
            assert_eq!(prior.subscription().unwrap().0, changed.subscription().unwrap().0);
            assert_ne!(prior.subscription().unwrap().1, changed.subscription().unwrap().1);
        }
        assert_ne!(prior.subscription().unwrap().0, empty.subscription().unwrap().0);
    }
    assert!(
        ConsultedPartition { scope: candidate_scope, ..project_partition }
            .project_revision(&bucket_revision(&[]))
            .is_none(),
        "an observed empty artifact bucket cannot stand in for complete project coverage",
    );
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
    let mut unbound_slot = second_slot.clone();
    unbound_slot.name = "example:http-unbound".into();
    let crate::semantic_intelligence::catalog::Output::HttpConsumerToEndpoint(mut output) =
        unbound_slot.output
    else {
        unreachable!("fixture HTTP consumer descriptor");
    };
    output.domain_revision = 2;
    unbound_slot.output =
        crate::semantic_intelligence::catalog::Output::HttpConsumerToEndpoint(output);
    let mut unbound = second_rule.clone();
    unbound.id = "request-unbound".into();
    unbound.descriptor.clone_from(&unbound_slot.name);
    unbound.claim = r#"{"method":"GET","path_argument":8}"#.into();
    package.descriptors.push(second_slot);
    package
        .descriptors
        .extend([overlap_slot, incompatible_slot, unbound_slot]);
    package
        .rules
        .extend([second_rule, unrelated, overlap, incompatible, unbound]);
    let limit = NonZeroUsize::new(8).unwrap();
    let mut unbound_domain = http_domain_fixture(2);
    unbound_domain.namespace = "http-domain-unbound".into();
    let plan = Plan::compile(
        [package.clone(), http_domain_fixture(1), unbound_domain],
        limit,
        limit,
        |claim| Some(claim.to_owned()),
    )
    .unwrap();
    let scope = WorkspaceScope::new(workspace.path().to_str(), &[]).unwrap();
    let mut shadow = Arc::new(Shadow {
        approval_dependencies: Vec::new(),
        #[cfg(feature = "csharp")]
        mvc_actions: None,
        #[cfg(feature = "java")]
        java_captures: Default::default(),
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
        128,
        |outcome, observation| {
            assert!(observation.is_none());
            outcomes.push(outcome);
        },
        |_, _, _, _| {},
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
    assert_eq!(work, (3, 2, 1, 2));
    let mut warm_outcomes = Vec::new();
    let warm_work = compare_batch(
        std::iter::once(batch[0].result.as_ref().unwrap()),
        [batch[1].result.as_ref().unwrap()],
        &HashMap::new(),
        Arc::clone(&shadow),
        128,
        |outcome, observation| {
            assert!(observation.is_none());
            warm_outcomes.push(outcome);
        },
        |_, _, _, _| {},
    );
    assert_eq!(warm_outcomes, outcomes);
    assert_eq!(warm_work, work);
    let original_manifest = std::fs::read(&manifest).unwrap();
    std::fs::write(&manifest, b"{}").unwrap();
    let stale_work = compare_batch(
        std::iter::once(batch[0].result.as_ref().unwrap()),
        [batch[1].result.as_ref().unwrap()],
        &HashMap::new(),
        Arc::clone(&shadow),
        128,
        |_, _| panic!("stale package evidence must not reach composition"),
        |_, _, _, _| panic!("stale package evidence must not consult a partition"),
    );
    assert_eq!(stale_work, (0, 0, 1, 0));
    std::fs::write(manifest, original_manifest).unwrap();

    // A missing argument must qualify the consumer before the destination's
    // overflowing bucket can affect the outcome.
    package.descriptors.truncate(1);
    package.rules.truncate(1);
    {
        let mut inactive = package.clone();
        inactive.rules[0].recognition[0][1].atom =
            crate::semantic_intelligence::catalog::Atom::ExactVersion("21.0.0".into());
        let plan = Plan::compile([inactive, http_domain_fixture(1)], limit, limit, |claim| {
            Some(claim.to_owned())
        })
        .unwrap();
        Arc::get_mut(&mut shadow).unwrap().active.plan = Arc::new(plan);
        let frontend = batch[0].result.as_ref().unwrap();
        let source = frontend.source_snapshot();
        let view = frontend
            .invocation_evidence()
            .unwrap()
            .view(frontend.canonical_owner(), source)
            .unwrap();
        let observer = Observer::with_shadow(Arc::clone(&shadow), &view, |_| true).unwrap();
        let fact = frontend
            .http_requests()
            .iter()
            .find(|fact| fact.method == Some(Method::Post))
            .unwrap();
        assert_eq!(
            observer.project(
                fact,
                source,
                true,
                || panic!("version-inapplicable rules must not read package witnesses"),
                |_, _, _| panic!("version-inapplicable rules must not reach composition"),
            ).selections,
            0
        );
    }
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
        128,
        |outcome, observation| {
            assert!(observation.is_none());
            outcomes.push(outcome);
        },
        |_, _, _, _| {},
    );
    assert_eq!(outcomes, [Outcome::UnqualifiedPath]);
    assert_eq!(work, (2, 0, 1, 1));
}
