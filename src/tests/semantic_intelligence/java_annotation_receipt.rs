use super::receipt::decode_text;
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
#[cfg(feature = "csharp")]
#[test]
fn issue_192_java_endpoint_projection_preserves_competing_catalog_rules() {
    use crate::semantic_intelligence::{
        Refusal,
        catalog::{Atom, Error, Output, Plan, builtin_roles, model::Condition},
    };
    use std::num::NonZeroUsize;

    let mut package = builtin_roles(
        "example",
        "example:api",
        "example:endpoint",
        &[("api.Mapping", "GET")],
    );
    package.descriptors[0].output = Output::HttpEndpoint { domain_revision: 4 };
    let compile = |package| {
        Plan::compile(
            [package, super::super::super::http_domain_fixture(4)],
            NonZeroUsize::new(2).unwrap(),
            NonZeroUsize::new(2).unwrap(),
            |claim| Some(claim.to_owned()),
        )
    };
    let mut versioned = package.clone();
    versioned.rules[0].recognition = vec![vec![Condition {
        atom: Atom::ExactVersion("1.0.0".into()),
        negated: false,
    }]];
    let versioned = compile(versioned).unwrap();
    let demands = HashSet::from(["api.Mapping".into()]);
    assert!(endpoint_demand_coverage(
        &versioned,
        4,
        HashSet::from([("example:api", "1.0.0")]),
        &demands,
        false,
    ));
    let inapplicable = || HashSet::from([("example:api", "2.0.0")]);
    assert!(!endpoint_demand_coverage(&versioned, 4, inapplicable(), &demands, false));
    assert!(endpoint_demand_coverage(&versioned, 4, inapplicable(), &demands, true));
    assert!(!endpoint_demand_coverage(&versioned, 4, HashSet::from([("example:api", "1.0.0")]), &HashSet::new(), true));
    let mut type_package = package.clone();
    type_package.rules[0].claim =
        r#"{"method":"GET","path_members":["path"],"target":"type_prefix"}"#.into();
    let mut mixed_package = package.clone();
    let mut type_rule = type_package.rules[0].clone();
    type_rule.id = "type-prefix".into();
    mixed_package.rules.push(type_rule);
    assert!(matches!(compile(mixed_package), Err(Error::InvalidRule)));
    let mut competing = package.rules[0].clone();
    competing.id = "competing".into();
    competing.claim = "POST".into();
    package.rules.push(competing);
    let plan = compile(package).unwrap();
    let occurrence = Occurrence {
        span: (0, 8),
        name: "api.Mapping".into(),
        archive: "api.jar".into(),
        class_digest: "a".repeat(64),
        type_owner: None,
        members: HashMap::new(),
    };
    let dependency = ResolvedDependency {
        archive: occurrence.archive.clone(),
        sha256: "a".repeat(64),
        artifact: "example:api".into(),
        version: "1.0.0".into(),
    };
    let mut results = Vec::new();
    project_endpoint(&plan, &occurrence, &dependency, Some(5), false, |_, _, _| {
        panic!("unrelated domain must not project an endpoint")
    });
    project_endpoint(
        &plan,
        &occurrence,
        &dependency,
        Some(4),
        true,
        |projection, origins, claim| {
            assert!(origins.is_empty());
            assert!(claim.is_none());
            results.push(projection);
        },
    );
    assert_eq!(results, [Err(Refusal::CompetingProof)]);
    type_package.rules[0].id = "type-prefix".into();
    let mut competing = type_package.rules[0].clone();
    competing.id = "competing-type-prefix".into();
    competing.claim = competing.claim.replace("GET", "POST");
    type_package.rules.push(competing);
    let type_plan = compile(type_package).unwrap();
    project_endpoint(&type_plan, &occurrence, &dependency, Some(4), false, |_, _, _| {
        panic!("a method occurrence must skip competing type-prefix rules")
    });
}

#[test]
fn issue_192_java_annotation_receipt_requires_unique_span_and_classpath_origin() {
    let root = tempfile::tempdir().unwrap();
    let source = STANDARD.encode(root.path().join("Orders.java").to_str().unwrap());
    let archive = STANDARD.encode(root.path().join("api.jar").to_str().unwrap());
    let other = STANDARD.encode(root.path().join("other.jar").to_str().unwrap());
    let witness_bytes = b"current fixture witness";
    let hash = crate::cache::content_hash(witness_bytes);
    let demand_source = b"api.Mapping\n";
    let demand_hash = crate::cache::content_hash(demand_source);
    let header = format!(
        "schema\t5\t{}\t21\t{demand_hash}\nsource\t{source}\t{hash}\nclasspath\t{archive}\t{hash}\n",
        STANDARD.encode("21.0.1"),
    );
    let name = STANDARD.encode("api.Mapping");
    let occurrence = format!("annotation\t0\t8\t{name}\t{archive}\t{hash}\t{hash}\n");
    assert!(Capture::decode(&format!("{header}{occurrence}")).is_none());
    let header = format!("{header}demand\t{name}\n");
    let valid = format!("{header}{occurrence}");
    assert!(Capture::decode(&format!("{valid}peer\t{source}\t{hash}\n")).is_none());
    assert!(Capture::decode(&format!("{header}demand\t{name}\n")).is_none());
    assert!(Capture::decode(&header).unwrap().occurrences.is_empty());
    let parsed = Capture::decode(&valid).unwrap();
    let owner = crate::dictionary::path::canonical_identity_key(&decode_text(&source).unwrap());
    assert!(parsed.matches_source(&owner, &hash));
    assert!(!parsed.matches_source(&owner, &"b".repeat(64)));
    assert!(!parsed.matches_source(&decode_text(&other).unwrap(), &hash));
    assert_eq!(
        parsed.occurrences,
        [Occurrence {
            span: (0, 8),
            name: "api.Mapping".into(),
            archive: decode_text(&archive).unwrap(),
            class_digest: hash.clone(),
            type_owner: None,
            members: HashMap::new(),
        }]
    );
    assert!(Capture::decode(&format!("{valid}{occurrence}")).is_none());
    let different_end = format!("annotation\t0\t9\t{name}\t{archive}\t{hash}\t{hash}\n");
    assert!(Capture::decode(&format!("{valid}{different_end}")).is_none());
    let repeated_type = format!("annotation\t9\t16\t{name}\t{archive}\t{hash}\t{hash}\n");
    assert_eq!(
        Capture::decode(&format!("{valid}{repeated_type}"))
            .unwrap()
            .occurrences
            .len(),
        2,
    );
    let conflicting_class = format!(
        "annotation\t9\t16\t{name}\t{archive}\t{hash}\t{}\n",
        "b".repeat(64),
    );
    assert!(Capture::decode(&format!("{valid}{conflicting_class}")).is_none());
    let other_archive_capture = format!(
        "{header}classpath\t{other}\t{hash}\n{occurrence}annotation\t9\t16\t{name}\t{other}\t{hash}\t{hash}\n"
    );
    assert!(Capture::decode(&other_archive_capture).is_none());
    let owner = STANDARD.encode("Orders");
    let method = STANDARD.encode("read");
    let parameter = STANDARD.encode("java.lang.String");
    let method_row = format!("method\t0\t0\t24\t{owner}\t{method}\tdirect\t{parameter}\n");
    let captured = Capture::decode(&format!("{valid}{method_row}")).unwrap();
    assert!(captured.covers_source_spans(&"a".repeat(24)));
    assert!(!captured.covers_source_spans(&"a".repeat(23)));
    assert!(!captured.covers_source_spans(&format!("{}é{}", "a".repeat(7), "a".repeat(15))));
    assert_eq!(captured.methods[&0].binary_type, "Orders");
    assert_eq!(captured.methods[&0].parameters, ["java.lang.String"]);
    assert!(captured.methods[&0].direct_type);
    let descriptor = STANDARD.encode("(Ljava/lang/String;)V");
    let operation_row = format!("operation\t0\t{descriptor}\n");
    let with_operation = format!("{valid}{method_row}{operation_row}");
    assert_eq!(
        Capture::decode(&with_operation).unwrap().methods[&0]
            .descriptor
            .as_deref(),
        Some("(Ljava/lang/String;)V")
    );
    assert!(Capture::decode(&format!("{with_operation}{operation_row}")).is_none());
    assert!(Capture::decode(&format!("{valid}{operation_row}")).is_none());
    let version_six = valid.replacen("schema\t5", "schema\t6", 1);
    assert!(Capture::decode(&format!("{version_six}{method_row}")).is_none());
    assert!(Capture::decode(&format!("{version_six}{method_row}{operation_row}")).is_some());
    #[cfg(feature = "csharp")]
    {
        use super::receipt::deployment::matches_capture;
        let capture = Capture::decode(&with_operation).unwrap();
        let mut row = serde_json::json!({
            "declaration": {
                "source": capture.source.file_path, "source_hash": hash, "start": 0, "end": 24,
                "name": "read", "kind": "method_declaration"
            },
            "binary_owner": "Orders", "method_name": "read", "descriptor": "(Ljava/lang/String;)V",
            "method": "GET", "route_template": "/orders",
            "image": {"file_path": "unused", "source_hash": hash},
            "runtime_configuration": {"file_path": "unused", "source_hash": hash}
        });
        let exact: super::http::JvmRegistration = serde_json::from_value(row.clone()).unwrap();
        assert!(matches_capture(&capture, std::slice::from_ref(&exact)));
        assert!(!matches_capture(&capture, &[exact.clone(), exact.clone()]));
        check_service_inventory(root.path(), &with_operation, witness_bytes, &row);
        let limited = |rows| {
            super::receipt::deployment::VerifiedService::from_registrations(
                rows, Vec::new(), std::num::NonZeroUsize::MIN,
            ).unwrap()
        };
        let service = limited(vec![exact.clone()]);
        assert!(service.proves_unique_route(&exact, &["orders"]));
        assert_eq!(service.partition_revision(exact.method, None), Some("empty"));
        let mut unrelated = exact.clone();
        unrelated.route_template = "/orders/history".into();
        let expanded = limited(vec![exact.clone(), unrelated]);
        assert!(expanded.proves_unique_route(&exact, &["orders"]));
        assert_eq!(
            expanded.partition_revision(exact.method, Some(1)),
            service.partition_revision(exact.method, Some(1)),
        );
        assert_ne!(
            expanded.partition_revision(exact.method, Some(2)),
            service.partition_revision(exact.method, Some(2)),
        );
        let mut competing = exact.clone();
        competing.route_template = "/{collection}".into();
        let complete = super::receipt::deployment::VerifiedService::from_registrations(
            vec![exact.clone(), competing.clone()],
            Vec::new(),
            std::num::NonZeroUsize::new(2).unwrap(),
        ).unwrap();
        assert!(complete.partition_revision(exact.method, Some(1)).is_some());
        assert_ne!(complete.partition_revision(exact.method, Some(1)), service.partition_revision(exact.method, Some(1)));
        assert_eq!(complete.partition_revision(exact.method, None), service.partition_revision(exact.method, None));
        assert!(!complete.proves_unique_route(&exact, &["orders"]));
        let saturated = limited(vec![exact.clone(), competing]);
        assert!(!saturated.proves_unique_route(&exact, &["orders"]));
        assert_eq!(saturated.partition_revision(exact.method, Some(1)), None);
        row["route_template"] = serde_json::json!("/{id:[0-9]+}");
        assert!(!limited(vec![exact.clone(), serde_json::from_value(row.clone()).unwrap()]).proves_unique_route(&exact, &["orders"]));
        row["descriptor"] = serde_json::json!("(I)V");
        assert!(!matches_capture(&capture, &[serde_json::from_value(row).unwrap()]));
    }
    for invalid in [
        "()V", "(V)V", "(I)[V", "(I)V[I", "(L;)V", "(Lpkg//Type;)V", "(I)V",
        "(Ljava/lang/Object;)V", "([Ljava/lang/String;)V",
    ] {
        let encoded = STANDARD.encode(invalid);
        assert!(
            Capture::decode(&format!("{valid}{method_row}operation\t0\t{encoded}\n")).is_none(),
            "{invalid}"
        );
    }
    let nested_array = method_row.replace(&parameter, &STANDARD.encode("pkg.Outer.Inner[]"));
    let nested_descriptor = STANDARD.encode("([Lpkg/Outer$Inner;)V");
    assert!(
        Capture::decode(&format!(
            "{version_six}{nested_array}operation\t0\t{nested_descriptor}\n"
        ))
        .is_some()
    );
    let repeated_method = format!("method\t9\t0\t24\t{owner}\t{method}\tdirect\t{parameter}\n");
    let two_annotations = format!("{valid}{method_row}{repeated_type}");
    assert!(Capture::decode(&format!("{two_annotations}{repeated_method}")).is_some());
    let wrong_signature = repeated_method.replace(&parameter, &STANDARD.encode("int"));
    assert!(Capture::decode(&format!("{two_annotations}{wrong_signature}")).is_none());
    let wrong_span = repeated_method.replace("method\t9\t0\t24", "method\t9\t9\t24");
    assert!(Capture::decode(&format!("{two_annotations}{wrong_span}")).is_none());
    let inherited = method_row.replace("\tdirect\t", "\tinherited\t");
    assert!(
        !Capture::decode(&format!("{valid}{inherited}"))
            .unwrap()
            .methods[&0]
            .direct_type
    );
    let type_row = format!("type\t0\t0\t24\t{owner}\n");
    let captured = Capture::decode(&format!("{valid}{type_row}")).unwrap();
    assert_eq!(
        captured.occurrences[0].type_owner,
        Some(TypeOwner {
            start: 0,
            end: 24,
            binary_type: "Orders".into()
        })
    );
    #[cfg(feature = "csharp")]
    {
        let owner = captured.occurrences[0].type_owner.as_ref().unwrap();
        let mut method = MethodOwner {
            start: 9,
            end: 24,
            binary_type: "Orders".into(),
            name: "read".into(),
            direct_type: true,
            parameters: Vec::new(),
            descriptor: None,
        };
        assert!(owner.owns(&method));
        method.end += 1;
        assert!(!owner.owns(&method));
    }
    assert!(Capture::decode(&format!("{valid}{method_row}{type_row}")).is_none());
    assert!(Capture::decode(&format!("{valid}{type_row}{method_row}")).is_none());
    assert!(
        Capture::decode(&format!(
            "{header}annotation\t0\t8\t{name}\t{other}\t{hash}\t{hash}\n",
        ))
        .is_none()
    );

    let mut capture = parsed;
    let archive = decode_text(&archive).unwrap();
    let report = root.path().join("maven-resolved.txt");
    let project = root.path().join("pom.xml");
    let pinned = root.path().join("resolved.json");
    let demands = root.path().join("demands.json");
    let primary = root.path().join("Orders.java");
    for path in [
        primary.as_path(),
        std::path::Path::new(&archive),
        &report,
        &project,
    ] {
        std::fs::write(path, witness_bytes).unwrap();
    }
    std::fs::write(&demands, demand_source).unwrap();
    let capture_revision = "b".repeat(64);
    let load = |capture: &mut Capture, archive_hash: &str, demand_hash: &str| {
        let receipt = serde_json::json!({
            "schema": 2,
            "compiler_capture_sha256": capture_revision,
            "project_file": project,
            "evaluated_target": {
                "identity": "fixture:main:21",
                "sources": [{ "file_path": primary, "source_hash": hash }]
            },
            "inputs": [
                { "file_path": report, "source_hash": hash },
                { "file_path": project, "source_hash": hash },
                { "file_path": demands, "source_hash": demand_hash }
            ],
            "dependencies": [{
                "archive": archive, "sha256": archive_hash,
                "artifact": "example:api", "version": "1.0.0",
            }],
        });
        let bytes = serde_json::to_vec(&receipt).unwrap();
        std::fs::write(&pinned, &bytes).unwrap();
        capture.load_dependencies(
            Pin {
                path: pinned.clone(),
                sha256: Sha256::digest(&bytes).into(),
            },
            &capture_revision,
        );
    };
    load(&mut capture, &hash, &"c".repeat(64));
    assert!(capture.artifacts.is_empty());
    assert!(capture.dependency_witnesses.is_empty());
    load(&mut capture, &"c".repeat(64), &demand_hash);
    assert!(capture.artifacts.is_empty());
    let added_demand = STANDARD.encode("api.UnrequestedMapping");
    let mut forged = Capture::decode(&format!("{valid}demand\t{added_demand}\n")).unwrap();
    load(&mut forged, &hash, &demand_hash);
    assert!(forged.artifacts.is_empty());
    assert!(forged.dependency_witnesses.is_empty());
    let mut partial = Capture::decode(&format!("{valid}classpath\t{other}\t{hash}\n")).unwrap();
    load(&mut partial, &hash, &demand_hash);
    assert!(partial.artifacts.is_empty());
    assert!(partial.dependency_witnesses.is_empty());
    let outside = tempfile::tempdir().unwrap();
    let peer = STANDARD.encode(outside.path().join("Peer.java").to_str().unwrap());
    let mut outside_peer = Capture::decode(&format!("{valid}peer\t{peer}\t{hash}\n")).unwrap();
    load(&mut outside_peer, &hash, &demand_hash);
    assert!(outside_peer.artifacts.is_empty());
    assert!(outside_peer.dependency_witnesses.is_empty());
    load(&mut capture, &hash, &demand_hash);
    assert_eq!(capture.artifacts[&archive].version, "1.0.0");
    assert_eq!(capture.evaluated_target.as_ref().map(|target| target.identity.as_str()), Some("fixture:main:21"));
    let in_project_peer = STANDARD.encode(root.path().join("Peer.java").to_str().unwrap());
    let mut omitted_peer = Capture::decode(&format!("{valid}peer\t{in_project_peer}\t{hash}\n")).unwrap();
    load(&mut omitted_peer, &hash, &demand_hash);
    assert!(omitted_peer.evaluated_target.is_none());
    assert!(omitted_peer.artifacts.is_empty());
    #[cfg(feature = "csharp")]
    {
        assert!(capture.candidate_inputs_current());
        std::fs::write(&primary, b"updated primary source").unwrap();
        assert!(!capture.candidate_inputs_current());
        std::fs::write(&primary, witness_bytes).unwrap();
        assert!(capture.candidate_inputs_current());
        let mut first = Capture::decode(&valid).unwrap();
        let peer_source = valid.replacen(&source, &in_project_peer, 1);
        let mut second = Capture::decode(&peer_source).unwrap();
        let first_source = first.source.clone();
        let second_source = second.source.clone();
        let target = || super::receipt::EvaluatedTarget {
            identity: "fixture:main:21".into(),
            sources: vec![first_source.clone(), second_source.clone()],
            membership_revision: hash.clone(),
        };
        first.evaluated_target = Some(target());
        second.evaluated_target = Some(target());
        first.project_file = capture.project_file.clone();
        second.project_file = capture.project_file.clone();
        let first_owner = first_source.file_path;
        let second_owner = second_source.file_path;
        let mut captures = HashMap::from([(first_owner.clone(), first)]);
        let coverage = |captures: &HashMap<String, Capture>| {
            target_capture_coverage(&captures[&first_owner], captures, 2).is_some()
        };
        assert!(!coverage(&captures));
        captures.insert(second_owner.clone(), second);
        assert!(coverage(&captures) && target_capture_coverage(&captures[&first_owner], &captures, 1).is_none());
        assert!(target_memberships_agree(&captures));
        assert_eq!(target_identity(&captures[&first_owner]), target_identity(&captures[&second_owner]));
        captures.get_mut(&second_owner).unwrap().project_file = Some(root.path().join("other.xml"));
        assert!(!coverage(&captures));
        let project_file = captures[&first_owner].project_file.clone();
        let peer = captures.get_mut(&second_owner).unwrap();
        peer.project_file = project_file;
        peer.evaluated_target.as_mut().unwrap().membership_revision = "0".repeat(64);
        assert_ne!(target_identity(&captures[&first_owner]), target_identity(&captures[&second_owner]));
        assert!(!target_memberships_agree(&captures));
        assert!(!coverage(&captures));
    }
    let demand_witness = capture
        .dependency_witnesses
        .iter()
        .find(|input| std::path::Path::new(&input.file_path) == demands)
        .unwrap();
    assert!(demand_witness.is_current());
    std::fs::write(&demands, b"changed demand").unwrap();
    assert!(!demand_witness.is_current());
    assert_eq!(
        capture.project_file.unwrap(),
        PathBuf::from(crate::dictionary::path::canonical_identity_key(
            project.to_str().unwrap()
        ))
    );
}

#[cfg(feature = "csharp")]
#[path = "java_service_inventory_fixture.rs"]
mod service_inventory_fixture;
#[cfg(feature = "csharp")]
use service_inventory_fixture::check_service_inventory;
#[cfg(feature = "csharp")]
#[test]
fn issue_192_java_route_recipe_preserves_missing_and_competing_members() {
    use crate::layers::meta::http::{EndpointRecipe, Method, RouteShape};
    let recipe =
        EndpointRecipe::decode(r#"{"method":"GET","path_members":["path","value"]}"#).unwrap();
    assert_eq!(recipe.method, Method::Get);
    let mut occurrence = Occurrence {
        span: (0, 8),
        name: "api.Mapping".into(),
        archive: "api.jar".into(),
        class_digest: "a".repeat(64),
        type_owner: None,
        members: HashMap::new(),
    };
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    occurrence.members.insert(
        "value".into(),
        Member {
            explicit: false,
            values: vec!["/default".into()],
        },
    );
    occurrence.members.insert(
        "path".into(),
        Member {
            explicit: true,
            values: vec!["/orders".into()],
        },
    );
    let routes = select_written_route(&occurrence, &recipe).unwrap();
    assert_eq!(routes, ["/orders"]);
    let prefixes = [
        RouteShape::from_written("/current"),
        RouteShape::from_written("/legacy"),
    ];
    let routes_with_duplicate = vec!["/orders".into(), "/orders".into()];
    let mut projected = Vec::new();
    assert_eq!(
        project_route_alternatives(
            &routes_with_duplicate, Some(&prefixes), std::num::NonZeroUsize::MIN,
            |route| projected.push(route),
        ),
        Err(crate::semantic_intelligence::Refusal::CandidateLimit),
    );
    assert!(projected.is_empty());
    project_route_alternatives(
        &routes_with_duplicate, Some(&prefixes), std::num::NonZeroUsize::new(2).unwrap(),
        |route| projected.push(route),
    ).unwrap();
    assert_eq!(projected, [
        RouteShape::from_written("/current/orders"),
        RouteShape::from_written("/legacy/orders"),
    ]);
    let alternatives = vec!["/orders".into(), "/returns".into()];
    let mixed_prefixes = [RouteShape::from_written("/current"), RouteShape::Unqualified];
    let mut projected = Vec::new();
    project_route_alternatives(
        &alternatives,
        Some(&mixed_prefixes),
        std::num::NonZeroUsize::new(4).unwrap(),
        |route| projected.push(route),
    )
    .unwrap();
    assert_eq!(projected, [
        RouteShape::from_written("/current/orders"),
        RouteShape::Unqualified,
        RouteShape::from_written("/current/returns"),
        RouteShape::Unqualified,
    ]);
    let suffix = RouteShape::from_written(&routes[0]);
    let prefixed = suffix
        .clone()
        .prefixed(RouteShape::from_written("/customers/{customer}"));
    assert!(prefixed.matches_fixed_path(&["customers", "17", "orders"]));
    assert!(!prefixed.matches_fixed_path(&["orders"]));
    assert_eq!(
        suffix.prefixed(RouteShape::from_written("/customers/**")),
        RouteShape::Unqualified
    );
    occurrence.members.insert(
        "condition".into(),
        Member {
            explicit: true,
            values: Vec::new(),
        },
    );
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    assert!(occurrence.members.remove("condition").is_some());
    occurrence
        .members
        .get_mut("path")
        .unwrap()
        .values
        .push("/archive".into());
    assert_eq!(
        select_written_route(&occurrence, &recipe).unwrap(),
        ["/orders", "/archive"],
    );
    occurrence.members.get_mut("value").unwrap().explicit = true;
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    let aliases = EndpointRecipe::decode(
        r#"{"method":"GET","path_members":["path","value"],"allow_equal_path_aliases":true}"#,
    )
    .unwrap();
    assert_eq!(select_written_route(&occurrence, &aliases), None);
    occurrence.members.get_mut("value").unwrap().values = vec!["/orders".into(), "/archive".into()];
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    assert_eq!(
        select_written_route(&occurrence, &aliases).unwrap(),
        ["/orders", "/archive"]
    );
    let empty_default = EndpointRecipe::decode(
        r#"{"method":"GET","path_members":["path","value"],"empty_default_path":true}"#,
    )
    .unwrap();
    occurrence.members.insert(
        "path".into(),
        Member {
            explicit: false,
            values: Vec::new(),
        },
    );
    occurrence.members.insert(
        "value".into(),
        Member {
            explicit: false,
            values: vec![String::new()],
        },
    );
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    assert!(select_written_route(&occurrence, &empty_default).is_some_and(<[_]>::is_empty));
    assert!(occurrence.members.remove("value").is_some());
    assert_eq!(select_written_route(&occurrence, &empty_default), None);
}

#[cfg(feature = "csharp")]
#[test]
fn issue_192_java_endpoint_projections_coalesce_only_agreeing_routes() {
    let orders = [String::from("/orders")];
    let fallback = [String::from("/fallback")];
    let mut route = Some(orders.as_slice());
    merge_written_route(&mut route, Some(&orders));
    assert_eq!(route, Some(orders.as_slice()));
    merge_written_route(&mut route, Some(&fallback));
    merge_written_route(&mut route, Some(&orders));
    assert_eq!(route, None);

    let mut route = Some(orders.as_slice());
    merge_written_route(&mut route, None);
    assert_eq!(route, None);
}
