//! Real public adapter regressions for allowance-independent transport ownership.
use super::*;

fn configured(input: &Value) -> McpState {
    let mut state = state();
    state.resolver_evidence = State::configured(budget::Budget::parse(&input["budget"]).unwrap());
    state
}
fn input(root: &std::path::Path, representation: u64, response: u64, retained: u64) -> Value {
    let mut value = args(root);
    value["response_representation_version"] = json!(representation);
    value["budget"]["response_bytes"] = json!(response);
    value["budget"]["finalization"]["response_bytes"] = json!(response);
    value["budget"]["retained_bytes"] = json!(retained);
    value
}

#[test]
fn e7_r3_large_response_allowance_does_not_require_allowance_sized_memory() {
    let root = fixture();
    for representation in [1, 2] {
        let mut peaks = Vec::new();
        for allowance in [4 << 20, 128 << 20] {
            let request = input(root.path(), representation, allowance, 8 << 20);
            let response = call(&configured(&request), request);
            let value = dto(&response);
            assert_eq!(value["matching_records"]["returned"], 1);
            assert_eq!(value["response_completeness"]["state"], "complete");
            let peak = value["execution"]["peak_retained_bytes"].as_u64().unwrap();
            assert!(peak < 8 << 20);
            peaks.push(peak);
            assert_eq!(
                serde_json::from_str::<Value>(
                    response["result"]["content"][0]["text"].as_str().unwrap()
                )
                .unwrap(),
                *value
            );
        }
        // Only actual decimal widths may vary; the 124-MiB increase is not
        // converted into retained allocations anywhere in the final frame.
        assert!(peaks[0].abs_diff(peaks[1]) < 16384, "{peaks:?}");
    }
}

#[test]
fn e7_r3_escaped_channels_and_batch_remain_metered() {
    let root = fixture();
    for representation in [1, 2] {
        let request = input(root.path(), representation, 4 << 20, 8 << 20);
        let mut a = request.clone();
        for field in ["workspaceRoot", "budget", "response_representation_version"] {
            a.as_object_mut().unwrap().remove(field);
        }
        a["id"] = json!("a\\\"日本語\n\t");
        let mut b = a.clone();
        b["id"] = json!("b");
        let batch = json!({"workspaceRoot":root.path(),"budget":request["budget"],
            "response_representation_version":representation,"queries":[a,b]});
        let result = call(&configured(&batch), batch);
        let value = dto(&result);
        for item in value["results"].as_array().unwrap() {
            assert_eq!(item["status"], "ok");
            assert_eq!(item["result"]["matching_records"]["returned"], 1);
        }
        assert_eq!(
            value["execution"]["used"]["source_bytes"],
            2 * (std::fs::metadata(root.path().join("app.ts")).unwrap().len() + 1)
        );
        assert_eq!(
            serde_json::from_str::<Value>(result["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap(),
            *value
        );
        assert!(
            value["execution"]["used"]["response_bytes"]
                .as_u64()
                .unwrap()
                < 4 << 20
        );
    }
}

#[test]
fn e7_r3_restrictive_minimum_refuses_before_acquisition() {
    let root = fixture();
    for (response, retained) in [(128, 8 << 20), (4 << 20, 1024)] {
        let request = input(root.path(), 2, response, retained);
        e1_metrics::reset();
        let result = call(&configured(&request), request);
        assert_eq!(result["error"]["code"], -32004);
        assert_eq!(e1_metrics::snapshot().acquisition_results, 0);
    }
}
