use super::*;

pub(super) fn check_service_inventory(
    root: &std::path::Path,
    compiler_receipt: &str,
    witness_bytes: &[u8],
    registration: &serde_json::Value,
) {
    let mut capture = Capture::decode(compiler_receipt).unwrap();
    let project = root.join("pom.xml");
    let runtime = root.join("runtime.json");
    let image = root.join("Orders.class");
    let registry = root.join("registrations.tsv");
    let model = root.join("parent-pom.xml");
    for path in [&project, &runtime, &image, &registry, &model] {
        std::fs::write(path, witness_bytes).unwrap();
    }
    for input in std::iter::once(&capture.source).chain(&capture.inputs) {
        std::fs::write(&input.file_path, witness_bytes).unwrap();
    }
    capture.source.file_path =
        crate::dictionary::path::canonical_identity_key(&capture.source.file_path);
    let hash = crate::cache::content_hash(witness_bytes);
    let witness =
        |path: &std::path::Path| serde_json::json!({"file_path": path, "source_hash": hash});
    let mut registration = registration.clone();
    registration["declaration"]["source"] = serde_json::json!(capture.source.file_path);
    registration["image"] = witness(&image);
    registration["runtime_configuration"] = witness(&runtime);
    capture.project_file =
        Some(crate::dictionary::path::canonical_identity_key(project.to_str().unwrap()).into());
    let observed_project = root.join(".").join("pom.xml");
    capture.evaluated_target = Some(super::receipt::EvaluatedTarget {
        identity: "fixture:main:21".into(),
        sources: vec![capture.source.clone()],
        membership_revision: hash.clone(),
    });
    let build = root.join("build.json");
    let classpath = root.join("compile-classpath.txt");
    let classpath_bytes = b"observed compile classpath";
    std::fs::write(&classpath, classpath_bytes).unwrap();
    let classpath_hash = crate::cache::content_hash(classpath_bytes);
    let compile_classpath =
        serde_json::json!({"file_path": classpath, "source_hash": classpath_hash});
    let build_record = serde_json::json!({
        "schema": 1, "release": 21, "project_file": observed_project, "project_sha256": hash, "target": "fixture:main:21",
        "compile_roots": [root], "sources": [witness(&root.join(".").join(
            std::path::Path::new(&capture.source.file_path).file_name().unwrap()
        ))],
        "archives": capture.inputs,
        "compile_classpath_sha256": classpath_hash,
        "model_inputs": [witness(&model)],
    });
    let inventory = root.join("service-inventory.json");
    let enroll = |capture: &mut Capture,
                  build_record: &serde_json::Value,
                  rows: &[&serde_json::Value]| {
        let build_bytes = serde_json::to_vec(build_record).unwrap();
        std::fs::write(&build, &build_bytes).unwrap();
        let build_observation = serde_json::json!({"file_path": build, "source_hash": crate::cache::content_hash(&build_bytes)});
        let observed = serde_json::json!({
            "schema": 1, "service": "orders", "project": observed_project, "target": "fixture:main:21",
            "membership_revision": hash, "runtime_configuration": witness(&runtime), "compile_roots": [root],
            "registrations": [&registration], "build_observation": build_observation,
            "compile_classpath": compile_classpath,
        });
        let bytes = serde_json::to_vec(&observed).unwrap();
        std::fs::write(&inventory, &bytes).unwrap();
        let deployment = serde_json::to_vec(&serde_json::json!({
            "schema": 1, "service": "orders", "target": "fixture:main:21",
            "compiler_capture_sha256": hash, "registrations": rows,
            "runtime_witnesses": [witness(&registry)],
            "inventory": {"observation": {"file_path": inventory, "source_hash": crate::cache::content_hash(&bytes)}, "registrations": 1},
        })).unwrap();
        let deployment_path =
            std::path::Path::new(&capture.source.file_path).with_extension("deployment.json");
        std::fs::write(&deployment_path, &deployment).unwrap();
        capture.dependency_witnesses = vec![
            serde_json::from_value(build_observation).unwrap(),
            serde_json::from_value(witness(&observed_project)).unwrap(),
            serde_json::from_value(compile_classpath.clone()).unwrap(),
            serde_json::from_value(witness(&model)).unwrap(),
        ];
        capture.deployment = None;
        capture.load_deployment(
            super::receipt::Pin {
                path: deployment_path,
                sha256: Sha256::digest(&deployment).into(),
            },
            &hash,
        );
        assert!(capture.deployment.is_some());
    };
    enroll(&mut capture, &build_record, &[&registration]);
    let owner = capture.source.file_path.clone();
    let mut captures = HashMap::from([(owner.clone(), capture)]);
    let primary = captures.get_mut(&owner).unwrap();
    let deployment_path = std::path::Path::new(&owner).with_extension("deployment.json");
    let deployment_bytes = std::fs::read(&deployment_path).unwrap();
    let deployment_pin = || super::receipt::Pin {
        path: deployment_path.clone(),
        sha256: Sha256::digest(&deployment_bytes).into(),
    };
    primary.deployment = None;
    primary.load_deployment(deployment_pin(), &"0".repeat(64));
    assert!(primary.deployment.is_none());
    let mut changed_deployment = deployment_bytes.clone();
    changed_deployment.push(b'\n');
    std::fs::write(&deployment_path, changed_deployment).unwrap();
    primary.load_deployment(deployment_pin(), &hash);
    assert!(primary.deployment.is_none());
    std::fs::write(&deployment_path, &deployment_bytes).unwrap();
    primary.load_deployment(deployment_pin(), &hash);
    assert!(primary.deployment.is_some());
    let check = |service, limit| {
        verify_service_inventory(
            &captures[&owner],
            &captures,
            service,
            std::num::NonZeroUsize::MIN,
            limit,
        )
    };
    let service = check("orders", 128).unwrap();
    assert!(service.proves_unique_route(
        &serde_json::from_value(registration.clone()).unwrap(),
        &["orders"]
    ));
    assert!(check("other", 128).is_none() && check("orders", 1).is_none());
    let added_source = root.join("target/generated-sources/Added.java");
    std::fs::create_dir_all(added_source.parent().unwrap()).unwrap();
    std::fs::write(&added_source, witness_bytes).unwrap();
    assert!(check("orders", 128).is_none() && !service.membership_guard().unwrap()());
    std::fs::remove_file(&added_source).unwrap();
    assert!(check("orders", 128).is_some() && service.membership_guard().unwrap()());
    std::fs::write(&build, b"changed build observation").unwrap();
    assert!(check("orders", 128).is_none());
    std::fs::write(&build, serde_json::to_vec(&build_record).unwrap()).unwrap();
    std::fs::write(&classpath, b"changed compile classpath").unwrap();
    assert!(check("orders", 128).is_none());
    std::fs::write(&classpath, classpath_bytes).unwrap();
    std::fs::write(&model, b"changed Maven model").unwrap();
    assert!(check("orders", 128).is_none());
    std::fs::write(&model, witness_bytes).unwrap();
    std::fs::write(&registry, b"changed").unwrap();
    assert!(captures[&owner].candidate_inputs_current());
    assert!(
        check("orders", 128).is_none()
            && !captures[&owner].deployment.as_ref().unwrap().is_current()
    );
    std::fs::write(&registry, witness_bytes).unwrap();
    let captured = captures.get_mut(&owner).unwrap();
    let omitted_classpath = captured.dependency_witnesses.remove(2);
    assert!(
        verify_service_inventory(
            &captures[&owner],
            &captures,
            "orders",
            std::num::NonZeroUsize::MIN,
            128,
        )
        .is_none()
    );
    captures
        .get_mut(&owner)
        .unwrap()
        .dependency_witnesses
        .insert(2, omitted_classpath);
    for pointer in [
        "/sources/0/source_hash",
        "/project_sha256",
        "/archives/0/source_hash",
        "/compile_classpath_sha256",
        "/model_inputs/0/source_hash",
    ] {
        let mut contradictory = build_record.clone();
        *contradictory.pointer_mut(pointer).unwrap() = serde_json::json!("0".repeat(64));
        enroll(
            captures.get_mut(&owner).unwrap(),
            &contradictory,
            &[&registration],
        );
        assert!(captures[&owner].candidate_inputs_current());
        assert!(
            verify_service_inventory(
                &captures[&owner],
                &captures,
                "orders",
                std::num::NonZeroUsize::MIN,
                128
            )
            .is_none(),
            "{pointer}"
        );
    }
    let mut different_release = build_record.clone();
    different_release["release"] = serde_json::json!(17);
    enroll(
        captures.get_mut(&owner).unwrap(),
        &different_release,
        &[&registration],
    );
    assert!(
        verify_service_inventory(
            &captures[&owner],
            &captures,
            "orders",
            std::num::NonZeroUsize::MIN,
            128
        )
        .is_none()
    );

    // A target peer without HTTP registrations still contributes to completeness.
    let peer_path = root.join("Peer.java");
    std::fs::write(&peer_path, witness_bytes).unwrap();
    let mut peer_receipt = String::new();
    for line in compiler_receipt.lines() {
        if line.starts_with("source\t") {
            let peer_source = STANDARD.encode(peer_path.to_str().unwrap());
            peer_receipt.push_str(&format!("source\t{peer_source}\t{hash}\n"));
            peer_receipt.push_str(&format!("peer\t{}\t{hash}\n", STANDARD.encode(&owner)));
        } else if line.starts_with("schema\t")
            || line.starts_with("classpath\t")
            || line.starts_with("demand\t")
        {
            peer_receipt.push_str(line);
            peer_receipt.push('\n');
        }
    }
    let mut peer = Capture::decode(&peer_receipt).unwrap();
    let peer_owner = peer.source.file_path.clone();
    let primary = captures.get_mut(&owner).unwrap();
    primary.inputs.push(peer.source.clone());
    peer.project_file = primary.project_file.clone();
    let target = primary.evaluated_target.as_mut().unwrap();
    target.sources.push(peer.source.clone());
    target
        .sources
        .sort_unstable_by(|a, b| a.file_path.cmp(&b.file_path));
    peer.evaluated_target = Some(super::receipt::EvaluatedTarget {
        identity: target.identity.clone(),
        sources: target.sources.clone(),
        membership_revision: target.membership_revision.clone(),
    });
    let mut multi_source_build = build_record;
    multi_source_build["sources"]
        .as_array_mut()
        .unwrap()
        .push(witness(&peer_path));
    enroll(primary, &multi_source_build, &[&registration]);
    enroll(&mut peer, &multi_source_build, &[]);
    let verified = |captures: &HashMap<String, Capture>| {
        verify_service_inventory(
            &captures[&owner],
            captures,
            "orders",
            std::num::NonZeroUsize::MIN,
            128,
        )
    };
    assert!(verified(&captures).is_none());
    captures.insert(peer_owner, peer);
    let complete = verified(&captures).unwrap();
    let registered: super::http::JvmRegistration =
        serde_json::from_value(registration.clone()).unwrap();
    assert_ne!(
        complete.partition_revision(registered.method, Some(1)),
        Some("empty")
    );
    assert_eq!(
        complete.partition_revision(registered.method, Some(2)),
        Some("empty")
    );
    assert_eq!(
        complete.partition_revision(registered.method, None),
        Some("empty")
    );
    assert!(complete.proves_unique_route(&registered, &["orders"]));
    std::fs::write(&peer_path, b"changed peer source").unwrap();
    assert!(verified(&captures).is_none());
}
