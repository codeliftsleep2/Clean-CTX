//! Protected minimum and ownership checks on the same real request ledger.
use super::*;

#[test]
fn e7_r3_retention_denial_uses_prepaid_truthful_fallback() {
    let root = fixture();
    let roots = vec![root.path().to_path_buf()];
    let session = Session::new(roots.clone(), limits(4 << 20)).unwrap();
    let request = session.ledger();
    request.enable_public_transport();
    let query = Query::forward(root.path().to_path_buf(), "absent".into(), None);
    let plan = session.plan_compact(&query).unwrap();
    let mut value = dto::base(&request, &query, &roots, None);
    scope_tables::initialize(&mut value, false);
    value["examined_scope"]["discovery_progress"] =
        serde_json::to_value(compact_response::Progress::default()).unwrap();
    value["failures"] = json!([dto::issue(
        "unsupported_container",
        "source_capture",
        "request",
        "x".repeat(20000)
    )]);
    let free = request.limits().total.retained_bytes - request.snapshot().used.retained_bytes;
    let competing = request
        .reserve_nested(
            Cost {
                retained_bytes: free,
                ..Cost::default()
            },
            true,
        )
        .unwrap();
    let output = plan.finish(&request, value, vec![], json!({})).unwrap();
    let value = output.dto().value();
    assert_eq!(value["search_conclusion"]["state"], "not_observed_unknown");
    assert_eq!(value["response_completeness"]["state"], "partial");
    assert_eq!(
        value["examined_scope"]["discovery_progress"]["lists_complete"],
        false
    );
    assert_eq!(value["coverage"]["inventory"]["state"], "open");
    assert!(
        value["execution"]["stops"]
            .as_array()
            .unwrap()
            .iter()
            .any(|stop| stop["code"] == "retained_bytes")
    );
    assert!(
        value["response_omissions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["reason"]
                .as_str()
                .unwrap()
                .contains("unsupported_container"))
    );
    let (_, permits, public) = output.into_public();
    let public = public.expect("prepaid minimum survived the denied full reservation");
    assert!(public.reserved_bytes() > 0);
    drop(permits);
    drop(public);
    drop(competing);
}

#[test]
fn e7_r3_public_memory_is_owned_and_request_local() {
    let root = fixture();
    let session = Session::new(vec![root.path().to_path_buf()], limits(4 << 20)).unwrap();
    let request = session.ledger();
    assert!(request.public_transport_memory(100).unwrap().is_none());
    request.enable_public_transport();
    let before = request.snapshot().used.retained_bytes;
    let permit = request.public_transport_memory(100).unwrap().unwrap();
    assert_eq!(request.snapshot().used.retained_bytes, before + 800);
    let nested = request.clone();
    let second = nested.public_transport_memory(200).unwrap().unwrap();
    assert_eq!(request.snapshot().used.retained_bytes, before + 2400);
    drop(permit);
    assert_eq!(request.snapshot().used.retained_bytes, before + 1600);
    drop(second);
    assert_eq!(request.snapshot().used.retained_bytes, before);
    assert!(request.public_transport_memory(u64::MAX).is_err());
}
