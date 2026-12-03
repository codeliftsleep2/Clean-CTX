//! Real registered public dispatcher; no synthetic serialization-only adapter.
use super::*;

#[test]
fn e7_r2_public_selection_channels_and_semantic_rule_are_independent() {
    let root = fixture();
    let state = state();
    let inline = call(&state, args(root.path()));
    assert!(dto(&inline).get("representation_version").is_none());
    let mut compact = args(root.path());
    compact["response_representation_version"] = json!(2);
    let result = call(&state, compact);
    let v = dto(&result);
    assert_eq!(v["representation_version"], 2);
    assert_eq!(v["rule_version"], 1);
    for field in [
        "observations",
        "interpretations",
        "direct_evidence",
        "matching_records",
        "obligations",
    ] {
        assert_eq!(v[field], dto(&inline)[field]);
    }
    assert_eq!(
        serde_json::from_str::<Value>(result["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap(),
        *v
    );
}
#[test]
fn e7_r2_public_batch_has_local_tables_and_one_ledger() {
    let root = fixture();
    let state = state();
    let mut a = args(root.path());
    a.as_object_mut().unwrap().remove("workspaceRoot");
    a.as_object_mut().unwrap().remove("budget");
    a["id"] = json!("a");
    let mut b = a.clone();
    b["id"] = json!("b");
    let batch = json!({"workspaceRoot":root.path(),"budget":budget(),"response_representation_version":2,"queries":[a,b]});
    let result = call(&state, batch.clone());
    let v = dto(&result);
    assert_eq!(v["representation_version"], 2);
    assert_eq!(v["results"][0]["result"]["representation_version"], 2);
    assert_eq!(v["results"][1]["result"]["representation_version"], 2);
    assert_eq!(
        v["execution"]["used"]["source_bytes"],
        2 * (APP.len() as u64 + 1)
    );
    assert_eq!(
        serde_json::from_str::<Value>(result["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap(),
        *v
    );
    let mut invalid = batch;
    invalid["queries"][0]["response_representation_version"] = json!(2);
    assert_eq!(call(&state, invalid)["error"]["code"], -32602);
}
#[test]
fn e7_r2_public_invalid_selection_and_unaffordable_minimum_do_not_acquire() {
    let root = fixture();
    let state = state();
    for selection in [json!(0), json!(3), json!("2"), Value::Null] {
        let mut input = args(root.path());
        input["response_representation_version"] = selection;
        assert_eq!(call(&state, input)["error"]["code"], -32602);
    }
    let mut input = args(root.path());
    input["response_representation_version"] = json!(2);
    input["budget"]["response_bytes"] = json!(128);
    input["budget"]["finalization"]["response_bytes"] = json!(128);
    e1_metrics::reset();
    assert_eq!(call(&state, input)["error"]["code"], -32004);
    assert_eq!(e1_metrics::finish()["io"]["acquisition_results"], 0);
}
