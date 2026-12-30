use super::*;
use crate::semantic_intelligence::catalog::{Plan, written_shapes::embedded_ngrx_package};
use std::num::NonZeroUsize;

#[test]
fn issue_192_ngrx_dependencies_reuse_written_import_index() {
    let root = tempfile::tempdir().unwrap();
    let owner = root.path().join("app.ts");
    let named = root.path().join("state.ts");
    let type_only = root.path().join("types.ts");
    std::fs::write(&named, "export const state = {};").unwrap();
    std::fs::write(&type_only, "export interface State {}").unwrap();
    let source = "import { StoreModule } from '@ngrx/store'; import './state'; import { state } from './state'; import type { State } from './types'; StoreModule.forRoot(state);";
    let owner = owner.to_str().unwrap();
    let tree = parse(source).unwrap();
    let imports = ValueImportIndex::new(owner, source, tree.root_node());
    assert_eq!(imports.written_relative_modules().count(), 2);
    crate::work_observations_af_perf_002::reset();
    let evaluate = crate::angular_meta::ngrx::object_actions::evaluate_with_profile;
    let (edges, dependencies) = evaluate(owner, source, Some(&tree), Some(&imports), profile(), (owner, false));
    assert!(edges.iter().any(|edge| edge.layer == MAP_LAYER && edge.object.name == "state"));
    assert_eq!(dependencies.len(), 2);
    for path in [named, type_only] {
        let expected = crate::dictionary::path::canonical_identity_key(path.to_str().unwrap());
        assert!(dependencies.iter().any(|entry| entry.file_path == expected && entry.source_hash.is_some()));
    }
    assert_eq!(crate::work_observations_af_perf_002::snapshot().typescript_value_import_index_builds, 0);
    let (fallback_edges, fallback_dependencies) = evaluate(owner, source, None, None, profile(), (owner, false));
    assert_eq!(fallback_edges.len(), edges.len());
    assert_eq!(fallback_dependencies, dependencies);
    assert_eq!(crate::work_observations_af_perf_002::snapshot().typescript_value_import_index_builds, 1);
}

#[test]
fn issue_192_ngrx_registration_recipe_pins_compatible_native_selection() {
    let reference = include_str!("../../angular_meta/ngrx/factory-reference.json");
    let mut definitions: serde_json::Value = serde_json::from_str(reference).unwrap();
    let row = definitions.as_array_mut().unwrap().iter_mut()
        .find(|row| row["name"] == "forFeature").unwrap();
    row["registration"]["argument"] = 2.into();
    row["registration"]["project_reducer"] = false.into();
    let mut package = embedded_ngrx_package();
    package.revision = 2;
    package.descriptors[0].revision = 2;
    package.rules[0].descriptor_revision = 2;
    package.rules[0].claim = definitions.to_string();
    let compile = |package| Plan::compile([package], NonZeroUsize::MIN, NonZeroUsize::MIN, |claim| Some(claim.to_owned()));
    let revised = compile(package.clone()).unwrap();
    let source = "import { StoreModule } from '@ngrx/store';\n\
        import { oldReducer, newReducer } from './state';\n\
        import { StoreModule as ForeignStore } from './foreign';\n\
        StoreModule.forFeature('feature', /* recipe slots count operands */ oldReducer, newReducer);\n\
        StoreModule.forFeature(...unknownPrefix, oldReducer, newReducer);\n\
        ForeignStore.forFeature('feature', oldReducer, newReducer);";
    let owner = "/fixture/app.ts";
    let tree = parse(source).unwrap();
    let root = tree.root_node();
    let imports = ValueImportIndex::new(owner, source, root);
    let project = |profile: &Profile| {
        let mut output = Vec::new();
        walk_calls(root, &mut |call| {
            output.extend(registration(call, owner, source, root, &imports, profile));
        });
        output
    };
    crate::work_observations_af_perf_002::reset();
    let baseline = project(profile());
    assert_eq!(baseline.len(), 2);
    assert!(baseline.iter().all(|edge| edge.object.name == "oldReducer"));
    let changed = project(revised.ngrx_factory_profile().unwrap());
    let [edge] = changed.as_slice() else { panic!("one map registration under revised recipe") };
    assert_eq!(edge.object.name, "newReducer");
    assert_eq!(edge.object.file.as_deref(), Some("./state"));
    assert_eq!(edge.subject.name, "StoreModule.forFeature");
    assert_eq!(edge.layer, MAP_LAYER);
    assert_eq!(crate::work_observations_af_perf_002::snapshot().typescript_value_import_index_builds, 0);

    let combined = crate::angular_meta::ngrx::object_actions::evidence_with_profile(
        owner, source, Some(&tree), Some(&imports), revised.ngrx_factory_profile().unwrap(),
    );
    let [shared] = combined.as_slice() else { panic!("one combined registration") };
    assert_eq!(shared.subject, edge.subject);
    assert_eq!(shared.object, edge.object);
    assert_eq!(shared.object.file, edge.object.file);
    assert_eq!(crate::work_observations_af_perf_002::snapshot().typescript_value_import_index_builds, 0);

    let active = revised.ngrx_factory_profile().unwrap();
    let registrations = collect_registrations(owner, source, root, &imports, active);
    assert_eq!(registrations.len(), 1);
    let terms = hydration_terms(owner, &registrations, active);
    assert_eq!(terms, ["StoreModule", "newReducer"]);
    assert_eq!(crate::work_observations_af_perf_002::snapshot().ngrx_registration_candidate_walks, 1);

    let unrelated = "import { Widget } from './widget'; Widget.forFeature('feature', oldReducer, newReducer);";
    let unrelated_tree = parse(unrelated).unwrap();
    let unrelated_root = unrelated_tree.root_node();
    let unrelated_imports = ValueImportIndex::new(owner, unrelated, unrelated_root);
    assert!(collect_registrations(owner, unrelated, unrelated_root, &unrelated_imports, active).is_empty());
    assert_eq!(crate::work_observations_af_perf_002::snapshot().ngrx_registration_candidate_walks, 1);

    let mut crossed = definitions.clone();
    crossed.as_array_mut().unwrap().iter_mut()
        .find(|row| row["name"] == "forFeature").unwrap()["module"] = "@foreign/store".into();
    package.rules[0].claim = crossed.to_string();
    assert!(compile(package.clone()).is_err());

    let duplicate = definitions.as_array().unwrap()[0].clone();
    definitions.as_array_mut().unwrap().push(duplicate);
    package.rules[0].claim = definitions.to_string();
    assert!(compile(package).is_err());
    assert!(Profile::compile("[]").is_none());
}
