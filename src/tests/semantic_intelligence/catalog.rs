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
#[test]
fn semantic_catalog_clr_type_roles_reuse_exact_native_arity_across_activations() {
    use crate::ir::csharp_resolution::{resolve_known_external_type, CSharpTypeIdentity};
    use crate::semantic_intelligence::{
        catalog::{CLR_BASE_SLOT, CLR_TYPE_AUTHORITY, Output},
        csharp::native_type_role,
    };

    let embedded: Package = serde_json::from_str(include_str!(
        "../../dotnet_meta/semantic/native-type-reference.json"
    )).unwrap();
    let mut successor = embedded.clone();
    successor.revision = 2;
    successor.descriptors.iter_mut().find(|descriptor| descriptor.name == CLR_BASE_SLOT).unwrap().revision = 2;
    for rule in &mut successor.rules {
        if rule.descriptor == CLR_BASE_SLOT {
            rule.descriptor_revision = 2;
            if rule.export == "Microsoft.AspNetCore.SignalR.Hub" {
                rule.recognition.retain(|clause| matches!(&clause[0].atom, Atom::NativeArity(0)));
            }
        }
    }
    let (old, new) = (Revision { namespace: embedded.namespace.clone(), revision: 1 },
        Revision { namespace: successor.namespace.clone(), revision: 2 });
    let old_bytes = serde_json::to_vec(&embedded).unwrap();
    let new_bytes = serde_json::to_vec(&successor).unwrap();
    let trust = Trust {
        approved: BTreeMap::from([(old.clone(), Sha256::digest(&old_bytes).into()), (new.clone(), Sha256::digest(&new_bytes).into())]),
        revoked: BTreeSet::new(),
        delegated_packages: BTreeMap::new(),
    };
    let limits = Limits { packages: limit(1), package_bytes: limit(32_768), candidates: limit(2), expression: limit(4) };
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&mut db).unwrap();
    install(&mut db, &old_bytes, &trust, limits).unwrap();
    let first = activate(&mut db, None, &[old], &trust, limits, decode_claim).unwrap();
    install(&mut db, &new_bytes, &trust, limits).unwrap();
    let second = activate(&mut db, Some(first.epoch), &[new], &trust, limits, decode_claim).unwrap();
    let bootstrap = crate::dotnet_meta::semantic::known_csharp_type_identities();
    let mut authority = bootstrap.to_vec();
    authority.push(CSharpTypeIdentity::known_external_with_arity("Microsoft.AspNetCore.SignalR.Hub", 2));
    assert!(std::ptr::eq(
        bootstrap,
        crate::dotnet_meta::semantic::known_csharp_type_identities()
    ));
    assert_eq!(authority.len(), bootstrap.len() + 1);
    let resolve = |written: &str| resolve_known_external_type(written, &authority);
    let generic = resolve("global::Microsoft.AspNetCore.SignalR.Hub<IClient>");
    let ordinary = resolve("global::Microsoft.AspNetCore.SignalR.Hub");
    let unsupported = resolve("global::Microsoft.AspNetCore.SignalR.Hub<IClient,IOther>");
    let foreign = resolve("global::Foreign.Hub<IClient>");
    assert_eq!(native_type_role(&first.plan, &generic, CLR_BASE_SLOT), Some("hub"));
    assert_eq!(native_type_role(&second.plan, &generic, CLR_BASE_SLOT), None);
    assert_eq!(native_type_role(&second.plan, &ordinary, CLR_BASE_SLOT), Some("hub"));
    assert_eq!(native_type_role(&first.plan, &unsupported, CLR_BASE_SLOT), None);
    assert_eq!(native_type_role(&first.plan, &foreign, CLR_BASE_SLOT), None);
    assert_ne!(first.plan.clr_recipe_revision(CLR_BASE_SLOT), second.plan.clr_recipe_revision(CLR_BASE_SLOT));
    assert_eq!(first.plan.clr_recipe_revision(crate::semantic_intelligence::catalog::CLR_ATTRIBUTE_SLOT).unwrap().digest,
        second.plan.clr_recipe_revision(crate::semantic_intelligence::catalog::CLR_ATTRIBUTE_SLOT).unwrap().digest);
    let mut ordinary = Sha256::new();
    ordinary.update(b"clr-native-type-roles-v1");
    for slot in [CLR_BASE_SLOT, crate::semantic_intelligence::catalog::CLR_ATTRIBUTE_SLOT] {
        ordinary.update(first.plan.clr_recipe_revision(slot).unwrap().digest);
    }
    let expected: [u8; 32] = ordinary.finalize().into();
    assert_eq!(crate::dotnet_meta::semantic::native_role_digest(), expected);
    #[cfg(feature = "angular")]
    {
        let mut enrolled = Sha256::new();
        enrolled.update(b"clr-enrolled-type-roles-v1");
        for (is_enrolled, slot) in [(1, CLR_BASE_SLOT), (0, crate::semantic_intelligence::catalog::CLR_ATTRIBUTE_SLOT)] {
            enrolled.update([is_enrolled, 1]);
            enrolled.update(first.plan.clr_recipe_revision(slot).unwrap().digest);
        }
        let expected: [u8; 32] = enrolled.finalize().into();
        assert_eq!(crate::dotnet_meta::semantic::installed_clr_digest(true, false, false, false, Some(&first.plan)), expected);
    }
    assert!(first.plan.resolve(CLR_TYPE_AUTHORITY, "Microsoft.AspNetCore.SignalR.Hub", CLR_BASE_SLOT,
        Output::NativeTypeClassification, |atom| if atom == &Atom::PackageExport { Evidence::Proved } else { Evidence::Unknown }).is_err());
    #[cfg(feature = "dotnet")]
    {
        use crate::compression::Fidelity;
        use crate::dotnet_meta::semantic::RoleDecisions;
        use crate::ir::opcodes::{CoreOp, ExecutionContextKind};
        use crate::layers::meta::semantic::SemanticRelation;
        use crate::mcp::semantic_compilation::compile::{CompilationRequest, compile_source_artifact};
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("Role.cs");
        let owner = path.to_str().unwrap();
        let source = "[global::Microsoft.VisualStudio.TestTools.UnitTesting.TestClassAttribute] public class Role : global::Microsoft.AspNetCore.SignalR.Hub<IClient> { public void Echo() {} }";
        std::fs::write(&path, source).unwrap();
        let artifact = compile_source_artifact(CompilationRequest {
            file_path: owner,
            source,
            fidelity: Fidelity::High,
            config: &crate::tests::test_config(),
            authorized_roots: &[root.path().into()],
            typescript_project: None,
            focus: None,
            skip_set: None,
            path_alias: owner,
            previous_version: 0,
            canonical_owner: owner,
            csharp_authority: None,
        }).unwrap();
        let classes = crate::ir::csharp_resolution::resolve_compilation_units(
            &[artifact.csharp_resolution_unit().unwrap().clone()], &authority,
        );
        let old_roles = RoleDecisions::with_plan(&classes, &first.plan);
        let new_roles = RoleDecisions::with_plan(&classes, &second.plan);
        for (roles, recognizes_generic_hub) in [(&old_roles, true), (&new_roles, false), (&old_roles, true)] {
            let edges = artifact.project_csharp_generation_with_roles(&[], roles, Fidelity::High, None).unwrap();
            assert_eq!(edges.iter().any(|edge| {
                edge.relation == SemanticRelation::HubMethodTargets && edge.object.name == "Echo"
            }), recognizes_generic_hub);
            assert!(edges.iter().any(|edge| edge.subject.entity_type == "TestClass" && edge.subject.name == "Role"));
            let ir = artifact.project_csharp_generation_ir_with_roles(roles);
            assert_eq!(ir.instructions.iter().any(|op| matches!(op, CoreOp::ExecutionContext(_, ExecutionContextKind::Realtime))), recognizes_generic_hub);
        }
        #[cfg(feature = "angular")]
        {
            use crate::dotnet_meta::semantic::InstalledClrRolePlan;
            use crate::mcp::semantic_compilation::compile::compile_source_artifact_in_operation;
            let witness_root = tempfile::tempdir().unwrap();
            let witness = witness_root.path().join("activation");
            std::fs::write(&witness, "current").unwrap();
            let dependency = crate::layers::meta::semantic::SemanticDependency::current(witness.to_str().unwrap().into());
            let scope = crate::workspace::scope::WorkspaceScope::new(root.path().to_str(), &[]).unwrap();
            let compile = |plan: Option<Arc<Plan<String>>>| {
                compile_source_artifact_in_operation(
                    CompilationRequest {
                        file_path: owner, source, fidelity: Fidelity::High,
                        config: &crate::tests::test_config(), authorized_roots: &[root.path().into()],
                        typescript_project: None, focus: None, skip_set: None,
                        path_alias: owner, previous_version: 0, canonical_owner: owner,
                        csharp_authority: None,
                    }, None, |_| None, |_| Some(InstalledClrRolePlan {
                        scope: scope.clone(), base_enrolled: true, attribute_enrolled: false,
                        entity_property_enrolled: false,
                        written_invocation_enrolled: false,
                        plan, dependencies: vec![dependency.clone()],
                    }),
                ).unwrap()
            };
            for (plan, expected) in [(Some(first.plan.clone()), true), (Some(second.plan.clone()), false), (None, false)] {
                let mut artifact = compile(plan);
                assert_eq!(artifact.semantic_edges().iter().any(|edge| edge.relation == SemanticRelation::HubMethodTargets), expected);
                assert!(artifact.semantic_edges().iter().any(|edge| edge.subject.entity_type == "TestClass"));
                assert!(artifact.semantic_dependencies().contains(&dependency));
                assert!(!artifact.generation_dependencies_owned().contains(&dependency));
                assert!(artifact.take_retained_authority().clr_role_digest.is_some());
            }
            std::fs::write(witness, "retired").unwrap();
            let stale = compile(Some(first.plan.clone()));
            assert!(!stale.semantic_edges().iter().any(|edge| edge.relation == SemanticRelation::HubMethodTargets));
            assert!(stale.semantic_edges().iter().any(|edge| edge.subject.entity_type == "TestClass"));
        }
    }
    let mut contradictory = embedded.clone();
    contradictory.rules[0].recognition[0].push(Condition {
        atom: Atom::NativeArity(1),
        negated: false,
    });
    assert!(matches!(
        Plan::compile([contradictory], limit(2), limit(8), decode_claim),
        Err(CompileError::InvalidRule)
    ));
    let mut unsupported_version = embedded;
    unsupported_version.rules[0].recognition[0].push(Condition {
        atom: Atom::ExactVersion("8.0.0".into()), negated: false,
    });
    assert!(matches!(Plan::compile([unsupported_version], limit(2), limit(8), decode_claim), Err(CompileError::InvalidRule)));
}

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
