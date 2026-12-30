// src/tests/layers/meta/semantic.rs
//
// Tests for the semantic relationship model (semantic plan Phase 0):
// EntityRef identity semantics, SemanticEdge construction, and the default
// empty MetaLayer::extract_semantic_edges().

use crate::compression::Fidelity;
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};
use crate::layers::meta::{MetaLayer, MetaLayerOutput};

#[cfg(feature = "angular")]
#[test]
fn issue_192_recorded_witnesses_require_exact_current_revisions() {
    use crate::layers::meta::semantic::SemanticDependency;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("activation.json");
    std::fs::write(&path, b"predecessor").unwrap();
    let before = SemanticDependency::current(path.to_str().unwrap().to_owned());
    let unrelated = SemanticDependency {
        file_path: "unrelated".into(),
        source_hash: Some("historical".into()),
    };
    assert!(SemanticDependency::recorded_current(
        &[unrelated, before.clone()],
        std::slice::from_ref(&before)
    ));

    std::fs::write(&path, b"successor").unwrap();
    let after = SemanticDependency::current(before.file_path.clone());
    assert!(!SemanticDependency::recorded_current(
        std::slice::from_ref(&before),
        std::slice::from_ref(&after)
    ));
    assert!(!SemanticDependency::recorded_current(
        std::slice::from_ref(&before),
        std::slice::from_ref(&before)
    ));
    assert!(SemanticDependency::recorded_current(
        std::slice::from_ref(&after),
        std::slice::from_ref(&after)
    ));
    assert!(SemanticDependency::recorded_current(
        std::slice::from_ref(&after),
        [&after].into_iter().chain([&after]),
    ));
    assert!(!SemanticDependency::recorded_current(
        &[before.clone(), after.clone()],
        [&after].into_iter().chain([&before]),
    ));
}

#[test]
fn issue_192_dependency_groups_compare_against_one_operation_observation() {
    use crate::layers::meta::semantic::SemanticDependency;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("inputs");
    std::fs::write(&path, b"before").unwrap();
    let before = SemanticDependency::current(path.to_str().unwrap().to_owned());
    let mut observed = std::collections::HashMap::new();
    assert!(SemanticDependency::revisions_current_in(
        [before.revision()],
        &mut observed,
    ));

    std::fs::write(&path, b"after").unwrap();
    let after = SemanticDependency::current(before.file_path.clone());
    assert!(SemanticDependency::revisions_current_in(
        [before.revision()],
        &mut observed,
    ));
    assert!(!SemanticDependency::revisions_current_in(
        [after.revision()],
        &mut observed,
    ));
    assert_eq!(observed.len(), 1);
    assert!(!SemanticDependency::all_current(std::slice::from_ref(&before)));
    assert!(SemanticDependency::all_current(std::slice::from_ref(&after)));
}

#[test]
fn entity_ref_equality_ignores_file() {
    let a = EntityRef::new("angular", "Component", "UserComponent");
    let b = EntityRef::new("angular", "Component", "UserComponent");
    let c = EntityRef::new("angular", "Component", "UserComponent")
        .with_file("other/path/file.ts".to_string());

    assert_eq!(a, b);
    // file must NOT participate in identity matching (plan U1).
    assert_eq!(a, c);
}

#[test]
fn entity_ref_identity_distinguishes_all_identity_fields() {
    let base = EntityRef::new("angular", "Component", "UserComponent");
    assert_ne!(base, EntityRef::new("ngrx", "Component", "UserComponent"));
    assert_ne!(base, EntityRef::new("angular", "Service", "UserComponent"));
    assert_ne!(
        base,
        EntityRef::new("angular", "Component", "OtherComponent")
    );
}

#[test]
fn entity_ref_hash_matches_identity() {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    fn hash_of(e: &EntityRef) -> u64 {
        let mut hasher = DefaultHasher::new();
        e.hash(&mut hasher);
        hasher.finish()
    }

    let a = EntityRef::new("angular", "Component", "UserComponent");
    let same_identity =
        EntityRef::new("angular", "Component", "UserComponent").with_file("p.ts".to_string());
    assert_eq!(hash_of(&a), hash_of(&same_identity));

    let different = EntityRef::new("angular", "Component", "AdminComponent");
    assert_ne!(hash_of(&a), hash_of(&different));
}

#[test]
fn semantic_edge_construction() {
    let edge = SemanticEdge {
        relation: SemanticRelation::RouteMapsTo,
        subject: EntityRef::new("angular", "Route", "/users"),
        object: EntityRef::new("angular", "Component", "UserComponent"),
        layer: "angular",
        call_evidence: None,
    };
    assert_eq!(edge.relation, SemanticRelation::RouteMapsTo);
    assert_eq!(edge.layer, "angular");
    assert_eq!(edge.subject, EntityRef::new("angular", "Route", "/users"));
    assert_eq!(
        edge.object,
        EntityRef::new("angular", "Component", "UserComponent")
    );
}

#[test]
fn tests_relation_serializes_through_shared_semantic_contract() {
    let edge = SemanticEdge {
        relation: SemanticRelation::Tests,
        subject: EntityRef::new("dotnet", "TestClass", "AccountsControllerTests"),
        object: EntityRef::new("dotnet", "Class", "AccountsController"),
        layer: "dotnet",
        call_evidence: None,
    };
    let value = serde_json::to_value(edge).expect("serialize Tests relation");
    assert_eq!(value["relation"], "Tests");
}

/// Minimal meta-layer implementing the trait WITHOUT overriding
/// extract_semantic_edges() -- the default empty impl must be used.
struct DefaultEdgesLayer;

impl MetaLayer for DefaultEdgesLayer {
    fn name(&self) -> &'static str {
        "default_edges_test"
    }

    fn is_applicable(
        &self,
        _source: &str,
        _path: &std::path::Path,
        _config: Option<&crate::config::CleanCtxConfig>,
    ) -> bool {
        true
    }

    fn enrich(
        &self,
        _source: &str,
        _class_captures: &[String],
        _fidelity: Fidelity,
        _config: Option<&crate::config::CleanCtxConfig>,
    ) -> Option<MetaLayerOutput> {
        None
    }
}

#[test]
fn extract_semantic_edges_default_is_empty() {
    let layer = DefaultEdgesLayer;
    let edges = layer.extract_semantic_edges("source()", &[], Fidelity::Low, None);
    assert!(edges.is_empty());
}
