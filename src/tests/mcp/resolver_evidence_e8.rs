//! Real registered v2 dispatcher retains operator ceilings and response contracts.
use super::*;
#[test]
fn e8_b_public_dispatch_caps_concurrency_and_preserves_complete_claims() {
    let root = fixture();
    std::fs::copy(root.path().join("app.ts"), root.path().join("other.ts")).unwrap();
    for representation in [1, 2] {
        let mut expected = None;
        for ceiling in [1, 8] {
            let mut input = args(root.path());
            input.as_object_mut().unwrap().remove("source_files");
            input["route_path"] = json!("absent");
            input["response_representation_version"] = json!(representation);
            input["budget"]["active_expensive_tasks"] = json!(8);
            input["budget"]["retained_bytes"] = json!(128 << 20);
            let mut operator = input["budget"].clone();
            operator["active_expensive_tasks"] = json!(ceiling);
            let mut state = state();
            state.resolver_evidence = State::configured(budget::Budget::parse(&operator).unwrap());
            let barrier =
                std::sync::Arc::new(std::sync::Barrier::new(if ceiling == 1 { 1 } else { 2 }));
            use crate::ir::source_observations::bounded::e8_hooks::{self, Event};
            let _hook = e8_hooks::enter(Some(std::sync::Arc::new(move |event, _| {
                if event == Event::Started {
                    barrier.wait();
                }
            })));
            let response = call(&state, input);
            let value = dto(&response);
            assert_eq!(
                value["execution"]["effective_limits"]["active_expensive_tasks"],
                ceiling
            );
            assert_eq!(value["execution"]["state"], "completed");
            assert_eq!(
                serde_json::from_str::<Value>(
                    response["result"]["content"][0]["text"].as_str().unwrap()
                )
                .unwrap(),
                *value
            );
            let mut material = value.clone();
            material.as_object_mut().unwrap().remove("execution");
            if let Some(expected) = &expected {
                assert_eq!(&material, expected);
            } else {
                expected = Some(material);
            }
        }
    }
}
