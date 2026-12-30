use crate::angular_meta::ngrx::{direct_imports, extract_ngrx_shape, factory_profile};
use crate::compression::Fidelity;

const SOURCE: &str = r#"
import { Component } from '@angular/core';
import { Store } from '@ngrx/store';
import { SET_AUDIT } from './legacy.actions';
@Component({selector: 'audit-dispatch', template: ''})
export class DispatchProbe {
  constructor(private store: Store<unknown>) {}
  send() { this.store.dispatch({type: SET_AUDIT, payload: 1}); }
}
"#;

fn candidates(source: &str) -> Vec<crate::layers::meta::semantic::SemanticEdge> {
    let shape = extract_ngrx_shape(source, Fidelity::High).expect("NgRx shape");
    direct_imports::candidates("/fixture/dispatch.component.ts", source, &shape, None, None, factory_profile::profile())
}

#[test]
fn direct_unaliased_named_import_produces_only_an_unresolved_workspace_carrier() {
    let edges = candidates(SOURCE);
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].subject.name, "DispatchProbe");
    assert_eq!(edges[0].object.name, "SET_AUDIT");
    assert_eq!(edges[0].object.file.as_deref(), Some("./legacy.actions"));
    assert_eq!(edges[0].layer, direct_imports::REFINEMENT_LAYER);

    let (_, tree) = crate::ir::invocation_evidence::collect_typescript_source_with_tree(SOURCE).unwrap();
    let owner = "/fixture/dispatch.component.ts";
    let shape = extract_ngrx_shape(SOURCE, Fidelity::High).unwrap();
    let imports = crate::ir::typescript_value_import_binding::ValueImportIndex::new(owner, SOURCE, tree.root_node());
    crate::work_observations_af_perf_002::reset();
    let reused = direct_imports::candidates(owner, SOURCE, &shape, Some(&tree), Some(&imports), factory_profile::profile());
    assert_eq!(reused.len(), edges.len());
    assert_eq!(reused[0].object.file, edges[0].object.file);
    assert_eq!(crate::work_observations_af_perf_002::snapshot().typescript_value_import_index_builds, 0);
    let different_owner = direct_imports::candidates("/fixture/other.component.ts", SOURCE, &shape, Some(&tree), Some(&imports), factory_profile::profile());
    assert_eq!(different_owner.len(), edges.len());
    assert_eq!(crate::work_observations_af_perf_002::snapshot().typescript_value_import_index_builds, 1);
}

#[test]
fn shadow_alias_namespace_and_nonrelative_imports_refuse_local_authority() {
    for source in [
        SOURCE.replace("send() {", "send() { const SET_AUDIT = other;"),
        SOURCE
            .replace("{ SET_AUDIT }", "{ SET_AUDIT as SET }")
            .replace("type: SET_AUDIT", "type: SET"),
        SOURCE
            .replace("{ SET_AUDIT }", "* as Actions")
            .replace("type: SET_AUDIT", "type: Actions.SET_AUDIT"),
        SOURCE.replace("'./legacy.actions'", "'@app/legacy.actions'"),
        SOURCE.replace("import { SET_AUDIT }", "import type { SET_AUDIT }"),
        SOURCE.replace("  send() {", "  send(SET_AUDIT: string) {"),
        SOURCE.replace("import { SET_AUDIT }", "import { type SET_AUDIT }"),
        SOURCE.replace("type: SET_AUDIT", "type: SET_AUDIT, type: other"),
        SOURCE.replace("type: SET_AUDIT", "type: SET_AUDIT, type"),
        SOURCE.replace("type: SET_AUDIT", "type: SET_AUDIT, ...unknown"),
        SOURCE.replace("type: SET_AUDIT", "type: SET_AUDIT, [key]: other"),
    ] {
        assert!(candidates(&source).is_empty(), "{source}");
    }
}

#[test]
fn object_dispatch_uses_the_exact_discriminant_property_span() {
    let source = SOURCE.replace("type: SET_AUDIT", "prototype: other, 'type': SET_AUDIT");
    let edges = candidates(&source);
    let [edge] = edges.as_slice() else { panic!("one exact action import carrier") };
    assert_eq!(edge.object.name, "SET_AUDIT");
    assert_eq!(edge.object.file.as_deref(), Some("./legacy.actions"));
}

#[test]
fn issue_192_ngrx_object_evidence_projects_registration_in_the_shared_walk() {
    use crate::angular_meta::ngrx::{object_actions, object_registration};
    let source = "import { StoreModule } from '@ngrx/store'; import { reducers } from './state'; StoreModule.forRoot(reducers);";
    let owner = "/fixture/app.ts";
    let (_, tree) = crate::ir::invocation_evidence::collect_typescript_source_with_tree(source).unwrap();
    let imports = crate::ir::typescript_value_import_binding::ValueImportIndex::new(owner, source, tree.root_node());
    let mut pending = vec![tree.root_node()];
    let mut expected_visits = 0;
    while let Some(node) = pending.pop() {
        expected_visits += 1;
        pending.extend(node.named_children(&mut node.walk()));
    }
    let standalone = object_registration::evidence(owner, source);
    crate::work_observations_af_perf_002::reset();
    let shared = object_actions::evidence(owner, source, Some(&tree), Some(&imports));
    let [baseline] = standalone.as_slice() else { panic!("one reducer map registration") };
    let [projected] = shared.as_slice() else { panic!("one registration in the combined walk") };
    assert_eq!((projected.relation, &projected.subject, &projected.object, &projected.object.file),
        (baseline.relation, &baseline.subject, &baseline.object, &baseline.object.file));
    let work = crate::work_observations_af_perf_002::snapshot();
    assert_eq!(work.ngrx_object_evidence_node_visits, expected_visits);
    assert_eq!(work.typescript_value_import_index_builds, 0);
    let registrations =
        object_registration::collect_registrations(owner, source, tree.root_node(), &imports, factory_profile::profile());
    assert_eq!(registrations.len(), 1);
    let terms =
        object_actions::hydration_terms(owner, source, tree.root_node(), &imports, &registrations, factory_profile::profile());
    assert_eq!(terms, ["StoreModule".to_owned(), "reducers".to_owned()]);
    assert_eq!(crate::work_observations_af_perf_002::snapshot().typescript_value_import_index_builds, 0);
}

#[test]
fn issue_192_ngrx_hydration_scans_each_canonical_map_once() {
    use crate::angular_meta::ngrx::{object_actions, object_registration};
    use crate::work_observations_af_perf_002 as work;

    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("state.ts"),
        "import { auditReducer, logReducer } from './audit'; export const reducers = { audit: auditReducer, log: logReducer };",
    )
    .unwrap();
    let owner = directory.path().join("app.ts");
    let owner = owner.to_str().unwrap();
    let source = r#"
        import { StoreModule } from '@ngrx/store';
        import { reducers } from './state';
        import { reducers as sameMap } from './state.ts';
        StoreModule.forRoot(reducers);
        StoreModule.forRoot(sameMap);
    "#;
    let tree = object_registration::parse(source).unwrap();
    let root = tree.root_node();
    let imports = crate::ir::typescript_value_import_binding::ValueImportIndex::new(owner, source, root);
    let registrations = object_registration::collect_registrations(owner, source, root, &imports, factory_profile::profile());
    assert_eq!(registrations.len(), 2);
    work::reset();
    let terms = object_actions::hydration_terms(owner, source, root, &imports, &registrations, factory_profile::profile());
    assert_eq!(terms, ["StoreModule", "auditReducer", "logReducer", "reducers"]);
    let counts = work::snapshot();
    assert_eq!(counts.ngrx_hydration_map_scans, 1);
    assert_eq!(counts.typescript_value_import_index_builds, 1);
}
