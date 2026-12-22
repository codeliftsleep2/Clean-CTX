use super::*;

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
    let dbcontext = embedded.rules.iter().position(|rule| {
        rule.descriptor == CLR_BASE_SLOT && rule.export == "Microsoft.EntityFrameworkCore.DbContext"
    }).unwrap();
    let mut contradictory = embedded.clone();
    contradictory.rules[dbcontext].recognition[0].push(Condition {
        atom: Atom::NativeArity(1),
        negated: false,
    });
    assert!(matches!(
        Plan::compile([contradictory], limit(2), limit(8), decode_claim),
        Err(CompileError::InvalidRule)
    ));
    let mut unsupported_version = embedded;
    unsupported_version.rules[dbcontext].recognition[0].push(Condition {
        atom: Atom::ExactVersion("8.0.0".into()), negated: false,
    });
    assert!(matches!(Plan::compile([unsupported_version], limit(2), limit(8), decode_claim), Err(CompileError::InvalidRule)));
}

