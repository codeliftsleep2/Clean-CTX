use super::*;
use crate::semantic_intelligence::{
    catalog::{Atom, builtin_roles, model::Condition},
    recognition::Evidence,
};

fn limit(value: usize) -> NonZeroUsize {
    NonZeroUsize::new(value).unwrap()
}

fn decode_claim(claim: &str) -> Option<String> {
    Some(claim.to_owned())
}

#[cfg(feature = "angular")]
#[path = "catalog_http.rs"]
mod http;

fn fixture(revision: u64, version: &str, result: &str) -> (Revision, Vec<u8>) {
    let mut package = builtin_roles(
        "example",
        "@scope/runtime",
        "example:role",
        &[("Decorate", result)],
    );
    package.revision = revision;
    package.rules[0].recognition = vec![vec![Condition {
        atom: Atom::ExactVersion(version.into()),
        negated: false,
    }]];
    (
        Revision {
            namespace: package.namespace.clone(),
            revision,
        },
        serde_json::to_vec(&package).unwrap(),
    )
}

fn resolve(plan: &Plan<String>, version: Option<&str>) -> Option<String> {
    let (claim, _) = plan
        .classify(
            "@scope/runtime",
            "Decorate",
            "example:role",
            |atom| match (atom, version) {
                (_, None) => Evidence::Unknown,
                (Atom::PackageExport, Some(_)) => Evidence::Proved,
                (Atom::ExactVersion(needed), Some(actual)) if needed == actual => Evidence::Proved,
                (Atom::ExactVersion(_), Some(_)) => Evidence::Disproved,
                (Atom::WrittenBoolean { .. }, Some(_)) => Evidence::Unknown,
            },
        )
        .ok()?
        .into_parts();
    Some(claim.clone())
}

#[test]
fn semantic_catalog_activation_pins_operations_and_enforces_current_trust() {
    let (old, old_bytes) = fixture(1, "1.0.0", "old");
    let (new, new_bytes) = fixture(2, "2.0.0", "new");
    let mut trust = Trust {
        approved: BTreeMap::from([
            (old.clone(), Sha256::digest(&old_bytes).into()),
            (new.clone(), Sha256::digest(&new_bytes).into()),
        ]),
        revoked: BTreeSet::new(),
        delegated_packages: BTreeMap::new(),
    };
    let limits = Limits {
        packages: limit(2),
        package_bytes: limit(16_384),
        candidates: limit(4),
        expression: limit(8),
    };
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("catalog.sqlite");
    let mut writer = Connection::open(&file).unwrap();
    initialize(&mut writer).unwrap();
    assert_eq!(
        install(&mut writer, &old_bytes, &trust, limits).unwrap(),
        old
    );
    assert_eq!(
        install(&mut writer, &new_bytes, &trust, limits).unwrap(),
        new
    );
    let first = activate(
        &mut writer,
        None,
        std::slice::from_ref(&old),
        &trust,
        limits,
        decode_claim,
    )
    .unwrap();

    let embedded = Plan::compile(
        [serde_json::from_slice::<Package>(&old_bytes).unwrap()],
        limits.candidates,
        limits.expression,
        decode_claim,
    )
    .unwrap();
    assert_eq!(
        resolve(&embedded, Some("1.0.0")),
        resolve(&first.plan, Some("1.0.0"))
    );
    assert_eq!(resolve(&first.plan, Some("1.0.0")).as_deref(), Some("old"));
    assert_eq!(resolve(&first.plan, None), None);

    assert!(matches!(
        activate(
            &mut writer,
            None,
            std::slice::from_ref(&new),
            &trust,
            limits,
            decode_claim
        ),
        Err(Error::HeadChanged)
    ));
    writer
        .execute_batch(
            "CREATE TEMP TRIGGER interrupt_activation BEFORE UPDATE ON active_catalog
         BEGIN SELECT RAISE(ABORT, 'injected activation interruption'); END;",
        )
        .unwrap();
    assert!(
        activate(
            &mut writer,
            Some(first.epoch),
            std::slice::from_ref(&new),
            &trust,
            limits,
            decode_claim,
        )
        .is_err()
    );
    let after_interruption = load(&mut writer, &trust, limits, decode_claim).unwrap();
    assert_eq!(after_interruption.epoch, first.epoch);
    assert_eq!(after_interruption.revisions, first.revisions);
    writer
        .execute_batch("DROP TRIGGER interrupt_activation")
        .unwrap();
    let second = activate(
        &mut writer,
        Some(first.epoch),
        std::slice::from_ref(&new),
        &trust,
        limits,
        decode_claim,
    )
    .unwrap();
    assert_eq!(resolve(&first.plan, Some("1.0.0")).as_deref(), Some("old"));
    assert_eq!(resolve(&second.plan, Some("1.0.0")), None);
    assert_eq!(resolve(&second.plan, Some("2.0.0")).as_deref(), Some("new"));

    let mut reader =
        Connection::open_with_flags(&file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let restored = load(&mut reader, &trust, limits, decode_claim).unwrap();
    assert_eq!(restored.epoch, second.epoch);
    assert_eq!(
        resolve(&restored.plan, Some("2.0.0")),
        resolve(&second.plan, Some("2.0.0"))
    );

    // Installation alone cannot move the head. A fully trusted package with
    // an invalid compiled descriptor must leave the last committed head intact.
    let (invalid, invalid_bytes) = fixture(3, "3.0.0", "invalid");
    let mut invalid_package: Package = serde_json::from_slice(&invalid_bytes).unwrap();
    invalid_package.rules[0].descriptor_revision = 2;
    let invalid_bytes = serde_json::to_vec(&invalid_package).unwrap();
    trust
        .approved
        .insert(invalid.clone(), Sha256::digest(&invalid_bytes).into());
    install(&mut writer, &invalid_bytes, &trust, limits).unwrap();
    assert!(matches!(
        activate(
            &mut writer,
            Some(second.epoch),
            &[invalid],
            &trust,
            limits,
            decode_claim
        ),
        Err(Error::Compile(CompileError::InvalidRule))
    ));
    let unchanged = load(&mut reader, &trust, limits, decode_claim).unwrap();
    assert_eq!(unchanged.epoch, second.epoch);
    assert_eq!(
        resolve(&unchanged.plan, Some("2.0.0")).as_deref(),
        Some("new")
    );

    trust.revoked.insert(new);
    assert!(matches!(
        load(&mut reader, &trust, limits, decode_claim),
        Err(Error::Untrusted)
    ));
    let recovered = activate(
        &mut writer,
        Some(second.epoch),
        &[old],
        &trust,
        limits,
        decode_claim,
    )
    .unwrap();
    assert_eq!(
        resolve(&recovered.plan, Some("1.0.0")).as_deref(),
        Some("old")
    );
}

#[test]
fn semantic_catalog_rejects_invalid_descriptors_and_requires_native_proof() {
    let mut package = builtin_roles(
        "example",
        "@scope/runtime",
        "example:role",
        &[("Decorate", "role")],
    );
    package.rules[0].descriptor_revision += 1;
    assert!(matches!(
        Plan::compile([package], limit(2), limit(2), decode_claim),
        Err(CompileError::InvalidRule)
    ));

    let package = builtin_roles(
        "example",
        "@scope/runtime",
        "example:role",
        &[("Decorate", "role")],
    );
    let plan = Plan::compile([package], limit(2), limit(2), decode_claim).unwrap();
    assert_eq!(resolve(&plan, None), None);
    assert!(
        plan.classify("@scope/runtime", "Irrelevant", "example:role", |_| panic!(
            "irrelevant key requested native evidence"
        ))
        .is_err()
    );
}

#[cfg(feature = "angular")]
#[test]
fn semantic_catalog_native_versions_coexist_in_one_workspace() {
    use crate::ir::typescript_resolution::TypeScriptAuthority;
    use crate::semantic_intelligence::Refusal;
    use crate::semantic_intelligence::typescript::{Operation, package_applicability};
    use crate::workspace::scope::WorkspaceScope;

    let temp = tempfile::tempdir().unwrap();
    let mut package = builtin_roles(
        "example",
        "@angular/core",
        "example:role",
        &[("Component", "original"), ("Component", "updated")],
    );
    for (index, version) in ["19.0.0", "20.0.0"].into_iter().enumerate() {
        package.rules[index].id = format!("Component-v{index}");
        package.rules[index].recognition = vec![vec![Condition {
            atom: Atom::ExactVersion(version.into()),
            negated: false,
        }]];
    }
    let plan = Plan::compile([package], limit(2), limit(2), decode_claim).unwrap();
    for (directory, version, expected) in [
        ("legacy", "19.0.0", "original"),
        ("current", "20.0.0", "updated"),
    ] {
        let project = temp.path().join(directory);
        crate::tests::angular_authority_fixture::install(&project);
        std::fs::write(
            project.join("node_modules/@angular/core/package.json"),
            format!(r#"{{"name":"@angular/core","version":"{version}","types":"index.d.ts"}}"#),
        )
        .unwrap();
        let file = project.join("app.ts");
        let source =
            "import {Component} from '@angular/core'; @Component({}) export class Panel {}";
        std::fs::write(&file, source).unwrap();
        let authority = TypeScriptAuthority::capture(&file, source, &[temp.path().into()]);
        let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
        let scope = WorkspaceScope::new(project.to_str(), &[]).unwrap();
        let sibling = if directory == "legacy" {
            "current"
        } else {
            "legacy"
        };
        let outside_root = temp.path().join(sibling);
        let outside = WorkspaceScope::new(outside_root.to_str(), &[]).unwrap();
        assert_eq!(
            Operation::open(&authority, source, generation, Some(&outside)).err(),
            Some(Refusal::OutsideScope)
        );
        let operation = Operation::open(&authority, source, generation, Some(&scope)).unwrap();
        let authority = operation.authority();
        let endpoint = &authority
            .package_exports
            .iter()
            .find(|proof| proof.declaration.name == "Component")
            .unwrap()
            .declaration;
        let mut applicable = package_applicability(authority, endpoint, "@angular/core");
        let (classification, origins) = plan
            .classify("@angular/core", "Component", "example:role", |atom| {
                let version = match atom {
                    Atom::PackageExport => None,
                    Atom::ExactVersion(version) => Some(version.as_str()),
                    Atom::WrittenBoolean { .. } => return Evidence::Unknown,
                };
                applicable(version)
            })
            .unwrap()
            .into_parts();
        assert_eq!(classification, expected);
        assert_eq!(origins.count(), 1);
    }
}

#[cfg(feature = "angular")]
#[test]
fn semantic_catalog_knowledge_release_changes_rules_over_retained_native_versions() {
    use crate::ir::typescript_resolution::TypeScriptAuthority;
    use crate::semantic_intelligence::typescript::{Operation, package_applicability};

    let make_package = |revision, entries: &[(&str, &str, &str)]| {
        let roles: Vec<_> = entries
            .iter()
            .map(|&(api, claim, _)| (api, claim))
            .collect();
        let mut package = builtin_roles("angular", "@angular/core", "angular:class-role", &roles);
        package.revision = revision;
        for (rule, &(_, _, version)) in package.rules.iter_mut().zip(entries) {
            rule.id = format!("{}-{version}", rule.export);
            rule.recognition[0].push(Condition {
                atom: Atom::ExactVersion(version.into()),
                negated: false,
            });
        }
        let pin = Revision {
            namespace: package.namespace.clone(),
            revision,
        };
        (pin, serde_json::to_vec(&package).unwrap())
    };
    let (old, old_bytes) = make_package(
        1,
        &[
            ("Component", "Component", "19.0.0"),
            ("Component", "Component", "20.0.0"),
        ],
    );
    let (new, new_bytes) = make_package(
        2,
        &[
            ("Component", "Component", "19.0.0"),
            ("Directive", "Directive", "20.0.0"),
        ],
    );
    let trust = Trust {
        approved: BTreeMap::from([
            (old.clone(), Sha256::digest(&old_bytes).into()),
            (new.clone(), Sha256::digest(&new_bytes).into()),
        ]),
        revoked: BTreeSet::new(),
        delegated_packages: BTreeMap::new(),
    };
    let limits = Limits {
        packages: limit(1),
        package_bytes: limit(16_384),
        candidates: limit(2),
        expression: limit(2),
    };
    let workspace = tempfile::tempdir().unwrap();
    let source = "import {Component, Directive} from '@angular/core'; @Component({}) export class Panel {} @Directive({}) export class Behavior {}";
    let capture = |version: &str| {
        let project = workspace.path().join(version);
        crate::tests::angular_authority_fixture::install(&project);
        let package = project.join("node_modules/@angular/core");
        std::fs::write(
            package.join("package.json"),
            format!(r#"{{"name":"@angular/core","version":"{version}","types":"index.d.ts"}}"#),
        )
        .unwrap();
        std::fs::write(
            package.join("index.d.ts"),
            "export declare function Component(metadata: unknown): any; export declare function Directive(metadata: unknown): any;",
        ).unwrap();
        let file = project.join("app.ts");
        std::fs::write(&file, source).unwrap();
        TypeScriptAuthority::capture(&file, source, &[workspace.path().into()])
    };
    let legacy = capture("19.0.0");
    let current = capture("20.0.0");
    let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
    let classify = |plan: &Plan<String>, authority: &TypeScriptAuthority, api: &str| {
        let operation = Operation::open(authority, source, generation, None).unwrap();
        let endpoint = authority
            .package_exports
            .iter()
            .find(|proof| proof.declaration.name == api)
            .map(|proof| &proof.declaration)
            .unwrap();
        let mut evidence = package_applicability(operation.authority(), endpoint, "@angular/core");
        plan.classify(
            "@angular/core",
            api,
            "angular:class-role",
            |atom| match atom {
                Atom::PackageExport => evidence(None),
                Atom::ExactVersion(version) => evidence(Some(version)),
                Atom::WrittenBoolean { .. } => Evidence::Unknown,
            },
        )
        .ok()
        .map(|resolved| resolved.into_parts().0.clone())
    };
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&mut db).unwrap();
    install(&mut db, &old_bytes, &trust, limits).unwrap();
    let first = activate(&mut db, None, &[old], &trust, limits, decode_claim).unwrap();
    assert_eq!(
        classify(&first.plan, &legacy, "Component").as_deref(),
        Some("Component")
    );
    assert_eq!(classify(&first.plan, &current, "Directive"), None);
    assert_eq!(
        classify(&first.plan, &current, "Component").as_deref(),
        Some("Component")
    );
    install(&mut db, &new_bytes, &trust, limits).unwrap();
    let second = activate(
        &mut db,
        Some(first.epoch),
        &[new],
        &trust,
        limits,
        decode_claim,
    )
    .unwrap();
    assert_eq!(
        classify(&second.plan, &legacy, "Component").as_deref(),
        Some("Component")
    );
    assert_eq!(classify(&second.plan, &legacy, "Directive"), None);
    assert_eq!(classify(&second.plan, &current, "Component"), None);
    assert_eq!(
        classify(&second.plan, &current, "Directive").as_deref(),
        Some("Directive")
    );
    assert_eq!(classify(&first.plan, &current, "Directive"), None);
    assert_eq!(
        classify(&first.plan, &current, "Component").as_deref(),
        Some("Component")
    );
}
