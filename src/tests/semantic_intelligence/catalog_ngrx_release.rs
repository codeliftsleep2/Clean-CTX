use super::*;
use crate::angular_meta::ngrx::{object_actions, object_registration};
use crate::ir::typescript_value_import_binding::ValueImportIndex;
use crate::semantic_intelligence::catalog::{Output, written_shapes};

#[test]
fn semantic_catalog_ngrx_activation_pins_previous_plan_and_retires_recipe() {
    let first = written_shapes::embedded_ngrx_package();
    let mut changed = first.clone();
    changed.revision = 2;
    changed.descriptors[0].revision = 2;
    changed.rules[0].descriptor_revision = 2;
    let mut rows: serde_json::Value = serde_json::from_str(&changed.rules[0].claim).unwrap();
    let registration = rows.as_array_mut().unwrap().iter_mut()
        .find(|row| row["name"] == "forRoot").unwrap();
    registration["registration"]["argument"] = 1.into();
    changed.rules[0].claim = rows.to_string();
    let mut removed = changed.clone();
    removed.revision = 3;
    removed.descriptors[0].revision = 3;
    removed.rules.clear();
    let forms = written_shapes::embedded_package();
    let formly_slot = &forms.descriptors.iter()
        .find(|descriptor| descriptor.output == Output::FormlyShape).unwrap().name;
    let revisions = [&first, &changed, &removed, &forms].map(|package| Revision {
        namespace: package.namespace.clone(),
        revision: package.revision,
    });
    let bytes = [&first, &changed, &removed, &forms].map(|package| serde_json::to_vec(package).unwrap());
    let trust = Trust {
        approved: revisions.iter().cloned().zip(bytes.iter().map(|bytes| Sha256::digest(bytes).into())).collect(),
        revoked: BTreeSet::new(),
        delegated_packages: BTreeMap::new(),
    };
    let limits = Limits { packages: limit(2), package_bytes: limit(32_768), candidates: limit(1), expression: limit(1) };
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&mut db).unwrap();
    for bytes in &bytes {
        install(&mut db, bytes, &trust, limits).unwrap();
    }
    let mut activate_revision = |epoch, index: usize| {
        activate(&mut db, epoch, &[revisions[index].clone(), revisions[3].clone()], &trust, limits, decode_claim).unwrap()
    };
    let baseline = activate_revision(None, 0);
    let updated = activate_revision(Some(baseline.epoch), 1);
    let retired = activate_revision(Some(updated.epoch), 2);

    let owner = "/fixture/app.ts";
    let source = "import { StoreModule } from '@ngrx/store'; import { oldMap, newMap } from './state'; StoreModule.forRoot(oldMap, newMap);";
    let tree = object_registration::parse(source).unwrap();
    let imports = ValueImportIndex::new(owner, source, tree.root_node());
    let project = |plan: &Plan<String>| {
        plan.ngrx_factory_profile().map(|profile| {
            object_actions::evidence_with_profile(owner, source, Some(&tree), Some(&imports), profile)
                .into_iter().map(|edge| edge.object.name).collect::<Vec<_>>()
        })
    };
    assert_eq!(project(&baseline.plan).unwrap(), ["oldMap"]);
    assert_eq!(project(&updated.plan).unwrap(), ["newMap"]);
    assert!(project(&retired.plan).is_none());
    assert_eq!(
        baseline.plan.definition_revision(formly_slot, Output::FormlyShape).unwrap().digest,
        retired.plan.definition_revision(formly_slot, Output::FormlyShape).unwrap().digest,
    );
    assert!(retired.plan.formly_profile().is_some());
    let digest = |snapshot: &Plan<String>| {
        written_shapes::compatibility_digest([0; 32], [false; 2], true, Some(snapshot)).unwrap()
    };
    assert_ne!(digest(&baseline.plan), digest(&updated.plan));
    assert_ne!(digest(&updated.plan), digest(&retired.plan));
    assert_ne!(digest(&baseline.plan), digest(&retired.plan));

    use crate::angular_meta::{class_role_authority::InstalledRolePlan, form_shapes::InstalledWrittenProjection};
    use crate::compression::Fidelity;
    use crate::ir::compiler::IRCompiler;
    use crate::layers::meta::semantic::SemanticDependency;
    use crate::workspace::scope::WorkspaceScope;
    let root = tempfile::tempdir().unwrap();
    let owner = root.path().join("app.ts");
    let owner = owner.to_str().unwrap();
    let witness = root.path().join("activation");
    std::fs::write(&witness, "current").unwrap();
    let dependency = SemanticDependency::current(witness.to_str().unwrap().to_owned());
    let scope = WorkspaceScope::new(root.path().to_str(), &[]).unwrap();
    let compile = |plan: Option<std::sync::Arc<Plan<String>>>| {
        let config = crate::tests::test_config();
        let mut compiler = IRCompiler::new();
        compiler.set_config(config.clone());
        compiler.add_language_layer(Box::new(crate::ir::layers::typescript::TypeScriptLayer::new()));
        compiler.installed_angular_roles = Some(InstalledRolePlan {
            plan: None,
            class_enrolled: false,
            member_plan: None,
            scope: scope.clone(),
            dependencies: Vec::new(),
            member_dependencies: Vec::new(),
            routes: None,
            written_shapes: Some(InstalledWrittenProjection {
                owner: owner.to_owned(), enrolled: [false; 2], ngrx_enrolled: true,
                plan: plan.clone(), dependencies: vec![dependency.clone()],
            }),
        });
        let (language, query) = crate::compression::language::language_for_extension("ts").unwrap();
        let compiled = compiler.compile_focused(source, owner, Some(owner), language, query, Fidelity::High, None, None).unwrap();
        let mut artifact = crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact::from_compiler(
            compiled, &mut compiler, crate::cache::content_hash(source.as_bytes()), owner.to_owned(),
            source, Fidelity::High, std::path::Path::new(owner), &config, "ts", None,
        ).unwrap();
        assert!(artifact.semantic_dependencies().contains(&dependency));
        let retained = artifact.take_retained_authority();
        let projection = retained.angular_written_projection.as_ref().expect("the artifact carries live admission");
        assert_eq!(projection.owner, owner);
        assert_eq!(projection.dependencies, [dependency.clone()]);
        assert_eq!(projection.plan.as_ref().zip(plan.as_ref()).is_some_and(|(actual, expected)| {
            std::sync::Arc::ptr_eq(actual, expected)
        }), plan.is_some());
        let decoded: crate::mcp::semantic_compilation::retained::RetainedAuthority =
            serde_json::from_str(&serde_json::to_string(&retained).unwrap()).unwrap();
        assert!(decoded.angular_written_projection.is_none());
        artifact.semantic_edges().iter()
            .filter(|edge| edge.layer == object_registration::MAP_LAYER)
            .map(|edge| edge.object.name.clone()).collect::<Vec<_>>()
    };
    crate::work_observations_af_perf_002::reset();
    assert_eq!(compile(Some(baseline.plan.clone())), ["oldMap"]);
    assert_eq!(crate::work_observations_af_perf_002::snapshot().angular_written_projection_witness_checks, 1);
    assert_eq!(compile(Some(updated.plan.clone())), ["newMap"]);
    assert!(compile(Some(retired.plan.clone())).is_empty());
    assert!(compile(None).is_empty());
    std::fs::write(&witness, "stale").unwrap();
    assert!(compile(Some(updated.plan)).is_empty());
}
