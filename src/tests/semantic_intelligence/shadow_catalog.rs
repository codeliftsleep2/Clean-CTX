use super::*;
use crate::semantic_intelligence::catalog::builtin_roles;
use serde_json::json;
use sha2::{Digest, Sha256};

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
    let owner_file = workspace.join("app.ts");
    let owner = owner_file.to_str().unwrap();
    let pinned = reader.pin(owner).unwrap();
    assert_eq!(pinned.active.epoch, 1);

    let enrolled = enrollment(&profile).unwrap();
    let source = "import {Component} from '@angular/core'; @Component({}) export class Panel {}";
    let capture = |root: &Path| {
        crate::tests::angular_authority_fixture::install(root);
        let file = root.join("app.ts");
        std::fs::write(&file, source).unwrap();
        TypeScriptAuthority::capture(&file, source, &[root.into()])
    };
    let inside = capture(&workspace);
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
    assert_eq!(
        enrolled.compare(&foreign, source, &[]).err(),
        Some(Refusal::OutsideScope)
    );
    config["expected_epoch"] = json!(installed + 1);
    write(&config);
    assert!(enrollment(&profile).is_none());
    config["expected_epoch"] = json!(installed + 1);
    write(&config);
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
    assert_eq!(pinned.active.epoch, 1);

    config["revoked"] = json!([&revision]);
    write(&config);
    assert!(enrollment(&profile).is_none());
    std::fs::write(&ticket, "3").unwrap();
    assert!(reader.pin(owner).is_none());
    std::fs::write(&ticket, "2").unwrap();
    assert!(reader.pin(owner).is_none());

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
    assert_eq!(pinned.active.epoch, 1);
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
    assert_eq!(
        reconcile_owner_roles([Ok("Component"), Ok("Component")]),
        Ok(Some("Component"))
    );
    assert_eq!(
        reconcile_owner_roles([Ok("Component"), Ok("Directive")]),
        Err(Refusal::CompetingProof)
    );
    assert_eq!(
        reconcile_owner_roles([Ok("Component"), Err(Refusal::MissingProof)]),
        Err(Refusal::UndeterminedApplicability)
    );
}

#[test]
fn semantic_catalog_shadow_compares_the_angular_class_role_family_at_artifact_boundary() {
    use crate::{
        compression::Fidelity,
        mcp::semantic_compilation::compile::{CompilationRequest, compile_source_artifact},
    };

    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    crate::tests::angular_authority_fixture::install(root);
    let package_type = root.join("node_modules/@angular/core/index.d.ts");
    let mut exports = std::fs::read_to_string(&package_type).unwrap();
    exports.push_str(
        "\nexport declare function Directive(metadata?: unknown): any;
         export declare function NgModule(metadata?: unknown): any;
         export declare function Pipe(metadata?: unknown): any;\n",
    );
    std::fs::write(package_type, exports).unwrap();
    std::fs::write(
        root.join("foreign.ts"),
        "export function Component(_: unknown) {}",
    )
    .unwrap();
    let file = root.join("app.ts");
    let source = "
import {Component as Mark, Directive, Injectable, NgModule, Pipe} from '@angular/core';
import {Component as Foreign} from './foreign';
@Mark({standalone: true, uncapturedProfileField: true}) export class Panel {}
@Mark({standalone: false, uncapturedProfileField: false}) export class AnotherPanel {}
@Directive({}) export class Behavior {}
@Injectable() export class Service {}
@NgModule({declarations: [Panel, AnotherPanel, Behavior], exports: [Panel]}) export class Module {}
@Pipe({name: 'label'}) export class Label {}
@Mark({standalone: true, uncapturedProfileField: true}) @Directive({}) export class Contested {}
@Foreign({}) export class Lookalike {}
";
    std::fs::write(&file, source).unwrap();
    let scopes = [root.to_path_buf()];
    let canonical = file.to_str().unwrap();
    let config = crate::tests::test_config();
    let artifact = compile_source_artifact(CompilationRequest {
        file_path: canonical,
        source,
        fidelity: Fidelity::High,
        config: &config,
        authorized_roots: &scopes,
        typescript_project: None,
        focus: None,
        skip_set: None,
        path_alias: canonical,
        previous_version: 0,
        canonical_owner: canonical,
        #[cfg(feature = "csharp")]
        csharp_authority: None,
    })
    .unwrap();

    let package = builtin_roles(
        "angular",
        "@angular/core",
        "angular:class-role",
        &[
            ("Component", "Component"),
            ("Directive", "Directive"),
            ("Injectable", "Service"),
            ("NgModule", "Module"),
            ("Pipe", "Pipe"),
        ],
    );
    let compile = |package| {
        // One recognition clause plus its optional written-boolean term.
        let expression_bound = NonZeroUsize::new(2).unwrap();
        let candidate_bound = NonZeroUsize::new(2).unwrap();
        super::super::Plan::compile([package], candidate_bound, expression_bound, |claim| {
            Some(claim.to_owned())
        })
        .unwrap()
    };
    let mut shadow = Shadow {
        http_bindings: Default::default(),
        #[cfg(feature = "csharp")]
        evaluated_references: None,
        #[cfg(feature = "csharp")]
        http_candidates: std::num::NonZeroUsize::MIN,
        workspace: root.to_path_buf(),
        database: root.join("unused-in-memory-plan.sqlite"),
        scope: WorkspaceScope::new(root.to_str(), &[]).unwrap(),
        active: Snapshot {
            epoch: 1,
            revisions: Vec::new(),
            plan: Arc::new(compile(package.clone())),
        },
    };
    let results = shadow
        .compare(
            artifact.typescript_authority(),
            source,
            artifact.semantic_edges(),
        )
        .unwrap();
    assert_eq!(results.agreed, 6);
    assert_eq!(results.different, 0);
    assert_eq!(results.competing, 1);
    assert_eq!(results.unresolved, 1);
    assert_eq!(results.package_observations, 6);
    assert_eq!(
        (
            results.relationships.agreed,
            results.relationships.missing,
            results.relationships.extra
        ),
        (4, 0, 0)
    );
    assert_eq!(
        (results.role_occurrence_proofs, results.role_rule_origins),
        (6, 6)
    );
    let mut shifted = artifact.semantic_edges().to_vec();
    let site = shifted
        .iter_mut()
        .filter(|edge| {
            edge.relation == crate::layers::meta::semantic::SemanticRelation::ExportsFromModule
        })
        .find_map(|edge| match &mut edge.subject.canonical {
            Some(CanonicalEndpoint::Declaration { site, .. }) => site.as_mut(),
            _ => None,
        })
        .unwrap();
    site.0 += 1;
    let shifted = shadow
        .compare(artifact.typescript_authority(), source, &shifted)
        .unwrap();
    assert_eq!(
        (
            shifted.relationships.agreed,
            shifted.relationships.missing,
            shifted.relationships.extra
        ),
        (3, 1, 1)
    );

    let mut qualified = package;
    let component = qualified
        .rules
        .iter_mut()
        .find(|rule| rule.export == "Component")
        .unwrap();
    for clause in &mut component.recognition {
        clause.push(super::super::model::Condition {
            atom: Atom::WrittenBoolean {
                property: "standalone".into(),
                value: true,
            },
            negated: false,
        });
    }
    let mut equivalent = component.clone();
    equivalent.id.push_str("-equivalent");
    equivalent.recognition = vec![vec![super::super::model::Condition {
        atom: Atom::WrittenBoolean {
            property: "standalone".into(),
            value: false,
        },
        negated: true,
    }]];
    qualified.rules.push(equivalent);
    shadow.active.plan = Arc::new(compile(qualified.clone()));
    let qualified_result = shadow
        .compare_with_acquisition(
            artifact.typescript_authority(),
            source,
            artifact.semantic_edges(),
            |_| panic!("covered evidence must be reused"),
        )
        .unwrap();
    assert_eq!(qualified_result.agreed, 5);
    assert_eq!(qualified_result.different, 0);
    assert_eq!(qualified_result.competing, 1);
    assert_eq!(qualified_result.unresolved, 2);
    assert_eq!(
        qualified_result.package_observations,
        results.package_observations
    );
    assert_eq!(results.boolean_observations, 0);
    assert_eq!(qualified_result.boolean_observations, 3);
    assert_eq!(qualified_result.uncovered_boolean_demands, 0);
    assert_eq!(
        (
            qualified_result.relationships.agreed,
            qualified_result.relationships.missing,
            qualified_result.relationships.extra
        ),
        (3, 1, 0)
    );
    assert_eq!(
        (
            qualified_result.role_occurrence_proofs,
            qualified_result.role_rule_origins
        ),
        (5, 6)
    );

    for condition in qualified
        .rules
        .iter_mut()
        .flat_map(|rule| rule.recognition.iter_mut().flatten())
    {
        if let Atom::WrittenBoolean { property, .. } = &mut condition.atom {
            *property = "uncapturedProfileField".into();
        }
    }
    let mut irrelevant = qualified.rules[0].clone();
    irrelevant.id = "unused-dispatch".into();
    irrelevant.export = "UnusedDecorator".into();
    irrelevant.recognition = vec![vec![super::super::model::Condition {
        atom: Atom::WrittenBoolean {
            property: "mustNotBeAcquired".into(),
            value: true,
        },
        negated: false,
    }]];
    qualified.rules.push(irrelevant);
    shadow.active.plan = Arc::new(compile(qualified));
    let uncovered = shadow
        .compare(
            artifact.typescript_authority(),
            source,
            artifact.semantic_edges(),
        )
        .unwrap();
    assert_eq!(uncovered.agreed, 4);
    assert_eq!(uncovered.unresolved, 4);
    assert_eq!(uncovered.boolean_observations, 3);
    assert_eq!(uncovered.uncovered_boolean_demands, 3);
    assert_eq!(uncovered.relationships.agreed, 1);
    assert_eq!(uncovered.relationships.unresolved, 3);
    assert_eq!(uncovered.relationships.missing, 0);
    let authority = artifact.typescript_authority();
    let recapture = |fields: &BTreeSet<String>| {
        assert_eq!(
            fields.iter().map(String::as_str).collect::<Vec<_>>(),
            ["uncapturedProfileField"]
        );
        authority.recapture_with_fields(source, &scopes, None, fields)
    };
    let admitted = shadow
        .compare_with_acquisition(authority, source, artifact.semantic_edges(), recapture)
        .unwrap();
    assert!(admitted.recapture_attempted && admitted.recapture_admitted);
    assert_eq!(
        (admitted.agreed, admitted.competing, admitted.unresolved),
        (5, 1, 2)
    );
    assert_eq!(admitted.uncovered_boolean_demands, 0);
    assert!(!authority.covers_acquisition(
        crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION,
        &["uncapturedProfileField"],
        &[],
    ));

    let refused = shadow
        .compare_with_acquisition(authority, source, artifact.semantic_edges(), |fields| {
            let mut extended = recapture(fields)?;
            extended.source_hash.push_str("-incompatible");
            Some(extended)
        })
        .unwrap();
    assert!(refused.recapture_attempted && !refused.recapture_admitted);
    assert_eq!(refused.uncovered_boolean_demands, 3);
}
