//! Deterministic acquisition interleavings and production Session equivalence.
use super::super::{Query, Session, dto};
use super::*;
use crate::ir::source_observations::request_budget::{Limits, telemetry};
use bounded::e8_hooks::{self, Event};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Barrier, Mutex, mpsc},
    time::Duration,
};

fn limits(workers: usize) -> Limits {
    Limits {
        total: Cost {
            source_bytes: 16 << 20,
            support_bytes: 16 << 20,
            retained_bytes: 256 << 20,
            units: 1_000_000,
            edges: 100_000,
            validation_bytes: 32 << 20,
            validation_checks: 100_000,
            response_bytes: 4 << 20,
        },
        finalization: Cost {
            validation_bytes: 16 << 20,
            validation_checks: 50_000,
            response_bytes: 4 << 20,
            ..Cost::default()
        },
        deadline: Duration::from_secs(30),
        finalization_time: Duration::from_secs(5),
        active_tasks: workers,
    }
}
fn fixture(n: usize) -> (tempfile::TempDir, Vec<PathBuf>) {
    let root = tempfile::tempdir().unwrap();
    let files = (0..n)
        .map(|i| {
            let path = root.path().join(format!("{i:03}.ts"));
            std::fs::write(
                &path,
                "export const routes=[{path:'users',resolve:{user:Resolver}}];",
            )
            .unwrap();
            path
        })
        .collect();
    (root, files)
}
fn material(mut value: Value) -> Value {
    value.as_object_mut().unwrap().remove("execution");
    value
}
#[test]
fn e8_b_limits_1_2_4_8_exact_complete_evidence_and_actual_overlap() {
    let (root, _) = fixture(16);
    let mut expected = None;
    for workers in [1, 2, 4, 8] {
        let session = Session::new(vec![root.path().to_path_buf()], limits(workers)).unwrap();
        let barrier = Arc::new(Barrier::new(workers));
        let _hook = e8_hooks::enter(Some(Arc::new(move |event, _| {
            if event == Event::Started {
                barrier.wait();
            }
        })));
        let telemetry = telemetry::begin();
        let output = session
            .execute(Query::forward(
                root.path().to_path_buf(),
                "absent".into(),
                None,
            ))
            .unwrap();
        let value = material(output.dto().value().clone());
        if let Some(expected) = &expected {
            assert_eq!(&value, expected);
        } else {
            expected = Some(value);
        }
        let counts = serde_json::to_value(telemetry.snapshot()).unwrap();
        for phase in ["capture", "admission", "serving"] {
            assert_eq!(counts["filesystem"][phase]["open"]["invocations"], 16);
        }
        let state = session.ledger().snapshot();
        assert_eq!(state.active_peak, workers);
        assert_eq!(state.active_tasks, 0);
        assert!(state.retained_peak <= limits(workers).total.retained_bytes);
        println!(
            "E8_B_MEASUREMENT {}",
            json!({"workers":workers,
            "elapsed_us":state.elapsed.as_micros(),"active_peak":state.active_peak,
            "retained_peak":state.retained_peak,"filesystem_and_parse":counts,
            "phases":output.measurements()})
        );
        drop(output);
        // The session's root context remains; all worker/source/output permits drop.
        assert!(session.ledger().snapshot().used.retained_bytes < 16384);
    }
}
#[test]
fn e8_b_out_of_order_completion_has_inventory_order_admission() {
    let (root, files) = fixture(2);
    let request = Request::integrated(limits(2)).unwrap();
    let roots = vec![root.path().to_path_buf()];
    let context = bounded::CaptureContext::new(&request, &roots)
        .unwrap()
        .unwrap();
    let (sent, received) = mpsc::channel();
    let received = Mutex::new(received);
    let completion = Arc::new(Mutex::new(Vec::new()));
    let observed = completion.clone();
    let _hook = e8_hooks::enter(Some(Arc::new(move |event, path| {
        let first = path.file_name().unwrap() == "000.ts";
        if event == Event::Started && first {
            received
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
        }
        if event == Event::Finished {
            observed
                .lock()
                .unwrap()
                .push(path.file_name().unwrap().to_owned());
            if !first {
                sent.send(()).unwrap();
            }
        }
    })));
    let mut admitted = Vec::new();
    let counts = run(&request, &context, &files, |path, capture| {
        let (candidate, owner) = capture.unwrap().into_parts();
        assert!(request.admit(candidate.unwrap()).unwrap().value().is_ok());
        admitted.push(path.to_path_buf());
        drop(owner);
        Ok(true)
    })
    .unwrap();
    assert_eq!(completion.lock().unwrap()[0], "001.ts");
    assert_eq!(admitted, files);
    assert_eq!(counts.completed_window_peak, 2);
    assert_eq!(counts.withheld, 0);
    assert_eq!(request.snapshot().active_tasks, 0);
}
#[test]
fn e8_b_earlier_source_refusal_and_later_completion_remain_isolated() {
    let (root, files) = fixture(2);
    std::fs::write(&files[0], [0xff]).unwrap();
    let request = Request::integrated(limits(2)).unwrap();
    let context = bounded::CaptureContext::new(&request, &[root.path().to_path_buf()])
        .unwrap()
        .unwrap();
    let mut outcomes = Vec::new();
    let counts = run(&request, &context, &files, |_, capture| {
        let (candidate, owner) = capture.unwrap().into_parts();
        outcomes.push(candidate.is_ok());
        drop(owner);
        Ok(true)
    })
    .unwrap();
    assert_eq!(outcomes, [false, true]);
    assert_eq!(counts.snapshots_read, 2);
    assert_eq!(counts.completed, 2);
    assert_eq!(request.snapshot().active_tasks, 0);
}
#[test]
fn e8_b_captured_mutation_is_rejected_at_independent_admission() {
    let (root, files) = fixture(2);
    let request = Request::integrated(limits(2)).unwrap();
    let context = bounded::CaptureContext::new(&request, &[root.path().to_path_buf()])
        .unwrap()
        .unwrap();
    let _hook = e8_hooks::enter(Some(Arc::new(|event, path| {
        if event == Event::Captured && path.file_name().unwrap() == "000.ts" {
            std::fs::write(path, "export const changed=1;").unwrap();
        }
    })));
    let mut valid = Vec::new();
    run(&request, &context, &files, |_, capture| {
        let (candidate, owner) = capture.unwrap().into_parts();
        valid.push(request.admit(candidate.unwrap()).unwrap().value().is_ok());
        drop(owner);
        Ok(true)
    })
    .unwrap();
    assert_eq!(valid, [false, true]);
}
#[test]
fn e8_b_cancelled_window_withholds_all_and_protects_partial_response() {
    let (root, _) = fixture(4);
    let session = Session::new(vec![root.path().to_path_buf()], limits(2)).unwrap();
    let request = session.ledger();
    let barrier = Arc::new(Barrier::new(2));
    let _hook = e8_hooks::enter(Some(Arc::new(move |event, _| {
        if event == Event::Captured {
            barrier.wait();
            request.cancel_optional();
        }
    })));
    let output = session
        .execute_representation(
            Query::forward(root.path().to_path_buf(), "absent".into(), None),
            2,
        )
        .unwrap();
    assert_eq!(output.measurements()["capture_window"]["submitted"], 2);
    assert_eq!(output.measurements()["capture_window"]["withheld"], 2);
    assert_eq!(output.dto().value()["matching_records"]["returned"], 0);
    assert!(
        output.dto().value()["execution"]["stops"]
            .as_array()
            .unwrap()
            .iter()
            .any(|stop| stop["code"] == dto::stop_code(Stop::Cancelled))
    );
    let progress = &output.dto().value()["examined_scope"]["discovery_progress"];
    assert_eq!(progress["source_snapshots_read"], 2);
    assert_eq!(progress["source_snapshots_admitted"], 0);
    assert_eq!(progress["discovered_source_paths_unexamined"], 2);
    assert_eq!(progress["lists_complete"], false);
    assert_eq!(session.ledger().snapshot().active_tasks, 0);
    assert!(session.ledger().snapshot().finalization_used.response_bytes > 0);
}
#[test]
fn e8_b_shared_exhaustion_is_truthful_bounded_and_releases_permits() {
    let (root, files) = fixture(8);
    let mut cap = limits(4);
    cap.total.source_bytes = std::fs::metadata(&files[0]).unwrap().len() + 1;
    let session = Session::new(vec![root.path().to_path_buf()], cap).unwrap();
    let output = session
        .execute(Query::forward(
            root.path().to_path_buf(),
            "absent".into(),
            None,
        ))
        .unwrap();
    let window = &output.measurements()["capture_window"];
    assert_eq!(window["submitted"], 4);
    assert_eq!(window["withheld"], 4);
    assert!(window["completed_window_peak"].as_u64().unwrap() <= 4);
    assert_eq!(output.dto().value()["matching_records"]["returned"], 0);
    assert!(
        output.dto().value()["execution"]["stops"]
            .as_array()
            .unwrap()
            .iter()
            .any(|stop| stop["code"] == dto::stop_code(Stop::SourceBytes))
    );
    assert_eq!(session.ledger().snapshot().active_tasks, 0);
    assert!(session.ledger().snapshot().used.source_bytes <= cap.total.source_bytes);
    drop(output);
    assert!(session.ledger().snapshot().used.retained_bytes < 16384);
}
#[test]
fn e8_b_completed_window_does_not_submit_successor_after_admission_stop() {
    let (root, files) = fixture(12);
    let request = Request::integrated(limits(4)).unwrap();
    let context = bounded::CaptureContext::new(&request, &[root.path().to_path_buf()])
        .unwrap()
        .unwrap();
    let mut seen = 0;
    let counts = run(&request, &context, &files, |_, _| {
        seen += 1;
        Ok(false)
    })
    .unwrap();
    assert_eq!(seen, 1);
    assert_eq!(counts.submitted, 4);
    assert_eq!(counts.completed, 4);
    assert_eq!(counts.withheld, 3);
    assert_eq!(counts.windows, 1);
    assert_eq!(request.snapshot().active_tasks, 0);
}

#[test]
fn e8_b_cancellation_in_next_window_preserves_prior_current_sources() {
    let (root, _) = fixture(4);
    let session = Session::new(vec![root.path().to_path_buf()], limits(2)).unwrap();
    let request = session.ledger();
    let barrier = Arc::new(Barrier::new(2));
    let _hook = e8_hooks::enter(Some(Arc::new(move |event, path| {
        if event == Event::Captured
            && matches!(
                path.file_name().unwrap().to_str(),
                Some("002.ts" | "003.ts")
            )
        {
            barrier.wait();
            request.cancel_optional();
        }
    })));
    let output = session
        .execute(Query::forward(
            root.path().to_path_buf(),
            "absent".into(),
            None,
        ))
        .unwrap();
    assert_eq!(output.measurements()["capture_window"]["submitted"], 4);
    assert_eq!(output.measurements()["capture_window"]["withheld"], 2);
    assert_eq!(
        output.dto().value()["examined_scope"]["admitted"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        output.dto().value()["coverage"]["supported_written_source"]["state"],
        "open"
    );
    assert_eq!(session.ledger().snapshot().active_tasks, 0);
}
