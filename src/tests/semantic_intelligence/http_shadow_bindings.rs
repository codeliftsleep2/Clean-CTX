use super::*;
#[cfg(all(feature = "csharp", feature = "dotnet"))]
#[test]
fn issue_192_http_reference_receipt_checks_produced_occurrence_and_assembly_revision() {
    use crate::dotnet_meta::semantic::aspnet_http::tests::compile_orders;
    use serde_json::json;
    let root = tempfile::tempdir().unwrap();
    let artifact = compile_orders(root.path());
    let units = std::slice::from_ref(artifact.csharp_resolution_unit().unwrap());
    let classes = crate::ir::csharp_resolution::resolve_compilation_units(
        units,
        &crate::dotnet_meta::semantic::known_csharp_type_identities(),
    );
    let endpoints = artifact.csharp_http_endpoint_facts(&classes);
    let fact = endpoints
        .iter()
        .find(|fact| fact.action.name == "Read")
        .unwrap();
    let owner = artifact.canonical_owner();
    let peer = root.path().join("Peer.cs");
    std::fs::write(&peer, b"class Peer {}").unwrap();
    let assembly = root.path().join("Mvc.Core.dll");
    std::fs::write(&assembly, b"reference image").unwrap();
    let output = root.path().join("Orders.dll");
    std::fs::write(&output, b"application image").unwrap();
    let project_file = root.path().join("Orders.csproj");
    std::fs::write(&project_file, "<Project />").unwrap();
    let operation = "Example.Orders::Read(System.Int32)";
    let identity = "Orders, Version=1.0.0.0";
    let evidence_file = root.path().join("deployment.json");
    std::fs::write(&evidence_file, "{}").unwrap();
    std::fs::write(&evidence_file, "{}").unwrap();
    let evaluated = json!({
        "Properties": {"TargetFramework":"net8.0","TargetPath":output,"MSBuildProjectFullPath":project_file},
        "Items": {
            "Compile":[{"FullPath":owner}],
            "ReferencePath":[{
                "FullPath":assembly,
                "FrameworkReferenceName":"Microsoft.AspNetCore.App",
                "FrameworkReferenceVersion":"8.0.12",
                "NuGetPackageId":"Microsoft.AspNetCore.App.Ref",
                "NuGetPackageVersion":"8.0.12"
            }]
        }
    });
    let receipt = json!({
        "source":owner,
        "source_hash":fact.action.source_hash,
        "start":fact.attribute.start_byte,
        "end":fact.attribute.end_byte,
        "type":fact.attribute_identity,
        "assembly":assembly,
        "assembly_identity":"Mvc.Core, Version=8.0.0.0",
        "assembly_hash":crate::cache::content_hash(b"reference image"),
        "operation":operation,
        "action_start":fact.action.start,
        "action_end":fact.action.end,
        "application_assembly":identity,
    });
    let log = json!({
        "version":"2.1.0",
        "runs":[{"results":[
            {"ruleId":"CCTX0192","message":{"text":receipt.to_string()}},
            {"ruleId":"CCTX0193","message":{"text":json!({
                "assembly":identity,
                "sources":[
                    {"path":owner,"hash":fact.action.source_hash},
                    {"path":peer,"hash":crate::cache::content_hash(b"class Peer {}")},
                ],
                "references":[{"path":assembly,"hash":crate::cache::content_hash(b"reference image")}],
            }).to_string()}}
        ]}]
    });
    let deployment = json!({
        "schema":1,
        "service":"orders",
        "observed_endpoints":1,
        "runtime":{
            "framework_description":".NET 8.0.99",
            "mvc_assembly_identity":"Mvc.Core, Version=8.0.0.0",
            "mvc_informational_version":"8.0.99"
        },
        "service_image":{
            "assembly_identity":identity,
            "assembly_hash":crate::cache::content_hash(b"application image"),
            "module_mvid":"fixture service image"
        },
        "registrations":[{
            "operation":operation,
            "assembly_identity":identity,
            "assembly_hash":crate::cache::content_hash(b"application image"),
            "module_mvid":"16a18976-83ec-4a50-a977-2ce28a094982",
            "method_token":100663297,
            "http_methods":["GET","POST"],
            "route_template":"/orders/{id}",
        }]
    });
    let evaluated_file = root.path().join("evaluated.json");
    let symbols_file = root.path().join("symbols.sarif");
    let pin = |path: &std::path::Path, content: &serde_json::Value| {
        use sha2::{Digest, Sha256};
        let bytes = serde_json::to_vec(content).unwrap();
        std::fs::write(path, &bytes).unwrap();
        PinnedSymbolLog {
            path: path.to_owned(),
            sha256: Sha256::digest(&bytes).into(),
        }
    };
    endpoint_claim_retirement::check_new_endpoint_identity(&artifact, &classes, &evaluated, &log, receipt.clone());
    let evaluated_pin = pin(&evaluated_file, &evaluated);
    let enrolled = load_references(
        Some(ReferenceEnrollment {
            path: evaluated_pin.path,
            sha256: evaluated_pin.sha256,
            symbols: Some(pin(&symbols_file, &log)),
            deployment: Some(pin(&evidence_file, &deployment)),
            compiled_image: Some(PinnedSymbolLog {
                path: root.path().join("Other.dll"),
                sha256: [0; 32],
            }),
            build_inputs: Vec::new(),
        }),
        std::num::NonZeroUsize::new(8).unwrap(),
    )
    .unwrap()
    .unwrap();
    assert!(enrolled.deployment.is_none());
    assert!(enrolled.bind(owner, fact, &mut HashMap::new()).is_some());
    let registrations = super::deployment::Deployment::decode(
        deployment.to_string().as_bytes(),
        std::num::NonZeroUsize::new(8).unwrap(),
    )
    .unwrap();
    let output_hash = crate::cache::content_hash(b"application image");
    assert!(registrations.complete_for_image("orders", identity, &output_hash));
    assert!(!registrations.complete_for_image("other", identity, &output_hash));
    let mut empty_inventory = deployment.clone();
    empty_inventory["observed_endpoints"] = json!(0);
    empty_inventory["registrations"] = json!([]);
    let empty = super::deployment::Deployment::decode(
        empty_inventory.to_string().as_bytes(),
        std::num::NonZeroUsize::new(8).unwrap(),
    )
    .unwrap();
    assert!(empty.complete_for_image("orders", identity, &output_hash));
    assert_ne!(
        registrations.partition_revision((Method::Get, Some(2))),
        empty.partition_revision((Method::Get, Some(2)))
    );
    assert_eq!(
        registrations.partition_revision((Method::Put, Some(2))),
        empty.partition_revision((Method::Put, Some(2)))
    );
    assert!(!empty.unique_registered_route(operation, Method::Get, &["orders", "42"]));
    let witness = registrations
        .unique_registration(operation, Method::Get, &["orders", "42"])
        .unwrap();
    let witness = serde_json::to_value(witness).unwrap();
    assert_eq!(witness["service"], "orders");
    assert_eq!(witness["registration"], deployment["registrations"][0]);
    assert_eq!(witness["runtime"], deployment["runtime"]);
    let evidence = ReferenceEvidence {
        evaluated: EvaluatedReferences::decode(evaluated.to_string().as_bytes()).unwrap(),
        inputs: [&project_file]
            .into_iter()
            .map(|path| {
                crate::layers::meta::semantic::SemanticDependency::current(
                    path.to_str().unwrap().into(),
                )
            })
            .collect(),
        runtime_inputs: [&evidence_file, &output]
            .into_iter()
            .map(|path| {
                crate::layers::meta::semantic::SemanticDependency::current(
                    path.to_str().unwrap().into(),
                )
            })
            .collect(),
        symbols: Some(AttributeReferences::decode(log.to_string().as_bytes()).unwrap()),
        deployment: Some(
            deployment::Deployment::decode(
                deployment.to_string().as_bytes(),
                std::num::NonZeroUsize::new(8).unwrap(),
            )
            .unwrap(),
        ),
    };
    assert!(
        evidence
            .deployment
            .as_ref()
            .unwrap()
            .unique_registered_route(operation, Method::Get, &["orders", "42"],)
    );
    let decode = |manifest: &serde_json::Value| {
        deployment::Deployment::decode(
            manifest.to_string().as_bytes(),
            std::num::NonZeroUsize::new(8).unwrap(),
        )
        .unwrap()
    };
    let mut changed_inventory = deployment;
    changed_inventory["observed_endpoints"] = json!(2);
    assert!(!decode(&changed_inventory).unique_registered_route(
        operation,
        Method::Get,
        &["orders", "42"],
    ));
    let mut competitor = changed_inventory["registrations"][0].clone();
    competitor["operation"] = json!("Example.Other::Read(System.Int32)");
    competitor["route_template"] = json!("/ORDERS/{id}");
    changed_inventory["registrations"]
        .as_array_mut()
        .unwrap()
        .push(competitor);
    assert!(!decode(&changed_inventory).unique_registered_route(
        operation,
        Method::Get,
        &["orders", "42"],
    ));
    assert!(!evidence.deployment.as_ref().unwrap().proves_operation(
        "orders",
        operation,
        identity,
        &crate::cache::content_hash(b"application image"),
        Method::Get,
        &crate::layers::meta::http::RouteShape::from_written("/different/{id}"),
    ));
    let mut verified = HashMap::new();
    let bound = evidence.bind(owner, fact, &mut verified).unwrap();
    assert_eq!(bound.target, "net8.0");
    assert!(
        matches!(bound.ownership, ReferenceOwner::FrameworkPack { pack_version, .. }
        if pack_version == "8.0.12")
    );
    assert_eq!(verified.len(), 1);
    assert!(evidence.bind(owner, fact, &mut verified).is_some());
    assert_eq!(verified.len(), 1);
    let project = crate::dictionary::path::canonical_identity_key(project_file.to_str().unwrap());
    let mut binding = Binding {
        consumer: CanonicalInvocation {
            source: root.path().join("client.ts"),
            source_hash: "consumer revision".into(),
            start: 0,
            end: 10,
        },
        destination: fact.action.clone(),
        project: project.into(),
        service: "orders".into(),
        domain_revision: 1,
    };
    let mut checked = None;
    let evaluated_project = evidence
        .evaluated
        .project_sources(&binding.project, owner)
        .unwrap();
    assert!(
        evidence
            .complete_partition_witnesses(&binding, evaluated_project, &mut verified, &mut checked)
            .is_some()
    );
    let absent = root.path().join("MissingFromCompilation.cs");
    std::fs::write(&absent, "class MissingFromCompilation {}").unwrap();
    let expected_sources = [owner.to_owned(), absent.to_str().unwrap().to_owned()].into();
    assert!(!evidence.symbols.as_ref().unwrap().compilation_current(
        identity,
        &expected_sources,
        evidence.inputs.iter().chain(&evidence.runtime_inputs),
        &mut HashMap::new(),
        &mut None,
    ));
    let mut package = crate::semantic_intelligence::catalog::builtin_roles(
        "aspnet",
        "Microsoft.AspNetCore.App",
        "aspnet:http-endpoint",
        &[(fact.attribute_identity.as_str(), "GET")],
    );
    package.descriptors[0].output = Output::HttpEndpoint { domain_revision: 1 };
    package.rules[0].recognition[0].push(crate::semantic_intelligence::catalog::model::Condition {
        atom: Atom::ExactVersion("8.0.12".into()),
        negated: false,
    });
    let limit = std::num::NonZeroUsize::new(8).unwrap();
    let mut revised = package.clone();
    revised.revision += 1;
    revised.rules[0].claim = "POST".into();
    let mut competing = package.clone();
    competing.descriptors[0].name = "aspnet:alternate-endpoint".into();
    let mut contrary = competing.rules[0].clone();
    contrary.id.push_str("-contrary");
    contrary.descriptor = competing.descriptors[0].name.clone();
    contrary.claim = "POST".into();
    competing.descriptors.push(package.descriptors[0].clone());
    competing.rules.push(contrary);
    let compile_endpoint_plan = |definition| {
        crate::semantic_intelligence::catalog::Plan::compile(
            [definition, crate::semantic_intelligence::catalog::http_domain_fixture(1)],
            limit,
            limit,
            |claim| Some(claim.to_owned()),
        )
        .unwrap()
    };
    endpoint_claim_retirement::check_other_endpoint_version(&evidence, &binding, fact, competing.clone(), compile_endpoint_plan);
    let mut equivalent = competing.clone();
    equivalent.rules[1].claim = package.rules[0].claim.clone();
    let conflict = compile_endpoint_plan(competing);
    assert!(evidence.deployment_matches(
        &conflict, &binding, fact, (Method::Get, &["orders", "42"]),
        &mut verified, &mut checked,
    ).is_none());
    let plan = compile_endpoint_plan(equivalent);
    let proof = evidence
        .deployment_matches(
            &plan,
            &binding,
            fact,
            (Method::Get, &["orders", "42"]),
            &mut verified,
            &mut checked,
        )
        .unwrap();
    let legacy = match &proof {
        DeploymentProof::Clr(legacy) => legacy,
        #[cfg(feature = "java")]
        DeploymentProof::Jvm(_) => panic!("the CLR capture must produce the legacy proof"),
    };
    assert_eq!(legacy.endpoint_claims.len(), 2);
    endpoint_claim_retirement::check_endpoint_claim_retirement(&proof, package, compile_endpoint_plan);
    let legacy_bytes = serde_json::to_vec(legacy).unwrap();
    assert_eq!(serde_json::to_vec(&proof).unwrap(), legacy_bytes);
    let restored: DeploymentProof = serde_json::from_slice(&legacy_bytes).unwrap();
    assert_eq!(restored, proof);
    #[cfg(feature = "java")]
    {
        let image = crate::layers::meta::semantic::SemanticDependency {
            file_path: "Orders.class".into(),
            source_hash: Some("a".repeat(64)),
        };
        let jvm = DeploymentProof::Jvm(Box::new(JvmDeploymentProof {
            jvm_registration: JvmRegistration {
                declaration: binding.destination.clone(),
                binary_owner: "Orders".into(),
                method_name: "read".into(),
                descriptor: "(I)Ljava/lang/String;".into(),
                method: Method::Get,
                route_template: "/orders/{id}".into(),
                image: image.clone(),
                runtime_configuration: image,
            },
            endpoint_claims: legacy.endpoint_claims.clone(),
            authority_inputs: vec![crate::layers::meta::semantic::SemanticDependency {
                file_path: "runtime-classpath.txt".into(),
                source_hash: Some("c".repeat(64)),
            }],
        }));
        let serialized = serde_json::to_value(&jvm).unwrap();
        let restored: DeploymentProof = serde_json::from_value(serialized.clone()).unwrap();
        assert!(jvm.reproved_by(&restored));
        assert!(!jvm.reproved_by(&proof));
        for field in ["image", "runtime_configuration"] {
            let mut stale = serialized.clone();
            stale["jvm_registration"][field]["source_hash"] = serde_json::json!("b".repeat(64));
            let stale = serde_json::from_value(stale).unwrap();
            assert!(!jvm.reproved_by(&stale), "{field} revision changed");
        }
        let mut stale_classpath = serialized.clone();
        stale_classpath["authority_inputs"][0]["source_hash"] = serde_json::json!("d".repeat(64));
        let stale_classpath = serde_json::from_value(stale_classpath).unwrap();
        assert!(!jvm.reproved_by(&stale_classpath));
        let mut ambiguous = serialized;
        ambiguous["registration"] = serde_json::to_value(&legacy.registration).unwrap();
        assert!(serde_json::from_value::<DeploymentProof>(ambiguous).is_err());
    }
    let mut member_recipe = revised.clone();
    member_recipe.rules[0].claim = r#"{"method":"GET","path_members":["path"]}"#.into();
    let member_plan = crate::semantic_intelligence::catalog::Plan::compile(
        [
            member_recipe,
            crate::semantic_intelligence::catalog::http_domain_fixture(1),
        ],
        limit,
        limit,
        |claim| Some(claim.to_owned()),
    )
    .unwrap();
    assert!(
        evidence
            .deployment_matches(
                &member_plan,
                &binding,
                fact,
                (Method::Get, &["orders", "42"]),
                &mut verified,
                &mut checked,
            )
            .is_none()
    );
    let revised_plan = crate::semantic_intelligence::catalog::Plan::compile(
        [
            revised,
            crate::semantic_intelligence::catalog::http_domain_fixture(1),
        ],
        limit,
        limit,
        |claim| Some(claim.to_owned()),
    )
    .unwrap();
    assert_eq!(
        revised_plan.http_endpoint_method("POST"),
        Some(Method::Post)
    );
    endpoint_claim_retirement::check_installed_method(&evidence, &revised_plan, &binding, fact, evaluated_project.sources, true);
    let native = evidence
        .bind_occurrence(
            owner,
            &fact.action.source_hash,
            fact.attribute,
            fact.attribute_identity.as_str(),
            (fact.action.start, fact.action.end),
            &mut verified,
        )
        .unwrap();
    for (plan, expected) in [(&plan, Method::Get), (&revised_plan, Method::Post)] {
        let projected = crate::dotnet_meta::semantic::aspnet_http::project_with_verbs(
            &classes, owner, artifact.source_hash(), artifact.source_snapshot(),
            |_, identity, attribute| {
                (attribute.span == fact.attribute).then_some(())?;
                let slot = endpoint::method_slots(plan, identity).next()?;
                endpoint::evaluate(plan, identity, slot, Some(&native)).ok()?.1
            },
        );
        let [projected] = projected.as_slice() else { panic!("expected one catalog projection") };
        assert_eq!(projected.method, expected);
        assert_eq!(projected.action, fact.action);
        assert_eq!(projected.template, fact.template);
    }
    assert!(evidence.bind(owner, fact, &mut verified).is_some());
    assert!(
        evidence
            .deployment_matches(
                &revised_plan,
                &binding,
                fact,
                (Method::Get, &["orders", "42"]),
                &mut verified,
                &mut checked
            )
            .is_none()
    );
    let bound_project = std::mem::replace(
        &mut binding.project,
        project_file.with_file_name("Different.csproj"),
    );
    assert!(
        evidence
            .deployment_matches(
                &plan,
                &binding,
                fact,
                (Method::Get, &["orders", "42"]),
                &mut verified,
                &mut checked
            )
            .is_none()
    );
    binding.project = bound_project;
    assert!(
        evidence
            .deployment_matches(
                &plan,
                &binding,
                fact,
                (Method::Get, &["different-route", "42"]),
                &mut verified,
                &mut checked
            )
            .is_none()
    );
    assert!(
        evidence
            .deployment_matches(
                &plan,
                &binding,
                fact,
                (Method::Post, &["orders", "42"]),
                &mut verified,
                &mut checked
            )
            .is_none()
    );
    binding.service = "different-service".into();
    assert!(
        evidence
            .deployment_matches(
                &plan,
                &binding,
                fact,
                (Method::Get, &["orders", "42"]),
                &mut verified,
                &mut checked
            )
            .is_none()
    );
    binding.service = "orders".into();
    std::fs::write(&peer, b"class Changed {}").unwrap();
    assert!(
        evidence
            .deployment_matches(
                &plan,
                &binding,
                fact,
                (Method::Get, &["orders", "42"]),
                &mut HashMap::new(),
                &mut None
            )
            .is_none()
    );
    std::fs::write(peer, b"class Peer {}").unwrap();
    std::fs::write(&evidence_file, "superseded capture").unwrap();
    endpoint_claim_retirement::check_installed_method(&evidence, &revised_plan, &binding, fact, evaluated_project.sources, false);
    assert!(evidence.bind(owner, fact, &mut HashMap::new()).is_some());
    assert!(
        evidence
            .complete_partition_witnesses(
                &binding,
                evaluated_project,
                &mut HashMap::new(),
                &mut None,
            )
            .is_none()
    );
    assert!(
        evidence
            .deployment_matches(
                &plan,
                &binding,
                fact,
                (Method::Get, &["orders", "42"]),
                &mut HashMap::new(),
                &mut None,
            )
            .is_none()
    );
    std::fs::write(evidence_file, "{}").unwrap();
    std::fs::write(output, b"changed application image").unwrap();
    assert!(evidence.bind(owner, fact, &mut HashMap::new()).is_some());
    assert!(
        evidence
            .deployment_matches(
                &plan,
                &binding,
                fact,
                (Method::Get, &["orders", "42"]),
                &mut HashMap::new(),
                &mut None
            )
            .is_none()
    );
    std::fs::write(&assembly, b"changed reference image").unwrap();
    assert!(evidence.bind(owner, fact, &mut HashMap::new()).is_none());
}
use crate::workspace::scope::WorkspaceScope;

#[test]
fn semantic_http_shadow_binding_is_exact_scoped_and_unique() {
    let workspace = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let project = root.join("server");
    std::fs::create_dir(&project).unwrap();
    let scope = WorkspaceScope::new(root.to_str(), &[]).unwrap();
    let consumer = CanonicalInvocation {
        source: root.join("client.ts"),
        source_hash: "client-revision".into(),
        start: 10,
        end: 25,
    };
    let binding = || Binding {
        consumer: consumer.clone(),
        destination: CanonicalDeclaration {
            source: project.join("Api.cs"),
            source_hash: "server-revision".into(),
            start: 30,
            end: 55,
            name: "Handle".into(),
            kind: "method_declaration".into(),
        },
        project: project.clone(),
        service: "orders".into(),
        domain_revision: 3,
    };
    let pinned = Bindings::admit(vec![binding()], &scope).unwrap();
    assert_eq!(
        pinned.get(&consumer, 3).unwrap().binding.destination,
        binding().destination
    );
    let mut edited = consumer.clone();
    edited.source_hash.push_str("-edited");
    assert!(pinned.get(&edited, 3).is_none());
    assert!(pinned.get(&consumer, 4).is_none());
    assert!(Bindings::admit(vec![binding(), binding()], &scope).is_none());

    let mut outside = binding();
    outside.destination.source = other.path().join("Api.cs");
    assert!(Bindings::admit(vec![outside], &scope).is_none());
    let mut foreign_project = binding();
    foreign_project.destination.source = root.join("DifferentProject.cs");
    assert!(Bindings::admit(vec![foreign_project], &scope).is_none());
}

#[cfg(all(feature = "csharp", feature = "dotnet"))]
#[path = "http_endpoint_claim_retirement.rs"]
mod endpoint_claim_retirement;
