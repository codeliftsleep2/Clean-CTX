use super::*;
use crate::semantic_intelligence::catalog::builtin_roles;
use serde_json::json;
use sha2::{Digest, Sha256};

#[cfg(feature = "spring_boot")]
#[test]
fn issue_192_jvm_role_reload_preserves_enrollment_after_descriptor_removal() {
    use crate::semantic_intelligence::{catalog::Output, JvmAnnotationTarget};
    let home = tempfile::tempdir().unwrap();
    let workspace = home.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let owner = workspace.join("Service.java");
    std::fs::write(&owner, "class Service {}").unwrap();
    let profile = home.path().join("profile.json");
    let package = home.path().join("package.json");
    let ticket = home.path().join("ticket");
    let target = JvmAnnotationTarget::Type;
    let mut initial = builtin_roles("spring", "example:spring", "spring:annotation-type", &[("api.Service", "\"service\"")]);
    initial.descriptors[0].output = Output::JvmAnnotationClassification(target);
    let mut successor = builtin_roles("spring", "example:spring", "spring:other", &[("api.Service", "other")]);
    successor.revision = 2;
    let old = Revision { namespace: "spring".into(), revision: 1 };
    let new = Revision { namespace: "spring".into(), revision: 2 };
    let old_bytes = serde_json::to_vec(&initial).unwrap();
    let new_bytes = serde_json::to_vec(&successor).unwrap();
    let old_hash: [u8; 32] = Sha256::digest(&old_bytes).into();
    let new_hash: [u8; 32] = Sha256::digest(&new_bytes).into();
    let write = |revision: &Revision, bytes: &[u8]| {
        let config = json!({
            "schema": 1, "workspace": workspace, "database": home.path().join("catalog.sqlite"),
            "expected_epoch": revision.revision, "expected_packages": [revision],
            "approved": [{"revision": &old, "sha256": old_hash}, {"revision": &new, "sha256": new_hash}],
            "revoked": [], "max_packages": 1, "max_package_bytes": 4096,
            "max_candidates_per_key": 1, "max_expression_nodes": 2
        });
        std::fs::write(&profile, serde_json::to_vec(&config).unwrap()).unwrap();
        std::fs::write(&package, bytes).unwrap();
    };
    let activate_revision = |initialize| activate(Command { profile: profile.clone(), initialize, packages: vec![package.clone()] }).unwrap();
    write(&old, &old_bytes);
    assert_eq!(activate_revision(true), 1);
    std::fs::write(&ticket, "1").unwrap();
    let reader = reload::Reader::open(&profile, Some(ticket.clone())).unwrap();
    let owner = owner.to_str().unwrap();
    assert!(reader.may_have_java_capture(owner));
    let old_pin = reader.pin(owner).unwrap();
    assert!(reader.jvm_role_plan(&old_pin).has_jvm_annotation_roles());
    let old_revision = reader.jvm_role_plan(&old_pin).jvm_role_revision(target).unwrap();
    assert_eq!(old_revision.package, 1);
    assert_eq!(old_revision.descriptor, 1);
    assert!(reader.jvm_role_plan(&old_pin).jvm_role_revision(JvmAnnotationTarget::Method).is_none());

    write(&new, &new_bytes);
    assert_eq!(activate_revision(false), 2);
    std::fs::write(&ticket, "2").unwrap();
    let new_pin = reader.pin(owner).unwrap();
    assert_eq!(new_pin.active.epoch, 2);
    assert!(!reader.jvm_role_plan(&new_pin).has_jvm_annotation_roles());
    assert!(reader.jvm_role_plan(&new_pin).jvm_role_revision(target).is_none());
    assert_eq!(reader.jvm_role_plan(&old_pin).jvm_role_revision(target), Some(old_revision));
    assert!(reader.jvm_role_plan(&old_pin).has_jvm_annotation_roles());
    let unenrolled = reload::Reader::open(&profile, None).unwrap();
    assert!(!unenrolled.may_have_java_capture(owner));
    let unenrolled_pin = unenrolled.pin(owner).unwrap();
    assert!(unenrolled.jvm_role_plan(&unenrolled_pin).has_jvm_annotation_roles());
}

#[test]
fn semantic_catalog_shadow_enrollment_pins_trust_scope_and_compares_native_roles() {
    let home = tempfile::tempdir().unwrap();
    let workspace = home.path().join("workspace");
    let outside = home.path().join("outside");
    std::fs::create_dir(&workspace).unwrap();
    std::fs::create_dir(&outside).unwrap();
    let database = home.path().join("catalog.sqlite");
    let profile = home.path().join("profile.json");
    let content = serde_json::to_vec(&builtin_roles(
        "angular",
        "@angular/core",
        "angular:class-role",
        &[("Component", "Component")],
    ))
    .unwrap();
    let revision = Revision {
        namespace: "angular".into(),
        revision: 1,
    };
    let digest: [u8; 32] = Sha256::digest(&content).into();
    let mut config = json!({
        "schema": 1,
        "workspace": workspace,
        "database": database,
        "expected_epoch": 1,
        "expected_packages": [&revision],
        "approved": [{"revision": &revision, "sha256": digest}],
        "revoked": [],
        "max_packages": 1,
        "max_package_bytes": 4096,
        "max_candidates_per_key": 1,
        "max_expression_nodes": 2
    });
    let write = |config: &serde_json::Value| {
        std::fs::write(&profile, serde_json::to_vec(config).unwrap()).unwrap()
    };
    write(&config);
    let package = home.path().join("package.json");
    std::fs::write(&package, b"not trusted").unwrap();
    let initialize = || Command {
        profile: profile.clone(),
        initialize: true,
        packages: vec![package.clone()],
    };
    assert!(activate(initialize()).is_err());
    assert!(!database.exists());
    std::fs::write(&package, &content).unwrap();
    let installed = activate(initialize()).unwrap();
    assert_eq!(installed, 1);
    assert!(activate(initialize()).is_err());
    let ticket = home.path().join("ticket");
    std::fs::write(&ticket, "1").unwrap();
    let reader = reload::Reader::open(&profile, Some(ticket.clone())).unwrap();
    let enrolled = enrollment(&profile).unwrap();
    let source = "import {Component} from '@angular/core'; @Component({}) export class Panel {}";
    let capture = |root: &Path| {
        crate::tests::angular_authority_fixture::install(root);
        let file = root.join("app.ts");
        std::fs::write(&file, source).unwrap();
        TypeScriptAuthority::capture(&file, source, &[root.into()])
    };
    let inside = capture(&workspace);
    let owner = inside.source.to_str().unwrap();
    let roots = [workspace.clone()];
    let pinned = CompilationShadow::pin_with_reader(&reader, &inside, &roots, None, None).unwrap();
    use crate::layers::meta::semantic::{EntityRef, SemanticRelation};

    let declared = &inside
        .declaration_facets
        .iter()
        .find(|facet| facet.declaration.name == "Panel")
        .unwrap()
        .declaration;
    let mut exact = EntityRef::new("angular", "Component", "Panel");
    exact.canonical = Some(CanonicalEndpoint::Declaration {
        declaration: declared.into(),
        site: None,
    });
    let mut stale = exact.clone();
    if let Some(CanonicalEndpoint::Declaration { declaration, .. }) = &mut stale.canonical {
        declaration.source_hash.push_str("-stale");
    }
    stale.entity_type = "Directive";
    let edge = SemanticEdge {
        relation: SemanticRelation::Defines,
        subject: exact,
        object: stale,
        layer: "angular",
        call_evidence: None,
    };
    let mut mismatched = edge.clone();
    mismatched.subject.entity_type = "Directive";
    let mut unmatched = edge.clone();
    if let Some(CanonicalEndpoint::Declaration { declaration, .. }) =
        &mut unmatched.object.canonical
    {
        declaration.source_hash.clone_from(&declared.source_hash);
        declaration.start += 1;
    }
    if let Some(CanonicalEndpoint::Declaration { declaration, .. }) =
        &mut unmatched.subject.canonical
    {
        declaration.source = outside.join("app.ts");
    }
    let actual = enrolled
        .compare(&inside, source, &[edge, mismatched, unmatched])
        .unwrap();
    assert_eq!((actual.graph_agreed, actual.graph_different), (1, 1));
    assert_eq!((actual.graph_unresolved, actual.graph_stale), (1, 2));
    assert_eq!(
        (actual.agreed, actual.different, actual.unresolved),
        (1, 0, 0)
    );
    let foreign = capture(&outside);
    assert!(!pinned.matches(&foreign));
    let mut changed = inside.clone();
    changed.source_hash.push_str("-different");
    assert!(!pinned.matches(&changed));
    let mut changed_compiler = inside.clone();
    changed_compiler.compiler_version = match inside.compiler_version {
        Some(_) => None,
        None => Some("different-compiler".into()),
    };
    assert!(!pinned.matches(&changed_compiler));
    let mut changed_scope = inside.clone();
    changed_scope.source_only = !inside.source_only;
    assert!(!pinned.matches(&changed_scope));
    let mut changed_options = inside.clone();
    changed_options.compiler_options.insert(
        "issue192FixtureOption".into(),
        crate::ir::typescript_resolution::CompilerOption {
            value: json!(true),
            directory: inside.source.parent().unwrap().to_path_buf(),
        },
    );
    assert!(!pinned.matches(&changed_options));
    let mut changed_ownership = inside.clone();
    changed_ownership.project_ownership = if inside.project_ownership.is_some() {
        None
    } else {
        Some(crate::ir::typescript_resolution::ProjectOwnership {
            selected_explicitly: true,
            configurations: Vec::new(),
            root_candidates: Vec::new(),
            root_member: true,
        })
    };
    assert!(!pinned.matches(&changed_ownership));
    assert_eq!(
        enrolled.compare(&foreign, source, &[]).err(),
        Some(Refusal::OutsideScope)
    );
    assert_eq!(
        reader.pin_qualified(foreign.source.to_str().unwrap()).err(),
        Some(Refusal::OutsideScope),
    );
    config["expected_epoch"] = json!(installed + 1);
    write(&config);
    assert!(enrollment(&profile).is_none());
    let next = activate(Command {
        profile: profile.clone(),
        initialize: false,
        packages: Vec::new(),
    })
    .unwrap();
    assert_eq!(next, 2);
    assert_eq!(enrolled.active.epoch, 1);
    assert_eq!(enrollment(&profile).unwrap().active.epoch, 2);
    assert_eq!(reader.pin(owner).unwrap().active.epoch, 1);
    std::fs::write(&ticket, "2").unwrap();
    assert_eq!(reader.pin(owner).unwrap().active.epoch, 2);
    assert_eq!(pinned.epoch(), 1);

    config["revoked"] = json!([&revision]);
    write(&config);
    assert!(enrollment(&profile).is_none());
    std::fs::write(&ticket, "3").unwrap();
    assert_eq!(
        reader.pin_qualified(owner).err(),
        Some(Refusal::MissingProof)
    );
    std::fs::write(&ticket, "2").unwrap();
    assert_eq!(reader.pin_qualified(owner).err(), Some(Refusal::Stale));

    config["revoked"] = json!([]);
    config["expected_epoch"] = json!(3);
    write(&config);
    activate(Command {
        profile: profile.clone(),
        initialize: false,
        packages: Vec::new(),
    })
    .unwrap();
    std::fs::write(&ticket, "4").unwrap();
    assert_eq!(reader.pin(owner).unwrap().active.epoch, 3);
    assert_eq!(pinned.epoch(), 1);
}

#[test]
fn semantic_catalog_delegation_is_scoped_and_root_revocation_wins() {
    let home = tempfile::tempdir().unwrap();
    let profile_path = home.path().join("enrollment.json");
    let delegate_path = home.path().join("delegate.json");
    let database = home.path().join("catalog.sqlite");
    let package_path = home.path().join("package.json");
    let package = builtin_roles(
        "enterprise",
        "@angular/core",
        "enterprise:role",
        &[("Component", "Component")],
    );
    let bytes = serde_json::to_vec(&package).unwrap();
    std::fs::write(&package_path, &bytes).unwrap();
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    let id = json!({"namespace":"enterprise", "revision":1});
    let pin = json!({"revision":id, "sha256":digest});
    std::fs::write(
        &delegate_path,
        serde_json::to_vec(&json!({
            "schema": 1, "approved": [&pin],
        }))
        .unwrap(),
    )
    .unwrap();

    let mut config = json!({
        "schema": 1,
        "workspace": home.path(),
        "database": database,
        "expected_epoch": 1,
        "expected_packages": [&id],
        "approved": [],
        "delegates": [{
            "approval_file": delegate_path,
            "namespaces": ["enterprise"],
            "native_packages": ["@angular/router"]
        }],
        "revoked": [],
        "max_packages": 1,
        "max_package_bytes": 4096,
        "max_candidates_per_key": 1,
        "max_expression_nodes": 2
    });
    let write = |config: &serde_json::Value| {
        std::fs::write(&profile_path, serde_json::to_vec(config).unwrap()).unwrap()
    };
    let install = || {
        activate(Command {
            profile: profile_path.clone(),
            initialize: true,
            packages: vec![package_path.clone()],
        })
    };
    write(&config);
    assert!(install().is_err());
    assert!(!database.exists());

    config["delegates"][0]["native_packages"] = json!(["@angular/core"]);
    config["delegates"][0]["namespaces"] = json!(["other"]);
    write(&config);
    assert!(install().is_err());
    assert!(!database.exists());

    config["delegates"][0]["namespaces"] = json!(["enterprise"]);
    config["approved"] = json!([&pin]);
    write(&config);
    assert!(install().is_err());
    config["approved"] = json!([]);
    write(&config);
    assert_eq!(install().unwrap(), 1);
    assert!(enrollment(&profile_path).is_some());

    config["revoked"] = json!([&id]);
    write(&config);
    assert!(enrollment(&profile_path).is_none());
}

#[test]
fn semantic_catalog_shadow_owner_roles_coalesce_or_refuse() {
    use crate::angular_meta::class_role_authority::reconcile_owner_roles;

    assert_eq!(
        reconcile_owner_roles([Err(Refusal::NoApplicableRule)]),
        Ok(None)
    );
    assert_eq!(
        reconcile_owner_roles([Err(Refusal::NoApplicableRule), Err(Refusal::MissingProof)]),
        Err(Refusal::UndeterminedApplicability)
    );
    assert_eq!(
        reconcile_owner_roles([Ok(ClassKind::Component), Ok(ClassKind::Component)]),
        Ok(Some(ClassKind::Component))
    );
    assert_eq!(
        reconcile_owner_roles([Ok(ClassKind::Component), Ok(ClassKind::Directive)]),
        Err(Refusal::CompetingProof)
    );
    assert_eq!(
        reconcile_owner_roles([Ok(ClassKind::Component), Err(Refusal::MissingProof)]),
        Err(Refusal::UndeterminedApplicability)
    );
    assert_eq!(
        reconcile_owner_roles([Ok(ClassKind::Component), Err(Refusal::DifferentIdentity)]),
        Err(Refusal::DifferentIdentity)
    );
}

#[path = "shadow_angular_roles.rs"]
mod angular_roles;
