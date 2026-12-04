//! Frozen E7 capture control and exact E8-A work/evidence comparison.
use super::super::request_budget::{Limits, telemetry};
use super::*;
use std::time::Duration;

fn limits() -> Limits {
    Limits {
        total: Cost {
            source_bytes: 8 << 20,
            support_bytes: 8 << 20,
            retained_bytes: 128 << 20,
            units: 100_000,
            edges: 100_000,
            validation_bytes: 16 << 20,
            validation_checks: 100_000,
            response_bytes: 4 << 20,
        },
        finalization: Cost {
            validation_bytes: 8 << 20,
            validation_checks: 50_000,
            response_bytes: 4 << 20,
            ..Cost::default()
        },
        deadline: Duration::from_secs(30),
        finalization_time: Duration::from_secs(5),
        active_tasks: 1,
    }
}
#[test]
fn e8_a_capture_exact_material_and_filesystem_work() {
    let root = tempfile::tempdir().unwrap();
    let files: Vec<_> = (0..8)
        .map(|i| {
            let path = root.path().join(format!("{i}.ts"));
            std::fs::write(
                &path,
                "export const routes=[{path:'users',resolve:{user:Resolver}}];",
            )
            .unwrap();
            path
        })
        .collect();
    let roots = vec![root.path().to_path_buf()];
    let baseline_request = Request::integrated(limits()).unwrap();
    let baseline_scope = telemetry::begin();
    let mut baseline = Vec::new();
    for file in &files {
        let capture = baseline_capture_progress(&baseline_request, &roots, file, &mut 0).unwrap();
        let (candidate, owner) = capture.into_parts();
        baseline.push((candidate.unwrap(), owner));
    }
    let baseline_counts = serde_json::to_value(baseline_scope.snapshot()).unwrap();
    drop(baseline_scope);
    let request = Request::integrated(limits()).unwrap();
    let scope = telemetry::begin();
    let context = CaptureContext::new(&request, &roots).unwrap().unwrap();
    let mut admitted = Vec::new();
    for (file, (expected, _)) in files.iter().zip(&baseline) {
        let capture = capture_progress(&request, &context, file, &mut 0).unwrap();
        let (candidate, owner) = capture.into_parts();
        let candidate = candidate.unwrap();
        assert_eq!(candidate.source, expected.source);
        assert_eq!(candidate.source_hash, expected.source_hash);
        assert_eq!(candidate.source_bytes, expected.source_bytes);
        assert_eq!(candidate.observations, expected.observations);
        assert_eq!(candidate.omissions, expected.omissions);
        assert_eq!(candidate.scan_stop, expected.scan_stop);
        let a: std::collections::HashSet<_> = candidate.witnesses.iter().collect();
        let b: std::collections::HashSet<_> = expected.witnesses.iter().collect();
        assert_eq!(a, b, "only duplicate physical witnesses may disappear");
        let current = request.admit(candidate).unwrap();
        let (current, validation_owner) = current.into_parts();
        admitted.push((current.unwrap(), owner, validation_owner));
    }
    let mut serving = super::super::bounded::Boundary::new(&request);
    for (source, _, _) in &admitted {
        assert!(
            *serving
                .pre_reserved(&source.candidate.witnesses)
                .unwrap()
                .value()
        );
    }
    let counts = serde_json::to_value(scope.snapshot()).unwrap();
    assert_eq!(
        baseline_counts["filesystem"]["capture"]["canonicalize"]["invocations"],
        32
    );
    assert_eq!(
        counts["filesystem"]["capture"]["canonicalize"]["invocations"],
        if cfg!(windows) { 9 } else { 25 }
    );
    assert_eq!(
        baseline_counts["filesystem"]["capture"]["symlink_metadata"]["invocations"],
        24
    );
    assert_eq!(
        counts["filesystem"]["capture"]["symlink_metadata"]["invocations"],
        if cfg!(windows) { 8 } else { 24 }
    );
    for phase in ["capture", "admission", "serving"] {
        assert_eq!(counts["filesystem"][phase]["open"]["invocations"], 8);
    }
    println!(
        "E8_A_MEASUREMENT {}",
        serde_json::json!({"baseline":baseline_counts,"candidate":counts,
        "retained_peak":request.snapshot().retained_peak})
    );
}

#[test]
fn e8_a_source_mutation_does_not_contaminate_another_capture() {
    let root = tempfile::tempdir().unwrap();
    let a = root.path().join("a.ts");
    let b = root.path().join("b.ts");
    for path in [&a, &b] {
        std::fs::write(path, "export const value=1;").unwrap();
    }
    let request = Request::integrated(limits()).unwrap();
    let context = CaptureContext::new(&request, &[root.path().to_path_buf()])
        .unwrap()
        .unwrap();
    let a = capture_progress(&request, &context, &a, &mut 0).unwrap();
    std::fs::write(root.path().join("a.ts"), "export const value=2;").unwrap();
    let b = capture_progress(&request, &context, &b, &mut 0).unwrap();
    let (a, _a_owner) = a.into_parts();
    let (b, _b_owner) = b.into_parts();
    assert!(matches!(
        request.admit(a.unwrap()).unwrap().value(),
        Err(Refusal::StaleSource)
    ));
    assert!(request.admit(b.unwrap()).unwrap().value().is_ok());
}

#[test]
fn e8_a_dependency_exclusion_does_not_open_source() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("node_modules/hidden.ts");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "export const hidden=1;").unwrap();
    let request = Request::integrated(limits()).unwrap();
    let context = CaptureContext::new(&request, &[root.path().to_path_buf()])
        .unwrap()
        .unwrap();
    let scope = telemetry::begin();
    let capture = capture_progress(&request, &context, &file, &mut 0).unwrap();
    assert!(matches!(
        capture.value(),
        Err(Refusal::UnreadableOrUnauthorized)
    ));
    let counts = serde_json::to_value(scope.snapshot()).unwrap();
    assert_eq!(counts["filesystem"]["capture"]["open"]["invocations"], 0);
}

#[test]
fn e8_a_physical_escape_is_refused_before_data_open() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("outside.ts"), "export const hidden=1;").unwrap();
    #[cfg(windows)]
    let _junction = crate::ir::typescript_resolution::windows_host_tests::junction(
        &root.path().join("escape"),
        outside.path(),
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path(), root.path().join("escape")).unwrap();
    let request = Request::integrated(limits()).unwrap();
    let context = CaptureContext::new(&request, &[root.path().to_path_buf()])
        .unwrap()
        .unwrap();
    let scope = telemetry::begin();
    let capture = capture_progress(
        &request,
        &context,
        &root.path().join("escape/outside.ts"),
        &mut 0,
    )
    .unwrap();
    assert!(matches!(
        capture.value(),
        Err(Refusal::UnreadableOrUnauthorized)
    ));
    let counts = serde_json::to_value(scope.snapshot()).unwrap();
    assert_eq!(counts["filesystem"]["capture"]["open"]["invocations"], 0);
}

fn baseline_capture_progress(
    request: &Request,
    roots: &[PathBuf],
    file: &Path,
    reads: &mut u64,
) -> Result<Reserved<Result<Candidate, Refusal>>, Stop> {
    assert!(request.is_integrated());
    let active = request.reserve_optional(Cost::default())?;
    for _ in roots {
        request.work(Work::Physical, false)?;
    }
    let mut host = match Host::new(roots) {
        Ok(host) => host,
        Err(_) => {
            return Ok(request.hold(
                Err(Refusal::UnreadableOrUnauthorized),
                active,
                request.checkpoint().err(),
            ));
        }
    };
    host.direct_budget = Some(request.clone());
    host.direct_source = true;
    let source = host.normalized(file);
    let bytes = source
        .as_ref()
        .filter(|p| application_path(&host.roots, p))
        .and_then(|p| if host.file(p) { host.read(p) } else { None });
    if host
        .witnesses
        .iter()
        .any(|w| matches!(w, Witness::Content { .. }))
    {
        *reads = reads.checked_add(1).ok_or(Stop::Units)?;
    }
    if let Some(stop) = host.direct_failure {
        return Err(stop);
    }
    let (Some(source), Some(bytes)) = (source, bytes) else {
        return Ok(request.hold(
            Err(Refusal::UnreadableOrUnauthorized),
            active,
            request.checkpoint().err(),
        ));
    };
    let parsed = request.reserve_input(Cost {
        units: 1,
        retained_bytes: envelope(bytes.len(), 64)?,
        ..Cost::default()
    })?;
    let language = if matches!(
        source.extension().and_then(|x| x.to_str()),
        Some("tsx" | "jsx")
    ) {
        tree_sitter_typescript::LANGUAGE_TSX.into()
    } else {
        crate::compression::language::safe_typescript_language().ok_or(Stop::Units)?
    };
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).map_err(|_| Stop::Units)?;
    #[cfg(test)]
    crate::ir::typescript_resolution::e1_metrics::parse(&source, bytes.len());
    #[cfg(feature = "resolver_evidence_v2")]
    super::super::request_budget::telemetry::parse(&source);
    let tree = {
        #[cfg(feature = "resolver_evidence_v2")]
        let _parse_time = super::super::request_budget::telemetry::start(
            super::super::request_budget::telemetry::Phase::Parse,
        );
        crate::ir::typescript_resolution::syntax_frontend::parse(&mut parser, &bytes)
    };
    let result = tree
        .map(|(tree, _)| {
            #[cfg(feature = "resolver_evidence_v2")]
            let _extraction_time = super::super::request_budget::telemetry::start(
                super::super::request_budget::telemetry::Phase::Extraction,
            );
            let mut scan_stop = None;
            let (observations, omissions) =
                super::super::extract_with(tree.root_node(), &bytes, || {
                    match request.reserve_input(Cost {
                        units: 1,
                        ..Cost::default()
                    }) {
                        Ok(_charge) => true,
                        Err(stop) => {
                            scan_stop = Some(stop);
                            false
                        }
                    }
                });
            Candidate {
                source,
                source_hash: crate::cache::content_hash(bytes.as_bytes()),
                observations,
                omissions,
                witnesses: host.witnesses.into_vec(),
                source_bytes: bytes.len(),
                scan_stop,
            }
        })
        .ok_or(Refusal::MalformedSource);
    let retained = request.reserve_input(Cost {
        retained_bytes: result
            .as_ref()
            .ok()
            .map(candidate_cost)
            .transpose()?
            .unwrap_or(0),
        ..Cost::default()
    })?;
    drop(parsed);
    #[cfg(test)]
    test_hooks::after_capture(file);
    drop(active);
    Ok(request.hold(result, retained, request.checkpoint().err()))
}
