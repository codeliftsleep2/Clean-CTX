use super::{BTreeSet, Shadow};
use crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact;
use std::path::PathBuf;

pub(super) fn check_field_recapture(
    shadow: &Shadow,
    artifact: &SemanticCompilationArtifact,
    source: &str,
    scopes: &[PathBuf],
) {
    let authority = artifact.typescript_authority();
    let recapture = |fields: &BTreeSet<String>| {
        assert_eq!(
            fields.iter().map(String::as_str).collect::<Vec<_>>(),
            ["uncapturedProfileField"]
        );
        authority.recapture_with_fields(source, scopes, None, fields, None)
    };
    let work =
        || crate::work_observations_af_perf_002::snapshot().angular_catalog_graph_comparisons;
    let before = work();
    let admitted = shadow
        .compare_with_acquisition(authority, source, artifact.semantic_edges(), recapture)
        .unwrap();
    assert!(admitted.recapture_attempted && admitted.recapture_admitted);
    assert_eq!(work() - before, 1);
    assert_eq!(
        (admitted.agreed, admitted.competing, admitted.unresolved),
        (5, 1, 1)
    );
    assert_eq!(admitted.uncovered_literal_demands, 0);
    assert!(!authority.covers_acquisition(
        crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION,
        &["uncapturedProfileField"],
        &[],
    ));

    let before = work();
    let refused = shadow
        .compare_with_acquisition(authority, source, artifact.semantic_edges(), |fields| {
            let mut extended = recapture(fields)?;
            extended.declaration_facets.clear();
            Some(extended)
        })
        .unwrap();
    assert!(refused.recapture_attempted && !refused.recapture_admitted);
    assert_eq!(work() - before, 1);
    assert_eq!(refused.uncovered_literal_demands, 3);

    let unchanged = shadow
        .compare_with_acquisition(authority, source, artifact.semantic_edges(), |_| {
            Some(authority.clone())
        })
        .unwrap();
    assert!(unchanged.recapture_attempted && !unchanged.recapture_admitted);

    use crate::angular_meta::class_role_authority::InstalledRolePlan;
    use crate::compression::Fidelity;
    use crate::mcp::semantic_compilation::compile::{
        CompilationRequest, compile_source_artifact_in_operation,
    };
    let plan = InstalledRolePlan {
        plan: Some(shadow.active.plan.clone()),
        class_enrolled: true,
        member_plan: None,
        member_dependencies: Vec::new(),
        routes: None,
        written_shapes: None,
        scope: shadow.scope.clone(),
        dependencies: Vec::new(),
    };
    assert_eq!(
        plan.uncovered_fields(authority, source),
        BTreeSet::from(["uncapturedProfileField".to_owned()]),
    );
    let unenrolled = InstalledRolePlan {
        class_enrolled: false,
        ..plan.clone()
    };
    assert!(unenrolled.uncovered_fields(authority, source).is_empty());
    let stale = InstalledRolePlan {
        dependencies: vec![crate::layers::meta::semantic::SemanticDependency {
            file_path: artifact.canonical_owner().to_owned(),
            source_hash: Some("stale".to_owned()),
        }],
        ..plan.clone()
    };
    assert!(stale.uncovered_fields(authority, source).is_empty());
    let installed = compile_source_artifact_in_operation(
        CompilationRequest {
            file_path: artifact.canonical_owner(),
            source,
            fidelity: Fidelity::High,
            config: &crate::tests::test_config(),
            authorized_roots: scopes,
            typescript_project: None,
            focus: None,
            skip_set: None,
            path_alias: artifact.canonical_owner(),
            previous_version: 0,
            canonical_owner: artifact.canonical_owner(),
            #[cfg(feature = "csharp")]
            csharp_authority: None,
        },
        None,
        |_| Some(plan.clone()),
        #[cfg(feature = "csharp")]
        |_| None,
    )
    .unwrap();
    let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
    let installed_authority = installed.typescript_authority();
    assert!(installed_authority.covers_acquisition(generation, &["uncapturedProfileField"], &[]));
    assert!(!installed_authority.covers_acquisition(generation, &["mustNotBeAcquired"], &[]));
    assert!(super::compatible_extension(authority, installed_authority));
    assert!(!authority.preserves_acquisition_of(installed_authority));
    assert!(!super::compatible_extension(installed_authority, authority));
    assert!(installed_authority
        .recapture_with_fields(source, scopes, None, ["uncapturedProfileField"], None)
        .is_none());

    let mut incomplete = installed_authority.clone();
    incomplete.demanded_occurrences.clear();
    assert!(plan.uncovered_fields(&incomplete, source).is_empty());
    let covered_but_unavailable = shadow
        .compare_with_acquisition(&incomplete, source, artifact.semantic_edges(), |_| {
            panic!("a covered field with missing evidence must not trigger recapture")
        })
        .unwrap();
    assert!(!covered_but_unavailable.recapture_attempted);
    assert!(covered_but_unavailable.uncovered_fields.is_empty());
    assert!(covered_but_unavailable.uncovered_literal_demands > 0);
}
