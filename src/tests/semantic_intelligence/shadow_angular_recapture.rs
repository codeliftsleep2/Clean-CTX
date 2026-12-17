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
    assert_eq!(admitted.uncovered_boolean_demands, 0);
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
    assert_eq!(refused.uncovered_boolean_demands, 3);
}
