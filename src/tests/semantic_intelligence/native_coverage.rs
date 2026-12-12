use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const MATRIX: &str = include_str!("../../../docs/semantic-coverage/native-migration.tsv");

const FAMILIES: &[&str] = &[
    "declarations",
    "scopes",
    "references",
    "imports",
    "exports",
    "expressions",
    "invocation",
    "argument-binding",
    "types",
    "generics",
    "inheritance",
    "metadata",
    "containment",
    "language-mechanisms",
    "recovery",
];

struct Obligation<'a> {
    id: &'a str,
    language: &'a str,
    family: &'a str,
    nodes: &'a str,
    implementation: &'a str,
    outcome: &'a str,
    verification_status: &'a str,
    limitation: &'a str,
    implementation_source: &'a str,
    verification: &'a str,
    receipt: &'a str,
    gap: &'a str,
}

fn obligations() -> impl Iterator<Item = Obligation<'static>> {
    MATRIX.lines().skip(1).map(|line| {
        let fields: Vec<_> = line.split('\t').collect();
        let [
            id,
            language,
            family,
            versions,
            source,
            nodes,
            capability,
            implementation,
            outcome,
            verification_status,
            limitation,
            implementation_source,
            verification,
            receipt,
            gap,
        ] = fields.as_slice()
        else {
            panic!("invalid native coverage row: {line}");
        };
        assert!(
            fields.iter().all(|field| !field.trim().is_empty()),
            "empty field for {id}"
        );
        assert!(matches!(
            *language,
            "typescript" | "csharp" | "java" | "rust"
        ));
        assert!(FAMILIES.contains(family), "unknown family {family}");
        assert!(source.starts_with("https://") && *versions != "-" && *capability != "-");
        Obligation {
            id,
            language,
            family,
            nodes,
            implementation,
            outcome,
            verification_status,
            limitation,
            implementation_source,
            verification,
            receipt,
            gap,
        }
    })
}

fn validate_obligation(row: &Obligation<'_>) {
    let id = row.id;
    assert!(matches!(
        row.implementation,
        "complete" | "partial" | "missing" | "unassessed"
    ));
    assert!(matches!(
        row.outcome,
        "authoritative"
            | "qualified"
            | "written-only"
            | "ambiguous"
            | "incomplete"
            | "stale"
            | "inapplicable"
    ));
    match row.limitation {
        "none" => assert_eq!(
            row.implementation, "complete",
            "{id} omits implementation gap"
        ),
        "static-limit" => {
            assert_ne!(
                row.outcome, "authoritative",
                "{id} claims authority at a static limit"
            );
            assert_ne!(row.gap, "-", "{id} lacks a description of the static limit");
        }
        "implementation-gap" => {
            assert!(matches!(row.implementation, "partial" | "missing"), "{id}");
            assert_ne!(row.gap, "-", "{id} lacks a follow-on obligation");
        }
        "inventory-gap" => {
            assert_eq!(row.implementation, "unassessed", "{id}");
            assert_ne!(row.gap, "-", "{id} lacks a follow-on obligation");
        }
        _ => panic!("unknown limitation for {id}"),
    }
    if row.outcome == "authoritative" {
        assert_eq!(
            row.implementation, "complete",
            "{id} overstates implementation"
        );
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(
        root.join(row.implementation_source).is_file(),
        "{id} has no implementation source"
    );
    match row.verification_status {
        "pending" => {
            assert_eq!((row.verification, row.receipt), ("-", "-"), "{id}");
            assert_ne!(row.implementation, "complete", "{id} lacks a control");
        }
        "control-linked" | "verified" | "failed" => {
            let (path, symbol) = row
                .verification
                .split_once('#')
                .expect("verification path and symbol");
            let tests = fs::read_to_string(root.join(path)).unwrap();
            assert!(
                tests.contains(&format!("fn {symbol}(")),
                "{id} lacks test {symbol}"
            );
            if row.verification_status == "control-linked" {
                assert_eq!(row.receipt, "-", "{id}");
            } else {
                assert_ne!(row.receipt, "-", "{id} lacks execution evidence");
                let receipt = fs::read_to_string(root.join(row.receipt)).unwrap();
                assert!(receipt.lines().any(|line| {
                    let fields: Vec<_> = line.split('\t').collect();
                    matches!(fields.as_slice(), [receipt_id, status, control, revision, command]
                        if *receipt_id == id && *status == row.verification_status
                            && *control == row.verification && !revision.is_empty() && !command.is_empty())
                }), "{id} lacks a matching execution receipt");
            }
        }
        _ => panic!("unknown verification status for {id}"),
    }
}

#[test]
fn semantic_native_coverage_framework_claims_follow_native_obligations() {
    let native: BTreeMap<_, _> = obligations().map(|row| (row.id, row)).collect();
    let framework = include_str!("../../../docs/semantic-coverage/framework-migration.tsv");
    let mut ids = BTreeSet::new();
    for line in framework.lines().skip(1) {
        let columns: Vec<_> = line.split('\t').collect();
        let [id, version, source, dependencies, disposition, layer, gap] = columns.as_slice()
        else {
            panic!("invalid framework coverage row: {line}");
        };
        assert!(ids.insert(*id), "duplicate framework obligation {id}");
        assert!(!version.trim().is_empty() && source.starts_with("https://"));
        let mut required = BTreeSet::new();
        for dependency in dependencies.split(',') {
            assert!(
                required.insert(dependency),
                "{id} repeats native obligation {dependency}"
            );
            let status = native
                .get(dependency)
                .unwrap_or_else(|| panic!("{id} has no native obligation {dependency}"));
            if *disposition == "authoritative" {
                assert_eq!(
                    (
                        status.implementation,
                        status.outcome,
                        status.verification_status
                    ),
                    ("complete", "authoritative", "verified"),
                    "{id} overstates {dependency}"
                );
            }
        }
        match *disposition {
            "authoritative" => assert_eq!((*layer, *gap), ("-", "-")),
            "partial" | "blocked" => {
                assert!(matches!(
                    *layer,
                    "native"
                        | "operator"
                        | "knowledge"
                        | "specialized"
                        | "descriptor"
                        | "static-limit"
                ));
                assert!(!gap.trim().is_empty() && *gap != "-");
            }
            _ => panic!("unclassified framework obligation {id}"),
        }
    }
    assert!(!ids.is_empty());
}

fn check_grammar(language: &str, grammar: &str, expected_digest: &str) {
    let value: serde_json::Value = serde_json::from_str(grammar).unwrap();
    let named: BTreeSet<_> = value
        .as_array()
        .unwrap()
        .iter()
        .filter(|node| node["named"].as_bool() == Some(true))
        .map(|node| node["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        format!("{:x}", Sha256::digest(grammar.as_bytes())),
        expected_digest,
        "{language} grammar changed. Reconcile the versioned native coverage obligations."
    );

    let mut families = BTreeSet::new();
    for row in obligations().filter(|row| row.language == language) {
        families.insert(row.family);
        if row.nodes != "-" {
            for node in row.nodes.split(',') {
                assert!(
                    named.contains(node),
                    "{} refers to unknown grammar node {node}",
                    row.id
                );
            }
        }
    }
    assert_eq!(
        families,
        FAMILIES.iter().copied().collect(),
        "{language} family inventory"
    );
}

#[cfg(feature = "typescript")]
#[test]
fn semantic_native_coverage_typescript_and_tsx() {
    check_grammar(
        "typescript",
        tree_sitter_typescript::TYPESCRIPT_NODE_TYPES,
        "c790a733fc756b54d4e54dceeb7d2d51e40d8b57136e70277753a75804cce3e3",
    );
    check_grammar(
        "typescript",
        tree_sitter_typescript::TSX_NODE_TYPES,
        "78b5789145286799a27a0a7ecc36cc1bcb151f94ec7fa631b248459867010c8c",
    );
}

#[cfg(feature = "csharp")]
#[test]
fn semantic_native_coverage_csharp() {
    check_grammar(
        "csharp",
        tree_sitter_c_sharp::NODE_TYPES,
        "91d69f7e0d97c002e738a09caadd8ddfa36b1552f7ae94303cc53b03b28551c0",
    );
}

#[cfg(feature = "java")]
#[test]
fn semantic_native_coverage_java() {
    check_grammar(
        "java",
        tree_sitter_java::NODE_TYPES,
        "19c46facc653381c337ff6cad75dd8b052524179a366c80825d6d0010520eef2",
    );
}

#[test]
fn semantic_native_coverage_inventory_has_dispositions_and_traceable_controls() {
    let mut ids = BTreeSet::new();
    let mut implementation = BTreeMap::new();
    let mut verification = BTreeMap::new();
    let mut qualified_limits = 0;
    for row in obligations() {
        assert!(
            ids.insert(row.id),
            "duplicate native coverage identity {}",
            row.id
        );
        validate_obligation(&row);
        *implementation
            .entry((row.language, row.implementation))
            .or_insert(0) += 1;
        *verification
            .entry((row.language, row.verification_status))
            .or_insert(0) += 1;
        qualified_limits +=
            usize::from(row.implementation == "complete" && row.limitation == "static-limit");
    }
    println!("Inventoried obligations: {}", ids.len());
    println!("Implementation by language: {implementation:?}");
    println!("Verification by language: {verification:?}");
    println!("Implemented qualifications for static limits: {qualified_limits}");
    assert!(
        verification.keys().all(|&(_, status)| status != "failed"),
        "native coverage regression recorded"
    );
}

#[cfg(feature = "rust")]
#[test]
fn semantic_native_coverage_rust() {
    check_grammar(
        "rust",
        tree_sitter_rust::NODE_TYPES,
        "4b73a1248978340336100db455bf0731c23f9190568c9ae62265fa4a80a327d5",
    );
}
