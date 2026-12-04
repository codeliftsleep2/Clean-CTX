//! Exact representation equivalence and bounded fallback through the real producer.
use super::*;
use serde_json::json;
use std::{path::Path, time::Duration};

#[path = "resolver_evidence_e7_r3.rs"]
mod transport_reservation_tests;
fn limits(response: u64) -> Limits {
    Limits {
        total: Cost {
            source_bytes: 32 << 20,
            support_bytes: 2 << 20,
            retained_bytes: 256 << 20,
            units: 2_000_000,
            edges: 200_000,
            validation_bytes: 64 << 20,
            validation_checks: 200_000,
            response_bytes: response,
        },
        finalization: Cost {
            validation_bytes: 32 << 20,
            validation_checks: 100_000,
            response_bytes: response,
            ..Cost::default()
        },
        deadline: Duration::from_secs(45),
        finalization_time: Duration::from_secs(10),
        active_tasks: 1,
    }
}
fn write(root: &Path, name: &str, text: &str) {
    let p = root.join(name);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}
fn fixture() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "app.ts",
        "import type {Routes} from '@angular/router';export class Resolver{};export const routes:Routes=[{path:'users',resolve:{user:Resolver}}];",
    );
    write(
        root.path(),
        "tsconfig.json",
        r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler","types":[]}}"#,
    );
    write(
        root.path(),
        "node_modules/@angular/router/package.json",
        r#"{"name":"@angular/router","version":"20.0.0","exports":{".":{"types":"./index.d.ts"}}}"#,
    );
    write(
        root.path(),
        "node_modules/@angular/router/index.d.ts",
        "export type Routes=unknown[];",
    );
    root
}
fn run(root: &Path, version: u8, response: u64) -> Result<Output, Failure> {
    Session::new(vec![root.to_path_buf()], limits(response))?.execute_representation(
        Query::forward(root.to_path_buf(), "users".into(), None),
        version,
    )
}
#[test]
fn e7_r2_default_and_explicit_one_preserve_inline_contract() {
    let root = fixture();
    let a = run(root.path(), 1, 4 << 20).unwrap();
    let b = Session::new(vec![root.path().to_path_buf()], limits(4 << 20))
        .unwrap()
        .execute(Query::forward(
            root.path().to_path_buf(),
            "users".into(),
            None,
        ))
        .unwrap();
    for field in [
        "query",
        "observations",
        "interpretations",
        "direct_evidence",
        "currentness",
        "coverage",
        "matching_records",
        "search_conclusion",
    ] {
        assert_eq!(a.dto().value()[field], b.dto().value()[field], "{field}");
    }
    assert!(a.dto().value().get("representation_version").is_none());
    assert!(run(root.path(), 3, 4 << 20).is_err());
}
#[test]
fn e7_r2_exact_claim_equivalence_and_borrowed_tables() {
    let root = fixture();
    let a = run(root.path(), 1, 4 << 20).unwrap();
    let b = run(root.path(), 2, 4 << 20).unwrap();
    let (a, b) = (a.dto().value(), b.dto().value());
    for field in [
        "query",
        "observations",
        "direct_evidence",
        "interpretations",
        "matching_records",
        "obligations",
        "failures",
    ] {
        assert_eq!(a[field], b[field], "{field}");
    }
    assert_eq!(b["rule_version"], 1);
    assert_eq!(b["representation_version"], 2);
    for slot in [
        scope_tables::List::Read,
        scope_tables::List::Admitted,
        scope_tables::List::Currentness,
        scope_tables::List::Enumerated,
    ] {
        assert_eq!(
            scope_tables::get(a, slot).unwrap(),
            scope_tables::get(b, slot).unwrap()
        );
    }
    assert!(std::ptr::eq(
        scope_tables::get(b, scope_tables::List::Read).unwrap(),
        scope_tables::get(b, scope_tables::List::Admitted).unwrap()
    ));
    dto::validate(b).unwrap();
}
#[test]
fn e7_r2_missing_wrong_kind_cross_item_and_cycle_refs_refuse() {
    let root = fixture();
    let output = run(root.path(), 2, 4 << 20).unwrap();
    for value in [
        json!({"scope_ref":"sources/missing"}),
        json!({"scope_ref":"paths/enumerated"}),
        json!({"scope_ref":"sources/other_item"}),
        json!({"scope_ref":"sources/../read"}),
    ] {
        let mut forged = output.dto().value().clone();
        forged["examined_scope"]["admitted"] = value;
        assert!(dto::validate(&forged).is_err());
    }
    let mut forged = output.dto().value().clone();
    forged["scope_tables"]["sources"]["read"] = json!([{"scope_ref":"sources/read"}]);
    assert!(dto::validate(&forged).is_err());
    let mut forged = output.dto().value().clone();
    forged["scope_tables"]["sources"]["foreign"] =
        json!([{"path":"other-item.ts","sha256":"0".repeat(64)}]);
    forged["search_conclusion"]["predicate"]["sources"] = json!({"scope_ref":"sources/foreign"});
    assert!(dto::validate(&forged).is_err());
    let mut forged = output.dto().value().clone();
    forged["scope_tables"]["evidence"]["admitted"] = json!(["source:foreign@not-the-hash"]);
    assert!(dto::validate(&forged).is_err());
}
#[test]
fn e7_r2_serving_mutation_retracts_claim_without_strengthening_counts() {
    let root = fixture();
    let path = root.path().join("app.ts");
    bounded::test_hooks::set_serving(move || {
        std::fs::write(path, "export const changed=1;").unwrap()
    });
    let output = run(root.path(), 2, 4 << 20).unwrap();
    let v = output.dto().value();
    assert_eq!(v["observations"], json!([]));
    assert_eq!(
        v["examined_scope"]["discovery_progress"]["source_snapshots_admitted"],
        0
    );
    assert_eq!(v["search_conclusion"]["state"], "not_observed_unknown");
    assert_eq!(
        scope_tables::get(v, scope_tables::List::Read)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        scope_tables::get(v, scope_tables::List::Admitted)
            .unwrap()
            .len(),
        0
    );
}
#[test]
fn e7_r2_minimum_refuses_before_reads_and_batch_credits_do_not_reset() {
    let root = fixture();
    let telemetry = crate::ir::source_observations::request_budget::telemetry::begin();
    assert!(run(root.path(), 2, 128).is_err());
    assert_eq!(
        serde_json::to_value(telemetry.snapshot()).unwrap()["source_read_opens"],
        0
    );
    let probe = Session::new(vec![root.path().to_path_buf()], limits(4 << 20)).unwrap();
    let q = Query::forward(root.path().to_path_buf(), "users".into(), None);
    let reserved = probe.plan_compact(&q).unwrap();
    let minimum = probe.ledger().snapshot().pending_response_bytes;
    drop(reserved);
    let session = Session::new(vec![root.path().to_path_buf()], limits(minimum * 2 - 1)).unwrap();
    let first = session.plan_compact(&q).unwrap();
    let before = session.ledger().snapshot().pending_response_bytes;
    let second = session.plan_compact(&q);
    assert!(second.is_err());
    assert!(session.ledger().snapshot().pending_response_bytes >= before);
    drop(first);
}
fn large(root: &Path, bytes: usize) {
    for n in 0..1000 {
        write(
            root,
            &format!("feature{n:04}_{}/source.ts", "x".repeat(64)),
            &format!(
                "export const unsupported={{...other}};/*{}*/",
                " ".repeat(bytes)
            ),
        );
    }
    write(
        root,
        "node_modules/@types/node/index.d.ts",
        "declare class Broken {",
    );
}
#[test]
fn e7_r2_thousand_sources_response_exhaustion_returns_protected_unknown() {
    let root = tempfile::tempdir().unwrap();
    large(root.path(), 0);
    let inline = run(root.path(), 1, 64 << 10);
    assert!(matches!(inline, Err(Failure::Budget(Stop::ResponseBytes))));
    let output = run(root.path(), 2, 64 << 10).unwrap();
    let v = output.dto().value();
    assert_eq!(v["search_conclusion"]["state"], "not_observed_unknown");
    assert_eq!(v["coverage"]["inventory"]["state"], "open");
    assert_eq!(
        v["response_completeness"]["closure_support_communicated"],
        false
    );
    assert_eq!(
        v["examined_scope"]["discovery_progress"]["eligible_source_paths_discovered"],
        1000
    );
    assert_eq!(
        v["examined_scope"]["discovery_progress"]["source_snapshots_read"],
        1000
    );
    assert_eq!(
        v["examined_scope"]["discovery_progress"]["source_snapshots_admitted"],
        1000
    );
    assert_eq!(
        v["examined_scope"]["discovery_progress"]["lists_complete"],
        false
    );
    assert!(output.bytes().len() < 64 << 10);
    assert_eq!(output.measurements()["protected_fallback"], true);
    assert!(
        v["response_omissions"]
            .as_array()
            .unwrap()
            .iter()
            .any(
                |o| o["reason"] == "Withheld qualification entries: unsupported_container"
                    && o["count"] == 1000
            )
    );
}
#[test]
fn e7_r2_seventeen_mb_paired_representation_costs_and_linear_table_work() {
    let root = tempfile::tempdir().unwrap();
    large(root.path(), 17_000);
    let mut rows = Vec::new();
    for version in [1, 2] {
        let telemetry = crate::ir::source_observations::request_budget::telemetry::begin();
        let session = Session::new(vec![root.path().to_path_buf()], limits(4 << 20)).unwrap();
        let output = session
            .execute_representation(
                Query::forward(root.path().to_path_buf(), "absent".into(), None),
                version,
            )
            .unwrap();
        let v = output.dto().value();
        assert_eq!(v["search_conclusion"]["state"], "not_observed_unknown");
        let counts = serde_json::to_value(telemetry.snapshot()).unwrap();
        assert_eq!(counts["source_read_opens"], 1000);
        assert_eq!(counts["validation_read_opens"], 2000);
        assert_eq!(counts["program_attempts"], 0);
        assert_eq!(counts["dependency_parses"], 0);
        if version == 2 {
            assert_eq!(v["coverage"]["inventory"]["state"], "closed");
            assert!(
                output.measurements()["scope_table_entries"]
                    .as_u64()
                    .unwrap()
                    < 6000
            );
            assert_eq!(
                output.measurements()["scope_validation_tables"],
                output.measurements()["scope_tables"]
            );
            assert_eq!(
                output.measurements()["scope_validation_entries"],
                output.measurements()["scope_table_entries"]
            );
        }
        rows.push(json!({"representation":version,"bytes":output.bytes().len(),"peak_retained":session.ledger().snapshot().retained_peak,"measurements":output.measurements(),"counts":counts}));
    }
    assert!(rows[1]["bytes"].as_u64().unwrap() < rows[0]["bytes"].as_u64().unwrap());
    println!("E7_R2_PAIR {}", json!(rows));
}

#[test]
fn e7_r2_whole_positive_withholding_preserves_counts_and_never_claims_absence() {
    let root = fixture();
    let source = std::fs::read_to_string(root.path().join("app.ts")).unwrap();
    write(
        root.path(),
        "app.ts",
        &source.replace("Resolver", &format!("Resolver{}", "X".repeat(1000))),
    );
    let full = run(root.path(), 2, 4 << 20).unwrap();
    let probe = Session::new(vec![root.path().to_path_buf()], limits(4 << 20)).unwrap();
    let q = Query::forward(root.path().to_path_buf(), "users".into(), None);
    let held = probe.plan_compact(&q).unwrap();
    let minimum = probe.ledger().snapshot().pending_response_bytes;
    let capacity = (minimum + full.bytes().len() as u64) / 2;
    drop(held);
    let output = run(root.path(), 2, capacity).unwrap();
    let v = output.dto().value();
    assert_eq!(v["matching_records"]["established"], 1);
    assert_eq!(v["matching_records"]["returned"], 0);
    assert_eq!(v["matching_records"]["withheld"], 1);
    assert_eq!(v["search_conclusion"]["state"], "observed_not_returned");
    assert_eq!(v["observations"], json!([]));
}

#[test]
fn e7_r2_malformed_reads_and_cancelled_work_have_truthful_progress() {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "broken.ts", "const broken = {");
    let output = run(root.path(), 2, 4 << 20).unwrap();
    let p = &output.dto().value()["examined_scope"]["discovery_progress"];
    assert_eq!(p["source_snapshots_read"], 1);
    assert_eq!(p["source_snapshots_admitted"], 0);
    assert_eq!(p["discovered_source_paths_unexamined"], 1);
    let session = Session::new(vec![root.path().to_path_buf()], limits(4 << 20)).unwrap();
    session.ledger().cancel_optional();
    let output = session
        .execute_representation(
            Query::forward(root.path().to_path_buf(), "users".into(), None),
            2,
        )
        .unwrap();
    let v = output.dto().value();
    assert_eq!(v["execution"]["state"], "cancelled");
    assert_eq!(v["search_conclusion"]["state"], "not_observed_unknown");
    assert_eq!(
        v["examined_scope"]["discovery_progress"]["source_snapshots_read"],
        0
    );
}

#[test]
fn e7_r2_qualification_summary_matches_admitted_vocabulary() {
    let schema: serde_json::Value = serde_json::from_str(include_str!(
        "../../../verification/ops-r1/e7-r2/schemas/response.schema.json"
    ))
    .unwrap();
    assert_eq!(
        serde_json::to_value(qualification_summary::CODES).unwrap(),
        schema["oneOf"][0]["properties"]["execution"]["properties"]["stops"]["items"]["properties"]
            ["code"]["enum"]
    );
}
