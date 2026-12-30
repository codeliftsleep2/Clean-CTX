use super::*;
use crate::angular_meta::form_shapes::FormShapeEvidence;
use crate::compression::Fidelity;
use crate::semantic_intelligence::catalog::{Output, written_shapes::embedded_package};

#[test]
fn semantic_catalog_form_shape_revisions_pin_native_capture() {
    let first = embedded_package();
    let reactive = first.descriptors.iter().find(|descriptor| descriptor.output == Output::ReactiveFormsShape).unwrap().name.clone();
    let formly = first.descriptors.iter().find(|descriptor| descriptor.output == Output::FormlyShape).unwrap().name.clone();
    let mut next = first.clone();
    next.revision = 2;
    next.descriptors.iter_mut().find(|descriptor| descriptor.name == reactive).unwrap().revision = 2;
    let rule = next.rules.iter_mut().find(|rule| rule.descriptor == reactive).unwrap();
    rule.descriptor_revision = 2;
    rule.claim = rule.claim.replace("\"group_fields_argument\": 0", "\"group_fields_argument\": 1")
        .replace("\"name\":\"validators\"", "\"name\":\"checks\"");
    let mut retired = next.clone();
    retired.revision = 3;
    retired.descriptors.iter_mut().find(|descriptor| descriptor.name == reactive).unwrap().revision = 3;
    retired.rules.retain(|rule| rule.descriptor != reactive);

    let revisions = [&first, &next, &retired].map(|package| Revision {
        namespace: package.namespace.clone(), revision: package.revision,
    });
    let bytes = [&first, &next, &retired].map(|package| serde_json::to_vec(package).unwrap());
    let trust = Trust {
        approved: revisions.iter().cloned().zip(bytes.iter().map(|bytes| Sha256::digest(bytes).into())).collect(),
        revoked: BTreeSet::new(), delegated_packages: BTreeMap::new(),
    };
    let limits = Limits { packages: limit(1), package_bytes: limit(16_384), candidates: limit(2), expression: limit(1) };
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&mut db).unwrap();
    let mut epoch = None;
    let mut snapshots = Vec::new();
    for (bytes, revision) in bytes.iter().zip(revisions) {
        install(&mut db, bytes, &trust, limits).unwrap();
        let snapshot = activate(&mut db, epoch, &[revision], &trust, limits, decode_claim).unwrap();
        epoch = Some(snapshot.epoch);
        snapshots.push(snapshot);
    }
    let [predecessor, successor, retirement] = snapshots.as_slice() else { panic!("three activations") };
    assert_ne!(predecessor.plan.definition_revision(&reactive, Output::ReactiveFormsShape).unwrap().digest,
        successor.plan.definition_revision(&reactive, Output::ReactiveFormsShape).unwrap().digest);
    assert_eq!(predecessor.plan.definition_revision(&formly, Output::FormlyShape).unwrap().digest,
        retirement.plan.definition_revision(&formly, Output::FormlyShape).unwrap().digest);

    let source = "import {FormGroup,FormControl,Validators} from '@angular/forms';\n\
        import '@ngx-formly/core'; const fields = [{key:'independent',type:'input'}];\n\
        const form = new FormGroup({old: new FormControl('', {validators:[Validators.required]})},\n\
            {next: new FormControl('', {checks:[Validators.email]})});";
    let regions = crate::meta_util::LexicalRegions::new(source);
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&crate::compression::language::safe_typescript_language().unwrap()).unwrap();
    let tree = parser.parse(source, None).unwrap();
    let imports = crate::ir::typescript_value_import_binding::ValueImportIndex::new("forms.ts", source, tree.root_node());
    let mut pinned = FormShapeEvidence::new_with_catalog(source, &regions, Some(&tree), Some(&predecessor.plan), Some(&predecessor.plan)).with_imports(Some(&imports));
    crate::work_observations_af_perf_002::reset();
    let old = pinned.take_reactive().unwrap().render(Fidelity::High);
    let unchanged = pinned.take_formly().unwrap().render(Fidelity::High);
    assert!(old.contains("ctrls=[old]"));
    assert!(old.contains("Φvalidator:old → [required]"));
    assert!(unchanged.contains("independent"));
    let mut revised = FormShapeEvidence::new_with_catalog(source, &regions, Some(&tree), Some(&successor.plan), Some(&successor.plan)).with_imports(Some(&imports));
    let new = revised.take_reactive().unwrap().render(Fidelity::High);
    assert!(new.contains("ctrls=[next]"));
    assert!(new.contains("Φvalidator:next → [email]"));
    assert_eq!(revised.take_formly().unwrap().render(Fidelity::High), unchanged);
    let mut removed = FormShapeEvidence::new_with_catalog(source, &regions, Some(&tree), Some(&retirement.plan), Some(&retirement.plan)).with_imports(Some(&imports));
    assert!(removed.take_reactive().is_none());
    assert_eq!(removed.take_formly().unwrap().render(Fidelity::High), unchanged);
    let counts = crate::work_observations_af_perf_002::snapshot();
    assert_eq!(counts.typescript_value_import_index_builds, 1);
    assert_eq!(counts.form_shape_parses, 0);
    assert_eq!(counts.reactive_form_evaluations, 2);
    assert_eq!(counts.formly_evaluations, 3);

    let mut competing = first.clone();
    let mut another = competing.rules.iter().find(|rule| rule.descriptor == reactive).unwrap().clone();
    another.id = "equivalent-form-shape".into();
    let mut tree: serde_json::Value = serde_json::from_str(&another.claim).unwrap();
    tree["apis"].as_array_mut().unwrap().reverse();
    another.claim = serde_json::to_string(&tree).unwrap();
    competing.rules.push(another);
    let equivalent = Plan::compile([competing.clone()], limit(2), limit(1), decode_claim).unwrap();
    assert!(equivalent.reactive_forms_profile().is_some());
    competing.rules.last_mut().unwrap().claim = next.rules.iter().find(|rule| rule.descriptor == reactive).unwrap().claim.clone();
    let conflict = Plan::compile([competing.clone()], limit(2), limit(1), decode_claim).unwrap();
    assert!(conflict.reactive_forms_profile().is_none());
    assert!(conflict.formly_profile().is_some());
    competing.rules.last_mut().unwrap().recognition[0].push(Condition { atom: Atom::PackageExport, negated: false });
    assert!(matches!(Plan::compile([competing], limit(2), limit(2), decode_claim), Err(CompileError::InvalidRule)));
}

#[cfg(feature = "angular")]
#[test]
fn semantic_catalog_form_shape_compiler_uses_enrolled_witnessed_plan() {
    use crate::angular_meta::{class_role_authority::InstalledRolePlan, form_shapes::InstalledWrittenProjection};
    use crate::ir::{compiler::IRCompiler, opcodes::CoreOp};
    use crate::layers::meta::semantic::SemanticDependency;
    use crate::workspace::scope::WorkspaceScope;
    use std::sync::Arc;

    let root = tempfile::tempdir().unwrap();
    let owner = root.path().join("forms.ts");
    let owner = owner.to_str().unwrap();
    let source = "import {FormGroup,FormControl,Validators} from '@angular/forms';\n\
        import '@ngx-formly/core'; const fields = [{key:'independent',type:'input'}];\n\
        const form = new FormGroup({old: new FormControl('', {validators:[Validators.required]})},\n\
            {next: new FormControl('', {checks:[Validators.email]})});";
    std::fs::write(owner, source).unwrap();
    let witness = root.path().join("activation");
    std::fs::write(&witness, "current").unwrap();
    let dependency = SemanticDependency::current(witness.to_str().unwrap().to_owned());
    let mut successor = embedded_package();
    successor.revision = 2;
    let slot = successor.descriptors.iter().find(|descriptor| descriptor.output == Output::ReactiveFormsShape).unwrap().name.clone();
    successor.descriptors.iter_mut().find(|descriptor| descriptor.name == slot).unwrap().revision = 2;
    let rule = successor.rules.iter_mut().find(|rule| rule.descriptor == slot).unwrap();
    rule.descriptor_revision = 2;
    rule.claim = rule.claim.replace("\"group_fields_argument\": 0", "\"group_fields_argument\": 1")
        .replace("\"name\":\"validators\"", "\"name\":\"checks\"");
    let mut retired = successor.clone();
    retired.revision = 3;
    retired.descriptors.iter_mut().find(|descriptor| descriptor.name == slot).unwrap().revision = 3;
    retired.rules.retain(|rule| rule.descriptor != slot);
    let plan = |package| Arc::new(Plan::compile([package], limit(1), limit(1), decode_claim).unwrap());
    let installed = InstalledRolePlan {
        plan: None, class_enrolled: false, member_plan: None,
        scope: WorkspaceScope::new(root.path().to_str(), &[]).unwrap(),
        dependencies: Vec::new(), member_dependencies: Vec::new(), routes: None,
        written_shapes: Some(InstalledWrittenProjection { owner: owner.to_owned(), enrolled: [true, false], ngrx_enrolled: false,
            plan: Some(plan(successor)), dependencies: vec![dependency.clone()] }),
    };
    let mut compiler = IRCompiler::new();
    compiler.set_config(crate::tests::test_config());
    compiler.add_language_layer(Box::new(crate::ir::layers::typescript::TypeScriptLayer::new()));
    let compile = |compiler: &mut IRCompiler, path: &str, installed: &InstalledRolePlan| {
        compiler.installed_angular_roles = installed.for_owner(path);
        let (language, query) = crate::compression::language::language_for_extension("ts").unwrap();
        let ir = compiler.compile_focused(source, path, Some(path), language, query, Fidelity::High, None, None).unwrap();
        ir.instructions.into_iter().filter_map(|instruction| match instruction {
            CoreOp::TypeAlias(marker, value) => Some((marker, value)),
            _ => None,
        }).collect::<Vec<_>>()
    };
    let marker = |markers: &[(String, String)], key, value| {
        markers.iter().any(|(marker, text)| marker == key && text.contains(value))
    };
    let revised = compile(&mut compiler, owner, &installed);
    assert!(marker(&revised, "@form", "ctrls=[next]"));
    assert!(marker(&revised, "@validator", "next → [email]"));
    assert!(revised.iter().any(|(_, value)| value.contains("independent")));
    assert!(compiler.semantic_dependencies.contains(&dependency));
    assert_eq!(compiler.angular_role_digest, Some(installed.compatibility_digest()));

    // Version-qualified recognition consumes the actual source-owned package
    // occurrence and manifest, while Formly remains independently applicable.
    let forms_package = root.path().join("node_modules/@angular/forms");
    std::fs::create_dir_all(&forms_package).unwrap();
    let manifest = forms_package.join("package.json");
    std::fs::write(&manifest, r#"{"name":"@angular/forms","version":"21.0.0","types":"index.d.ts"}"#).unwrap();
    std::fs::write(forms_package.join("index.d.ts"), "export declare class FormGroup {} export declare class FormControl {} export declare class Validators {}").unwrap();
    let authority = crate::ir::typescript_resolution::TypeScriptAuthority::capture_with_demands(
        std::path::Path::new(owner), source, &[root.path().into()], None, &[], &[],
    );
    let mut versioned = embedded_package();
    let form_rule = versioned.rules.iter_mut().find(|rule| rule.descriptor == slot).unwrap();
    form_rule.recognition[0].push(Condition { atom: Atom::ExactVersion("21.0.0".into()), negated: false });
    let mut versioned_installed = installed.clone();
    versioned_installed.written_shapes.as_mut().unwrap().plan = Some(plan(versioned));
    let missing = compile(&mut compiler, owner, &versioned_installed);
    assert!(!missing.iter().any(|(key, _)| key == "@form"));
    compiler.typescript_authority = Some(authority.clone());
    let present = compile(&mut compiler, owner, &versioned_installed);
    assert!(marker(&present, "@form", "ctrls=[old]"));
    assert!(compiler.semantic_dependencies.iter().any(|dependency| {
        crate::dictionary::path::canonical_identity_key(&dependency.file_path)
            == crate::dictionary::path::canonical_identity_key(manifest.to_str().unwrap())
    }));
    std::fs::write(&manifest, r#"{"name":"@angular/forms","version":"20.0.0","types":"index.d.ts"}"#).unwrap();
    compiler.typescript_authority = Some(authority);
    let stale_version = compile(&mut compiler, owner, &versioned_installed);
    assert_eq!(missing, stale_version);
    assert!(stale_version.iter().any(|(_, value)| value.contains("independent")));
    compiler.typescript_authority = Some(crate::ir::typescript_resolution::TypeScriptAuthority::capture_with_demands(
        std::path::Path::new(owner), source, &[root.path().into()], None, &[], &[],
    ));
    let current_other_version = compile(&mut compiler, owner, &versioned_installed);
    assert_eq!(missing, current_other_version);
    let current_manifest = compiler.semantic_dependencies.iter().find(|dependency| {
        crate::dictionary::path::canonical_identity_key(&dependency.file_path)
            == crate::dictionary::path::canonical_identity_key(manifest.to_str().unwrap())
    }).expect("the negative applicability decision retains the current manifest");
    assert!(current_manifest.is_current());
    compiler.typescript_authority = None;

    let retained = crate::mcp::semantic_compilation::retained::RetainedAuthority {
        angular_written_projection: installed.written_shapes.clone(),
        ..Default::default()
    };
    crate::work_observations_af_perf_002::reset();
    assert!(retained.is_current_with_dependencies("source-revision", std::slice::from_ref(&dependency)));
    assert_eq!(crate::work_observations_af_perf_002::snapshot().semantic_dependency_hash_reads, 1);
    let mut crossed = dependency.clone();
    crossed.source_hash = Some("other-revision".into());
    assert!(!retained.is_current_with_dependencies("source-revision", &[crossed]));
    let decoded: crate::mcp::semantic_compilation::retained::RetainedAuthority =
        serde_json::from_str(&serde_json::to_string(&retained).unwrap()).unwrap();
    assert!(decoded.angular_written_projection.is_none(), "decoding cannot confer current projection admission");
    let mut removed = installed.clone();
    removed.written_shapes.as_mut().unwrap().plan = Some(plan(retired));
    assert_ne!(installed.compatibility_digest(), removed.compatibility_digest());
    let markers = compile(&mut compiler, owner, &removed);
    assert!(!markers.iter().any(|(key, _)| key == "@form" || key == "@validator"));
    assert!(markers.iter().any(|(_, value)| value.contains("independent")));

    std::fs::write(&witness, "retired").unwrap();
    let stale = compile(&mut compiler, owner, &installed);
    assert_eq!(markers, stale);
    assert!(!dependency.is_current());
    assert!(!retained.is_current("source-revision"));
    assert!(compiler.semantic_dependencies.contains(&dependency));
    let outside = tempfile::tempdir().unwrap();
    let outside_owner = outside.path().join("forms.ts");
    let outside_owner = outside_owner.to_str().unwrap();
    std::fs::write(outside_owner, source).unwrap();
    let embedded = compile(&mut compiler, outside_owner, &installed);
    assert!(marker(&embedded, "@form", "ctrls=[old]"));
    assert!(marker(&embedded, "@validator", "old → [required]"));
}
