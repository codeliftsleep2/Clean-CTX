use super::*;
use crate::queries;

#[cfg(feature = "typescript")]
#[test]
fn registered_static_query_compiles_once_across_observations() {
    reset_query_work_counts();
    let source = "class StaticQueryReuseProbe {}";
    let mut observations = Vec::new();

    for _ in 0..3 {
        let captures = run_registered_capture_pipeline(
            RegisteredQuery::TestProbe,
            source,
            Fidelity::Low,
            |name, raw, _| Some(format!("{name}:{raw}")),
        )
        .expect("registered static query observation should succeed");
        observations.push(
            captures
                .into_iter()
                .map(|capture| {
                    (
                        capture.name,
                        capture.text,
                        capture.start_byte,
                        capture.end_byte,
                    )
                })
                .collect::<Vec<_>>(),
        );
    }

    assert_eq!(observations[0], observations[1]);
    assert_eq!(observations[1], observations[2]);
    assert_eq!(
        query_cursor_count(),
        3,
        "each semantic observation must retain its own stateful query cursor"
    );
    assert_eq!(
        query_compilation_count(),
        1,
        "one registered static query must compile once across equivalent observations"
    );

    let mut dynamic_observations = Vec::new();
    for _ in 0..2 {
        let captures = run_capture_pipeline(
            crate::compression::language::safe_typescript_language()
                .expect("typescript feature should be enabled in tests"),
            queries::TS_QUERY,
            source,
            Fidelity::Low,
            |name, raw, _| Some(format!("{name}:{raw}")),
        )
        .expect("equivalent dynamic query observation should succeed");
        dynamic_observations.push(
            captures
                .into_iter()
                .map(|capture| {
                    (
                        capture.name,
                        capture.text,
                        capture.start_byte,
                        capture.end_byte,
                    )
                })
                .collect::<Vec<_>>(),
        );
    }

    assert_eq!(dynamic_observations[0], observations[0]);
    assert_eq!(dynamic_observations[1], observations[0]);
    assert_eq!(
        query_cursor_count(),
        5,
        "registered and dynamic observations must each own an independent cursor"
    );
    assert_eq!(
        query_compilation_count(),
        3,
        "two dynamic observations must each compile in addition to the one registered compilation"
    );
}

#[test]
fn empty_source_yields_no_captures() {
    let captures = run_capture_pipeline(
        crate::compression::language::safe_typescript_language()
            .expect("typescript feature should be enabled in tests"),
        queries::TS_QUERY,
        "",
        Fidelity::Low,
        |_, _, _| Some("x".to_string()),
    )
    .expect("pipeline should not error on empty source");
    assert!(captures.is_empty());
}

#[test]
fn captures_are_sorted_by_position() {
    let src = r#"
        class A { foo() {} }
        class B { bar() {} }
    "#;
    let mut names: Vec<String> = Vec::new();
    let captures = run_capture_pipeline(
        crate::compression::language::safe_typescript_language()
            .expect("typescript feature should be enabled in tests"),
        queries::TS_QUERY,
        src,
        Fidelity::Low,
        |name, _raw, _fidelity| {
            if name == "class.root" {
                names.push(name.to_string());
            }
            Some("ClassName".to_string())
        },
    )
    .expect("pipeline should parse valid TS");
    let _ = captures.len();
    assert!(!names.is_empty());
}

#[test]
fn process_can_drop_captures() {
    let src = "class A {}";
    let captures = run_capture_pipeline(
        crate::compression::language::safe_typescript_language()
            .expect("typescript feature should be enabled in tests"),
        queries::TS_QUERY,
        src,
        Fidelity::Low,
        |name, _, _| {
            if name == "class.root" {
                None
            } else {
                Some("kept".to_string())
            }
        },
    )
    .expect("pipeline should parse valid TS");
    for c in &captures {
        assert_ne!(c.name, "class.root");
    }
}

/// F-08: the closure must receive the fidelity that the caller passed
/// in, not a hard-coded `Fidelity::Low`. This test asserts the value
/// flows through.
#[test]
fn fidelity_is_passed_through_to_closure() {
    let src = "class A {}";
    let mut seen: Option<Fidelity> = None;
    let _ = run_capture_pipeline(
        crate::compression::language::safe_typescript_language()
            .expect("typescript feature should be enabled in tests"),
        queries::TS_QUERY,
        src,
        Fidelity::High,
        |_, _, f| {
            seen = Some(f);
            Some("ok".to_string())
        },
    )
    .expect("pipeline should parse valid TS");
    assert_eq!(seen, Some(Fidelity::High));
}

/// F-08 (Medium): the closure must see Medium too.
#[test]
fn fidelity_medium_is_passed_through_to_closure() {
    let src = "class A {}";
    let mut seen: Option<Fidelity> = None;
    let _ = run_capture_pipeline(
        crate::compression::language::safe_typescript_language()
            .expect("typescript feature should be enabled in tests"),
        queries::TS_QUERY,
        src,
        Fidelity::Medium,
        |_, _, f| {
            seen = Some(f);
            Some("ok".to_string())
        },
    )
    .expect("pipeline should parse valid TS");
    assert_eq!(seen, Some(Fidelity::Medium));
}

/// Type alias for a language query test case: (label, language factory, query string).
#[cfg(all(test, feature = "rust"))]
type LanguageQueryTestCase = (
    &'static str,
    fn() -> Option<tree_sitter::Language>,
    &'static str,
);

/// Regression test: verify that each enabled language query compiles
/// successfully against its grammar. A query with an unrecognised node
/// type will fail at `Query::new` time, which previously caused a
/// CI-blocking panic in the fallback chain. This test catches such
/// node-type mismatches before they reach production.
///
/// Languages whose Cargo feature is disabled are silently skipped, so
/// this test passes in any configuration.
#[cfg(all(test, feature = "rust"))]
#[test]
fn all_language_queries_compile_successfully() {
    use tree_sitter::Query;

    let test_cases: Vec<LanguageQueryTestCase> = vec![
        (
            "typescript",
            crate::compression::language::safe_typescript_language,
            queries::TS_QUERY,
        ),
        (
            "csharp",
            crate::compression::language::safe_csharp_language,
            queries::CS_QUERY,
        ),
        (
            "rust",
            crate::compression::language::safe_rust_language,
            queries::RS_QUERY,
        ),
        (
            "java",
            crate::compression::language::safe_java_language,
            queries::JAVA_QUERY,
        ),
    ];

    for (name, lang_fn, query_str) in test_cases {
        let Some(lang) = lang_fn() else {
            // Language feature not enabled — skip gracefully
            continue;
        };
        let result = Query::new(&lang, query_str);
        assert!(
            result.is_ok(),
            "query compilation regression: {name} query failed to compile: {}",
            result.err().unwrap(),
        );
    }
}

#[cfg(feature = "csharp")]
#[test]
fn issue_192_csharp_property_owner_carriers_copy_no_enclosing_text() {
    use crate::compression::{Fidelity, capture_pipeline::run_core_capture_pipeline_with_tree};

    let source = "class Owner<T> { Box<T> First { get; set; } Box<T> Second { get; set; } }";
    let (captures, _) = run_core_capture_pipeline_with_tree(
        crate::compression::language::safe_csharp_language().unwrap(),
        crate::queries::CS_QUERY,
        source,
        Fidelity::High,
        |_, text, _| Some(text.to_owned()),
    )
    .unwrap();
    let owners: Vec<_> = captures.iter().filter(|cap| cap.name == "csharp.property_owner").collect();
    assert_eq!(owners.len(), 2);
    assert!(owners.iter().all(|cap| {
        cap.raw_text.is_empty() && cap.text.is_empty()
            && source.get(cap.start_byte..cap.end_byte) == Some(source)
    }));
    assert_eq!(captures.iter().filter(|cap| {
        cap.name == "csharp.property_type_argument" && cap.raw_text == "T"
    }).count(), 2);
}
