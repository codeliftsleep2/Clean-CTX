use super::*;
use crate::{
    compression::Fidelity,
    ir::{binary_wire, compiler::CompiledIR},
};
use serde_json::json;
use std::path::Path;

fn receipt(
    owner: &str,
    input: &Path,
    method: &str,
    empty_revision: &str,
) -> DurableHttpObservation {
    let hash = crate::cache::content_hash(b"fixture");
    let declaration = json!({"source":input,"source_hash":hash,"start":0,"end":7,"name":"Handle","kind":"method"});
    let origin = json!({"namespace":"example","revision":1,"rule":"rule","descriptor_revision":1});
    let claim = |output| json!({"package":"fixture","export":"Fixture","slot":"http","output":output,"claim":"GET","origins":[origin]});
    let partition = |arity, revision| {
        json!({"key":{
        "workspace":input.parent().unwrap(), "project_file":input.with_extension("csproj"),
        "target_framework":"net8.0", "configuration":"Debug", "runtime_identifier":null,
        "service":"orders", "domain_revision":1, "method":method, "arity":arity,
    }, "revision":revision})
    };
    serde_json::from_value(json!({
        "authority":{"generation":"test","revision":"authority 1","source_sha256":hash},
        "observation":{
            "binding":{"consumer":{"source":owner,"source_hash":hash,"start":0,"end":7},
                "destination":declaration,"project":input.with_extension("csproj"),"service":"orders","domain_revision":1},
            "binding_revision":"binding 1",
            "consumer_claim":claim(json!({"http_consumer_to_endpoint":{"domain_revision":1,"destination":"declaration"}})),
            "consumer_client_type":declaration,"consumer_framework_version":"20.0.0",
            "consumer_manifest":input,"consumer_manifest_hash":hash,
            "receiver":[0,1],"method_argument":null,"path_argument":[2,6],
            "deployment":{
                "registration":{"service":"orders","registration":{"operation":"Fixture::Handle()","assembly_identity":"Fixture","assembly_hash":hash,
                    "module_mvid":"fixture-mvid","method_token":100663297,"http_methods":[method],"route_template":"/orders"}},
                "endpoint_claims":[claim(json!({"http_endpoint":{"domain_revision":1}}))],"authority_inputs":[],
                "attribute":{"source":input,"source_hash":hash,"start":0,"end":1,"type":"Fixture","assembly":input,
                    "assembly_identity":"Fixture Ref","assembly_hash":hash},
                "reference_owner":{"package":{"id":"Fixture","resolved_version":"8.0.0"}},"image_path":input
            },
            "partitions":[partition(Some(1),"qualified"),partition(None,empty_revision)]
        }
    })).unwrap()
}

#[test]
fn issue_192_http_restore_receipt_requires_current_binding_authority_and_partitions() {
    let root = tempfile::tempdir().unwrap();
    let owner = root.path().join("caller.ts");
    let input = root.path().join("backend.cs");
    let original = receipt(owner.to_str().unwrap(), &input, "GET", "empty");
    let encoded = serde_json::to_value(&original).unwrap();
    let mut current = encoded.clone();
    current["authority"]["generation"] = json!("unrelated graph publication");
    assert!(original.reproved_by(&serde_json::from_value(current).unwrap()));
    for (pointer, replacement) in [
        ("/authority/revision", json!("changed contract")),
        ("/observation/binding_revision", json!("changed binding")),
        ("/observation/consumer_claim/origins/0/revision", json!(2)),
        (
            "/observation/deployment/registration/registration/method_token",
            json!(100663298),
        ),
        (
            "/observation/partitions/1/revision",
            json!("candidate inserted"),
        ),
    ] {
        let mut current = encoded.clone();
        *current.pointer_mut(pointer).unwrap() = replacement;
        assert!(
            !original.reproved_by(&serde_json::from_value(current).unwrap()),
            "{pointer}"
        );
    }
}

#[test]
fn issue_192_durable_http_empty_partition_retires_only_subscribers_and_rolls_back() {
    let mut store = SqliteStore::open(Path::new(":memory:")).unwrap();
    let root = tempfile::tempdir().unwrap();
    let input = root.path().join("input.cs");
    std::fs::write(&input, "fixture").unwrap();
    let mut save = |name| {
        let path = root.path().join(name);
        std::fs::write(&path, "fixture").unwrap();
        let owner = path.to_str().unwrap();
        let hash = crate::cache::content_hash(b"fixture");
        let context = store
            .save_context_with_semantic_dependencies(
                owner,
                Fidelity::High,
                "",
                &binary_wire::encode(&CompiledIR {
                    file_id: owner.into(),
                    version: 1,
                    instructions: Vec::new(),
                }),
                &hash,
                1,
                &[],
                &[],
                0,
                0,
            )
            .unwrap();
        (owner.to_owned(), context)
    };
    let (first, first_id) = save("first.ts");
    let (unrelated, unrelated_id) = save("unrelated.ts");
    let (replacement, replacement_id) = save("replacement.ts");
    store.initialize_partition_subscriptions().unwrap();
    let other_domain =
        crate::layers::meta::semantic_partition::subscription_key("messaging", &"fixture").unwrap();
    store
        .replace_partition_subscriptions(
            &first_id,
            1,
            "messaging",
            [
                Ok((other_domain.clone(), "old")),
                Ok((other_domain.clone(), "old")),
            ],
        )
        .unwrap();
    let conflicting = store.replace_partition_subscriptions(
        &first_id,
        1,
        "messaging",
        [
            Ok((other_domain.clone(), "new")),
            Ok((other_domain.clone(), "other")),
        ],
    );
    assert_eq!(
        conflicting.unwrap_err().to_string(),
        "Competing revisions for one partition subscription"
    );
    let wrong_domain =
        crate::layers::meta::semantic_partition::subscription_key("http", &"fixture").unwrap();
    assert!(
        store
            .replace_partition_subscriptions(&first_id, 1, "messaging", [Ok((wrong_domain, "new"))])
            .is_err()
    );
    assert_eq!(
        store
            .stale_partition_checkpoints(&[(other_domain.clone(), "new")].into())
            .unwrap(),
        [(first_id.clone(), 1)].into()
    );
    let read = |context: &str| {
        let snapshot: String = store
            .conn
            .query_row(
                "SELECT edges_json FROM semantic_edge_snapshots WHERE context_id = ?1",
                [context],
                |row| row.get(0),
            )
            .unwrap();
        serde_json::from_str::<DurableSemanticSnapshot>(&snapshot).unwrap()
    };
    store
        .record_http_observations(
            &first,
            &first,
            &[receipt(&first, &input, "GET", "empty")],
            None,
            &|| true,
        )
        .unwrap();
    store
        .record_http_observations(
            &unrelated,
            &unrelated,
            &[receipt(&unrelated, &input, "POST", "empty")],
            None,
            &|| true,
        )
        .unwrap();
    let proposed = receipt(&replacement, &input, "GET", "contains unqualified route");
    let mut graph = crate::workspace::index::WorkspaceIndex::new();
    let hash = crate::cache::content_hash(b"fixture");
    for owner in [&first, &unrelated, &replacement] {
        graph.replace_semantic_projection(
            owner,
            Vec::new(),
            crate::workspace::index::SemanticFidelity::High,
            hash.clone(),
        );
    }
    graph.reconcile_http_observations(&first, &hash, &[receipt(&first, &input, "GET", "empty")]);
    graph.reconcile_http_observations(
        &unrelated,
        &hash,
        &[receipt(&unrelated, &input, "POST", "empty")],
    );
    std::fs::write(&replacement, "changed during publication").unwrap();
    assert!(
        store
            .record_http_observations(
                &replacement,
                &replacement,
                std::slice::from_ref(&proposed),
                None,
                &|| true,
            )
            .is_err()
    );
    assert_eq!(read(&first_id).http_observations.len(), 1);
    assert!(read(&replacement_id).http_observations.is_empty());
    std::fs::write(&replacement, "fixture").unwrap();
    let stale_generation = store
        .record_http_observations(
            &replacement,
            &replacement,
            std::slice::from_ref(&proposed),
            None,
            &|| false,
        )
        .unwrap_err();
    assert_eq!(
        stale_generation.to_string(),
        "Semantic partition authority changed before commit"
    );
    assert_eq!(read(&first_id).http_observations.len(), 1);
    assert!(read(&replacement_id).http_observations.is_empty());
    let current = read(&first_id);
    let mut inconsistent = serde_json::to_value(&current).unwrap();
    inconsistent["version"] = json!(2);
    let replace_snapshot = |json: String| {
        store
            .conn
            .execute(
                "UPDATE semantic_edge_snapshots SET edges_json = ?1 WHERE context_id = ?2",
                params![json, first_id],
            )
            .unwrap();
    };
    replace_snapshot(inconsistent.to_string());
    let invalid_checkpoint = store
        .record_http_observations(
            &replacement,
            &replacement,
            std::slice::from_ref(&proposed),
            None,
            &|| true,
        )
        .unwrap_err();
    assert_eq!(
        invalid_checkpoint.to_string(),
        "inconsistent owner checkpoint for partition retirement"
    );
    assert_eq!(read(&first_id).http_observations.len(), 1);
    assert!(read(&replacement_id).http_observations.is_empty());
    replace_snapshot(serde_json::to_string(&current).unwrap());
    let (_, retired) = store
        .record_http_observations(&replacement, &replacement, &[proposed], None, &|| true)
        .unwrap();
    graph.retire_http_observations(&retired);
    assert_eq!(graph.http_observation_count(&first), 0);
    assert_eq!(graph.http_observation_count(&unrelated), 1);
    graph.retire_http_witnesses_in_root(root.path().join("unrelated-folder").to_str().unwrap());
    assert_eq!(graph.http_observation_count(&unrelated), 1);
    graph.retire_http_file_witness(input.to_str().unwrap(), Some(&hash));
    assert_eq!(graph.http_observation_count(&unrelated), 1);
    graph.retire_http_file_witness(input.to_str().unwrap(), Some("new revision"));
    assert_eq!(graph.http_observation_count(&unrelated), 0);
    assert!(graph.has_current_semantic_projection(
        &unrelated,
        crate::workspace::index::SemanticFidelity::High,
        &hash
    ));
    graph.reconcile_http_observations(
        &unrelated,
        &hash,
        &[receipt(&unrelated, &input, "POST", "empty")],
    );
    graph.retire_http_witnesses_in_root(root.path().to_str().unwrap());
    assert_eq!(graph.http_observation_count(&unrelated), 0);
    assert!(read(&first_id).http_observations.is_empty());
    let changed_other_domain = [(other_domain, "new")].into();
    assert_eq!(
        store
            .stale_partition_checkpoints(&changed_other_domain)
            .unwrap(),
        [(first_id.clone(), 1)].into()
    );
    assert_eq!(read(&unrelated_id).http_observations.len(), 1);
    assert_eq!(read(&replacement_id).http_observations.len(), 1);
    let other_domain_refresh = PartitionRefresh {
        revisions: changed_other_domain
            .into_iter()
            .map(|(key, revision)| (key, revision.to_owned()))
            .collect(),
        witnesses: Vec::new(),
    };
    assert!(
        store
            .apply_partition_refresh(&other_domain_refresh, &|| true)
            .is_err()
    );
    assert_eq!(read(&replacement_id).http_observations.len(), 1);
    let empty_again = receipt(&replacement, &input, "GET", "empty");
    let refresh = PartitionRefresh {
        revisions: empty_again
            .partition_subscriptions()
            .map(|subscription| {
                let (key, revision) = subscription.unwrap();
                (key, revision.to_owned())
            })
            .collect(),
        witnesses: vec![SemanticDependency::current(input.to_str().unwrap().into())],
    };
    std::fs::write(&input, "changed partition witness").unwrap();
    let observed: PartitionRevisions<'_> = refresh
        .revisions
        .iter()
        .map(|(key, revision)| (key.clone(), revision.as_str()))
        .collect();
    let stale_refresh = store
        .apply_partition_refresh(&refresh, &|| true)
        .unwrap_err();
    assert_eq!(
        stale_refresh.to_string(),
        "HTTP partition witnesses changed before retirement commit"
    );
    assert_eq!(read(&replacement_id).http_observations.len(), 1);
    assert_eq!(read(&unrelated_id).http_observations.len(), 1);
    assert_eq!(
        store.stale_partition_checkpoints(&observed).unwrap(),
        [(replacement_id.clone(), 1)].into()
    );
    std::fs::write(&input, "fixture").unwrap();
    let stale_authority = store
        .apply_partition_refresh(&refresh, &|| false)
        .unwrap_err();
    assert_eq!(
        stale_authority.to_string(),
        "Semantic partition authority changed before commit"
    );
    assert_eq!(read(&replacement_id).http_observations.len(), 1);
    assert_eq!(read(&unrelated_id).http_observations.len(), 1);
    assert_eq!(
        store.stale_partition_checkpoints(&observed).unwrap(),
        [(replacement_id.clone(), 1)].into(),
    );
    store.apply_partition_refresh(&refresh, &|| true).unwrap();
    assert!(read(&replacement_id).http_observations.is_empty());
    assert!(
        store
            .stale_partition_checkpoints(&observed)
            .unwrap()
            .is_empty()
    );
    assert_eq!(read(&unrelated_id).http_observations.len(), 1);

    let mut malformed = serde_json::to_value(read(&unrelated_id)).unwrap();
    let mut sibling = malformed["http_observations"][0].clone();
    sibling["observation"]["binding"]["consumer"]["start"] = json!(1);
    let expected_sibling: DurableHttpObservation = serde_json::from_value(sibling.clone()).unwrap();
    malformed["http_observations"][0]["observation"]["partitions"] = json!("unsupported");
    malformed["http_observations"]
        .as_array_mut()
        .unwrap()
        .push(sibling);
    store
        .conn
        .execute(
            "UPDATE semantic_edge_snapshots SET edges_json = ?1 WHERE context_id = ?2",
            params![malformed.to_string(), unrelated_id],
        )
        .unwrap();
    let restored = store
        .load_durable_context(&unrelated, None)
        .unwrap()
        .unwrap();
    assert_eq!(restored.source_hash, crate::cache::content_hash(b"fixture"));
    assert_eq!(restored.http_observations.len(), 1);
    assert!(expected_sibling.reproved_by(&restored.http_observations[0]));
}
