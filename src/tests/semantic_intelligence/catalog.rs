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

#[cfg(feature = "csharp")]
#[path = "catalog_clr_roles.rs"]
mod clr_roles;

#[cfg(feature = "typescript")]
#[path = "catalog_form_shapes.rs"]
mod form_shapes;

#[cfg(feature = "angular")]
#[path = "catalog_ngrx_release.rs"]
mod ngrx_release;

#[test]
fn semantic_catalog_member_projection_validates_ordered_relationship_claims() {
    use crate::layers::meta::semantic::MemberRelationship::{Input, Output as OutputField};
    use crate::semantic_intelligence::catalog::{Endpoint, Output};
    let package: Package = serde_json::from_str(include_str!(
        "../../angular_meta/member-signal-reference.json"
    ))
    .unwrap();
    if !cfg!(feature = "typescript") {
        assert!(matches!(
            Plan::compile([package], limit(1), limit(1), decode_claim),
            Err(CompileError::InvalidDescriptor)
        ));
        return;
    }
    let plan = Plan::compile([package.clone()], limit(1), limit(1), decode_claim).unwrap();
    let mut oversized = package.clone();
    oversized.rules[0].recognition.push(Vec::new());
    assert!(matches!(
        Plan::compile([oversized], limit(1), limit(1), decode_claim),
        Err(CompileError::RuleBound(crate::semantic_intelligence::Refusal::RecognitionLimit))
    ));
    let resolve = |proof| {
        plan.resolve("@angular/core", "model", "angular:member-signal",
                     Output::MemberRelationships, |_| proof)
    };
    let resolved = resolve(Evidence::Proved).unwrap();
    assert_eq!(
        plan.member_recipe(&resolved.primary.claim).unwrap().relationships,
        [Input, OutputField]
    );
    assert!(resolve(Evidence::Unknown).is_err());
    #[cfg(feature = "typescript")]
    {
        assert_eq!(
            plan.written_member_recipe("@angular/core", "model")
                .unwrap()
                .relationships,
            [Input, OutputField]
        );
        let mut versioned = package.clone();
        let model = versioned
            .rules
            .iter_mut()
            .find(|rule| rule.export == "model")
            .unwrap();
        model.recognition[0].push(Condition {
            atom: Atom::ExactVersion("21.0.0".into()),
            negated: true,
        });
        let versioned = Plan::compile([versioned], limit(1), limit(1), decode_claim).unwrap();
        assert!(versioned.written_member_recipe("@angular/core", "model").is_none());
    }
    let mut equivalent = package.clone();
    let mut additional = equivalent.rules.iter().find(|rule| rule.export == "model").unwrap().clone();
    additional.id = "model-equivalent".into();
    additional.claim = r#"{ "written_required": false, "required": true, "relationships": ["HasInput", "HasOutput"] }"#.into();
    equivalent.rules.push(additional);
    let equivalent_plan = Plan::compile([equivalent.clone()], limit(2), limit(1), decode_claim).unwrap();
    let resolve_member = |plan: &Plan<String>| {
        plan.resolve("@angular/core", "model", "angular:member-signal",
            Output::MemberRelationships, |_| Evidence::Proved)
            .map(|resolved| resolved.into_parts().1.count())
    };
    assert_eq!(resolve_member(&equivalent_plan), Ok(2));
    equivalent.rules.last_mut().unwrap().claim = r#"{"relationships":["HasOutput","HasInput"],"required":true,"written_required":false}"#.into();
    let competing = Plan::compile([equivalent], limit(2), limit(1), decode_claim).unwrap();
    assert_eq!(resolve_member(&competing), Err(crate::semantic_intelligence::Refusal::CompetingProof));
    let mut invalid = package.clone();
    invalid.descriptors[0].subject = Endpoint::Declaration;
    assert!(matches!(
        Plan::compile([invalid], limit(1), limit(1), decode_claim),
        Err(CompileError::InvalidDescriptor)
    ));
    let mut invalid = package.clone();
    invalid.descriptors[0].name = "angular:unwired-member".into();
    assert!(matches!(
        Plan::compile([invalid], limit(1), limit(1), decode_claim),
        Err(CompileError::InvalidDescriptor)
    ));
    for relations in ["[]", "[\"HasInput\",\"HasInput\"]", "[\"Injects\"]"] {
        let mut invalid = package.clone();
        invalid.rules[0].claim = format!(
            r#"{{"relationships":{relations},"required":false,"written_required":false}}"#
        );
        assert!(matches!(
            Plan::compile([invalid], limit(1), limit(1), decode_claim),
            Err(CompileError::InvalidRule)
        ));
    }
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
                (Atom::PackageExport, Some(_)) => Evidence::Proved,
                (Atom::ExactVersion(needed), Some(actual)) if needed == actual => Evidence::Proved,
                (Atom::ExactVersion(_), Some(_)) => Evidence::Disproved,
                _ => Evidence::Unknown,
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
    let mut empty_slot = package.clone();
    empty_slot.descriptors[0].name = "example:".into();
    let mut duplicate = package.clone();
    duplicate.descriptors.push(package.descriptors[0].clone());
    assert!([empty_slot, duplicate].into_iter().all(|invalid| matches!(Plan::compile([invalid], limit(2), limit(2), decode_claim), Err(CompileError::InvalidDescriptor))));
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

    let mut unsupported = builtin_roles(
        "example",
        "@scope/runtime",
        "example:role",
        &[("Decorate", "role")],
    );
    unsupported.rules[0].recognition[0].push(Condition {
        atom: Atom::WrittenString {
            property: "selector".into(),
            value: "example".into(),
        },
        negated: false,
    });
    assert!(matches!(
        Plan::compile([unsupported], limit(2), limit(2), decode_claim),
        Err(CompileError::InvalidRule)
    ));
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
                    _ => return Evidence::Unknown,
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
#[path = "catalog_role_release.rs"]
mod role_release;
