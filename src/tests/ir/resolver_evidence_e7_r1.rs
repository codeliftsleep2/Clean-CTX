//! Field regressions: discovery is not source examination or currentness.
use super::*;
use crate::ir::typescript_resolution::e1_metrics;
use serde_json::json;
use std::{path::Path, time::Duration};

fn limits(retained: u64) -> Limits {
    Limits {
        total: Cost {
            source_bytes: 32 << 20,
            support_bytes: 1 << 20,
            retained_bytes: retained,
            units: 2_000_000,
            edges: 200_000,
            validation_bytes: 64 << 20,
            validation_checks: 200_000,
            response_bytes: 32 << 20,
        },
        finalization: Cost {
            validation_bytes: 32 << 20,
            validation_checks: 100_000,
            response_bytes: 32 << 20,
            ..Cost::default()
        },
        deadline: Duration::from_secs(45),
        finalization_time: Duration::from_secs(10),
        active_tasks: 1,
    }
}
fn fixture(root: &Path, count: usize) {
    for n in 0..count {
        let directory = root.join(format!("feature{n:04}_{}", "x".repeat(64)));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join("application-source.ts"),
            "export const item = 1; export const unsupported = {...other};",
        )
        .unwrap();
    }
    std::fs::create_dir_all(root.join("node_modules/@types/node")).unwrap();
    std::fs::write(
        root.join("node_modules/@types/node/index.d.ts"),
        "declare class Broken {",
    )
    .unwrap();
}
fn query(root: &Path) -> Query {
    Query::forward(root.to_path_buf(), "__absent__".into(), None)
}

#[test]
fn e7_r1_thousand_long_path_sources_fit_without_dependency_acquisition() {
    let root = tempfile::tempdir().unwrap();
    fixture(root.path(), 1000);
    e1_metrics::reset();
    let telemetry = crate::ir::source_observations::request_budget::telemetry::begin();
    let session = Session::new(vec![root.path().to_path_buf()], limits(128 << 20)).unwrap();
    let output = session.execute(query(root.path())).unwrap();
    let value = output.dto().value();
    assert_eq!(
        value["examined_scope"]["enumerated"]
            .as_array()
            .unwrap()
            .len(),
        1000
    );
    assert_eq!(
        value["examined_scope"]["admitted"]
            .as_array()
            .unwrap()
            .len(),
        1000
    );
    assert_eq!(value["coverage"]["inventory"]["state"], "closed");
    assert_eq!(value["canonical_registrations"], json!([]));
    assert_eq!(value["matching_records"]["returned"], 0);
    let metrics = e1_metrics::finish();
    assert_eq!(metrics["io"]["acquisition_results"], 0);
    assert!(session.ledger().snapshot().retained_peak <= 128 << 20);
    assert_eq!(value["search_conclusion"]["state"], "not_observed_unknown");
    println!("E7_R1_LARGE {}", output.measurements());
    println!(
        "E7_R1_TELEMETRY {}",
        serde_json::to_string(&telemetry.snapshot()).unwrap()
    );
}

#[test]
fn e7_r1_post_walk_reservation_failure_preserves_discovery() {
    let root = tempfile::tempdir().unwrap();
    fixture(root.path(), 64);
    let session = Session::new(vec![root.path().to_path_buf()], limits(256 << 20)).unwrap();
    let request = session.ledger();
    let inventory =
        inventory::collect(&request, &session.roots, &query(root.path()), None).unwrap();
    assert_eq!(inventory.files.len(), 64);
    let needed = request.snapshot().used.retained_bytes;
    let proof = bounded::proof_cost(&inventory.witnesses).unwrap();
    drop(inventory);
    // The walk fits; the final proof/DTO charge is deliberately denied.
    let session =
        Session::new(vec![root.path().to_path_buf()], limits(needed - proof / 2)).unwrap();
    let result = inventory::collect(&session.ledger(), &session.roots, &query(root.path()), None);
    assert!(
        result.is_ok(),
        "completed discovery must survive final reservation exhaustion"
    );
    let inventory = result.unwrap();
    assert_eq!(inventory.files.len(), 64);
    assert!(session.ledger().snapshot().last_stop.is_some());
}

#[test]
fn e7_r1_post_walk_stop_reports_unexamined_without_currentness() {
    let root = tempfile::tempdir().unwrap();
    fixture(root.path(), 64);
    let high = Session::new(vec![root.path().to_path_buf()], limits(256 << 20)).unwrap();
    let inventory =
        inventory::collect(&high.ledger(), &high.roots, &query(root.path()), None).unwrap();
    let proof = bounded::proof_cost(&inventory.witnesses).unwrap();
    let cap = high.ledger().snapshot().used.retained_bytes - proof / 2
        + dto::base_cost(&query(root.path()), &high.roots).unwrap();
    drop(inventory);
    let session = Session::new(vec![root.path().to_path_buf()], limits(cap)).unwrap();
    let output = session.execute(query(root.path())).unwrap();
    let value = output.dto().value();
    assert_eq!(
        value["examined_scope"]["enumerated"]
            .as_array()
            .unwrap()
            .len(),
        64
    );
    assert_eq!(
        value["examined_scope"]["unexamined"]
            .as_array()
            .unwrap()
            .len(),
        64
    );
    assert_eq!(value["examined_scope"]["read"], json!([]));
    assert_eq!(value["examined_scope"]["admitted"], json!([]));
    assert_eq!(value["currentness"]["components"], json!([]));
    assert_eq!(value["coverage"]["inventory"]["state"], "open");
    assert_eq!(value["search_conclusion"]["state"], "not_observed_unknown");
    assert_eq!(value["execution"]["state"], "exhausted");
    assert_eq!(value["execution"]["stops"][0]["code"], "retained_bytes");
    assert!(
        !value["examined_scope"]["inventory_omissions"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn e7_r1_large_source_read_chunks_are_not_file_opens() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("app.ts");
    let telemetry = crate::ir::source_observations::request_budget::telemetry::begin();
    let session = Session::new(vec![root.path().to_path_buf()], limits(256 << 20)).unwrap();
    let q = Query::forward(
        root.path().to_path_buf(),
        "__absent__".into(),
        Some(vec![PathBuf::from("app.ts")]),
    );
    std::fs::write(
        &path,
        format!("export const item=1;/*{}*/", " ".repeat(128 * 1024)),
    )
    .unwrap();
    let output = session.execute(q).unwrap();
    let counts = serde_json::to_value(telemetry.snapshot()).unwrap();
    assert_eq!(counts["source_read_opens"], 1);
    assert_eq!(counts["validation_read_opens"], 2);
    assert!(counts["read_events"].as_u64().unwrap() > 3);
    assert_eq!(counts["program_attempts"], 0);
    assert_eq!(counts["dependency_parses"], 0);
    println!("E7_R1_SOURCE_COST {}", counts);
    println!("E7_R1_SOURCE_STAGES {}", output.measurements());
}

#[test]
fn e7_r1_seventeen_megabyte_source_cost_attribution() {
    let root = tempfile::tempdir().unwrap();
    fixture(root.path(), 1000);
    let text = format!("export const item=1;/*{}*/", " ".repeat(17_000));
    for entry in std::fs::read_dir(root.path()).unwrap() {
        let directory = entry.unwrap().path();
        if directory.file_name().unwrap() != "node_modules" {
            std::fs::write(directory.join("application-source.ts"), &text).unwrap();
        }
    }
    let telemetry = crate::ir::source_observations::request_budget::telemetry::begin();
    let session = Session::new(vec![root.path().to_path_buf()], limits(128 << 20)).unwrap();
    let output = session.execute(query(root.path())).unwrap();
    assert_eq!(
        output.dto().value()["examined_scope"]["admitted"]
            .as_array()
            .unwrap()
            .len(),
        1000
    );
    assert_eq!(output.dto().value()["execution"]["state"], "completed");
    let counts = serde_json::to_value(telemetry.snapshot()).unwrap();
    assert_eq!(counts["source_read_opens"], 1000);
    assert_eq!(counts["validation_read_opens"], 2000);
    assert_eq!(counts["program_attempts"], 0);
    assert_eq!(counts["dependency_parses"], 0);
    println!("E7_R1_17MB_TELEMETRY {}", counts);
    println!("E7_R1_17MB_STAGES {}", output.measurements());
}
