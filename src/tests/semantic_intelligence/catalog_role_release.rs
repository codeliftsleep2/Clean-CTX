use super::*;

#[cfg(feature = "angular")]
#[test]
fn semantic_catalog_route_guard_release_reuses_native_route_and_independent_slots() {
    use crate::angular_meta::route_guards::project_with_plan;
    use crate::ir::typescript_resolution::TypeScriptAuthority;
    use crate::layers::meta::semantic::SemanticRelation::{GuardedBy, GuardedByCanLoad, GuardedByCanMatch};
    use crate::semantic_intelligence::catalog::RouteGuardRole;

    let first: Package = serde_json::from_str(include_str!("../../angular_meta/route-guard-reference.json")).unwrap();
    let mut next = first.clone();
    next.revision = 2;
    let slot = RouteGuardRole::Activate.slot();
    next.descriptors.iter_mut().find(|descriptor| descriptor.name == slot).unwrap().revision = 2;
    let rule = next.rules.iter_mut().find(|rule| rule.descriptor == slot).unwrap();
    rule.descriptor_revision = 2;
    rule.claim = "canActivateV2".into();
    rule.recognition[0].push(Condition { atom: Atom::ExactVersion("21.0.0".into()), negated: false });
    let previous = Revision { namespace: first.namespace.clone(), revision: 1 };
    let successor = Revision { namespace: next.namespace.clone(), revision: 2 };
    let first_bytes = serde_json::to_vec(&first).unwrap();
    let next_bytes = serde_json::to_vec(&next).unwrap();
    let trust = Trust {
        approved: BTreeMap::from([
            (previous.clone(), Sha256::digest(&first_bytes).into()),
            (successor.clone(), Sha256::digest(&next_bytes).into()),
        ]),
        revoked: BTreeSet::new(),
        delegated_packages: BTreeMap::new(),
    };
    let limits = Limits { packages: limit(1), package_bytes: limit(16_384), candidates: limit(6), expression: limit(2) };
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&mut db).unwrap();
    install(&mut db, &first_bytes, &trust, limits).unwrap();
    let predecessor = activate(&mut db, None, &[previous], &trust, limits, decode_claim).unwrap();
    install(&mut db, &next_bytes, &trust, limits).unwrap();
    let successor = activate(&mut db, Some(predecessor.epoch), &[successor], &trust, limits, decode_claim).unwrap();

    let root = tempfile::tempdir().unwrap();
    let router = root.path().join("node_modules/@angular/router");
    std::fs::create_dir_all(&router).unwrap();
    std::fs::write(router.join("index.d.ts"), "export interface Route { path:string; canActivate?:unknown[]; canActivateV2?:unknown[]; canActivateAlternative?:unknown[]; canMatch?:unknown[]; canLoad?:unknown[]; } export type Routes = Route[];").unwrap();
    std::fs::write(router.join("package.json"), r#"{"name":"@angular/router","version":"21.0.0","types":"index.d.ts"}"#).unwrap();
    let file = root.path().join("routes.ts");
    let source = "import type {Routes} from '@angular/router'; function First() {} function Second() {} function Third() {} function Fourth() {} export const routes:Routes = [{path:'x',canActivate:[First],canActivateV2:[Fourth],canActivateAlternative:[First],canMatch:[Second],canLoad:[Third]}];";
    std::fs::write(&file, source).unwrap();
    let mut fields = crate::angular_meta::module_metadata::declaration_fields().to_vec();
    fields.extend(["canActivateV2", "canActivateAlternative"]);
    let native = TypeScriptAuthority::capture_with_demands(&file, source, &[root.path().into()], None, &fields, &[]);
    let claims = |plan: &Plan<String>| {
        project_with_plan(&native, plan).into_iter().map(|edge| {
            assert!(edge.subject.canonical.is_some() && edge.object.canonical.is_some());
            (edge.relation, edge.object.name)
        }).collect::<Vec<_>>()
    };
    assert_eq!(claims(&predecessor.plan), [(GuardedBy, "First".to_owned()), (GuardedByCanMatch, "Second".to_owned()), (GuardedByCanLoad, "Third".to_owned())]);
    assert_eq!(claims(&successor.plan), [(GuardedBy, "Fourth".to_owned()), (GuardedByCanMatch, "Second".to_owned()), (GuardedByCanLoad, "Third".to_owned())]);
    let mut shared = next.clone();
    shared.rules.iter_mut()
        .find(|rule| rule.descriptor == RouteGuardRole::Match.slot())
        .unwrap()
        .claim = "canActivateV2".into();
    let shared = Plan::compile([shared], limit(6), limit(2), decode_claim).unwrap();
    assert_eq!(
        claims(&shared),
        [
            (GuardedBy, "Fourth".to_owned()),
            (GuardedByCanMatch, "Fourth".to_owned()),
            (GuardedByCanLoad, "Third".to_owned()),
        ],
    );
    let mut conflict = next.rules.iter().find(|rule| rule.descriptor == slot).unwrap().clone();
    conflict.id = "competing-activate".into();
    conflict.claim = "canActivateAlternative".into();
    next.rules.push(conflict);
    let competing = Plan::compile([next], limit(6), limit(2), decode_claim).unwrap();
    assert_eq!(claims(&competing), [(GuardedByCanMatch, "Second".to_owned()), (GuardedByCanLoad, "Third".to_owned())]);

    use crate::angular_meta::class_role_authority::{InstalledProjection, InstalledRolePlan};
    use crate::compression::Fidelity;
    use crate::mcp::semantic_compilation::compile::{CompilationRequest, compile_source_artifact_in_operation};
    use crate::workspace::scope::WorkspaceScope;
    let owner = file.to_str().unwrap();
    let scope = WorkspaceScope::new(root.path().to_str(), &[]).unwrap();
    let ticket = root.path().join("activation-ticket");
    std::fs::write(&ticket, "1").unwrap();
    let dependency = crate::layers::meta::semantic::SemanticDependency::current(ticket.to_str().unwrap().into());
    let project = |plan: Option<Arc<Plan<String>>>| {
        compile_source_artifact_in_operation(
            CompilationRequest {
                file_path: owner,
                source,
                fidelity: Fidelity::High,
                config: &crate::tests::test_config(),
                authorized_roots: &[root.path().to_path_buf()],
                typescript_project: None,
                focus: None,
                skip_set: None,
                path_alias: owner,
                previous_version: 0,
                canonical_owner: owner,
                #[cfg(feature = "csharp")]
                csharp_authority: None,
            },
            None,
            |_| Some(InstalledRolePlan {
                plan: None,
                class_enrolled: false,
                member_plan: None,
                member_dependencies: Vec::new(),
                scope: scope.clone(),
                dependencies: Vec::new(),
                guards: Some(InstalledProjection {
                    owner: owner.to_owned(),
                    plan,
                    dependencies: vec![dependency.clone()],
                }),
            }),
            #[cfg(feature = "csharp")]
            |_| None,
        ).unwrap()
    };
    let activation_targets = |artifact: &crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact| {
        artifact.semantic_edges().iter().filter(|edge| edge.relation == GuardedBy)
            .map(|edge| edge.object.name.clone()).collect::<Vec<_>>()
    };
    let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
    let old = project(Some(predecessor.plan.clone()));
    assert_eq!(activation_targets(&old), ["First"]);
    assert!(!old.typescript_authority().covers_acquisition(generation, &["canActivateV2"], &[]));
    let mut revised = project(Some(successor.plan.clone()));
    assert_eq!(activation_targets(&revised), ["Fourth"]);
    assert!(revised.typescript_authority().covers_acquisition(generation, &["canActivateV2"], &[]));
    assert!(revised.semantic_dependencies().contains(&dependency));
    let retained = revised.take_retained_authority();
    assert!(retained.admits_semantic_projection(revised.semantic_edges(), true));
    assert!(!retained.admits_semantic_projection(old.semantic_edges(), true));
    let incomplete: Vec<_> = revised.semantic_edges().iter().filter(|edge| edge.relation != GuardedByCanMatch).cloned().collect();
    assert!(!retained.admits_semantic_projection(&incomplete, true));
    let refused = project(None);
    assert!(activation_targets(&refused).is_empty());
    std::fs::write(ticket, "2").unwrap();
    assert!(!retained.is_current(&native.source_hash));
    let stale = project(Some(successor.plan.clone()));
    assert!(activation_targets(&stale).is_empty());
}

#[cfg(feature = "angular")]
#[test]
fn semantic_catalog_member_release_reuses_native_export_proof() {
    use crate::angular_meta::member_authority::resolve_member_recipe;
    use crate::ir::typescript_resolution::TypeScriptAuthority;
    use crate::layers::meta::semantic::SemanticRelation::{HasInput, HasOutput};
    use crate::layers::meta::semantic::MemberRelationship::{Input, Output};

    let first: Package = serde_json::from_str(include_str!(
        "../../angular_meta/member-signal-reference.json"
    ))
    .unwrap();
    let mut next = first.clone();
    next.revision = 2;
    next.descriptors[0].revision = 2;
    for rule in &mut next.rules {
        rule.descriptor_revision = 2;
        if rule.export == "model" {
            rule.claim = r#"{"relationships":["HasInput"],"required":true,"written_required":false}"#.into();
            rule.recognition[0].push(Condition {
                atom: Atom::ExactVersion("21.0.0".into()),
                negated: false,
            });
        }
    }
    let old = Revision { namespace: first.namespace.clone(), revision: 1 };
    let new = Revision { namespace: next.namespace.clone(), revision: 2 };
    let old_bytes = serde_json::to_vec(&first).unwrap();
    let new_bytes = serde_json::to_vec(&next).unwrap();
    let trust = Trust {
        approved: BTreeMap::from([
            (old.clone(), Sha256::digest(&old_bytes).into()),
            (new.clone(), Sha256::digest(&new_bytes).into()),
        ]),
        revoked: BTreeSet::new(),
        delegated_packages: BTreeMap::new(),
    };
    let limits = Limits {
        packages: limit(1), package_bytes: limit(16_384), candidates: limit(2), expression: limit(2),
    };
    let root = tempfile::tempdir().unwrap();
    crate::tests::angular_authority_fixture::install(root.path());
    let core = root.path().join("node_modules/@angular/core");
    std::fs::write(core.join("index.d.ts"), "export declare function model(value: unknown): unknown; export declare function Component(metadata: unknown): any;").unwrap();
    std::fs::write(core.join("package.json"), r#"{"name":"@angular/core","version":"21.0.0","types":"index.d.ts"}"#).unwrap();
    let source = "import {Component,model} from '@angular/core'; @Component({}) export class Panel { selected = model(false); selectedAgain = model(true); method() { model(false); } }";
    let file = root.path().join("app.ts");
    std::fs::write(&file, source).unwrap();
    let authority = TypeScriptAuthority::capture_with_demands(
        &file, source, &[root.path().into()], None, &[], &[("@angular/core", "model")],
    );
    let endpoint = &authority.package_exports.iter().find(|proof| {
        proof.name == "@angular/core" && proof.declaration.name == "model"
    }).unwrap().declaration;
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&mut db).unwrap();
    install(&mut db, &old_bytes, &trust, limits).unwrap();
    let first = activate(&mut db, None, &[old], &trust, limits, decode_claim).unwrap();
    install(&mut db, &new_bytes, &trust, limits).unwrap();
    let second = activate(&mut db, Some(first.epoch), &[new], &trust, limits, decode_claim).unwrap();
    assert_eq!(resolve_member_recipe(&first.plan, &authority, endpoint).unwrap().relationships, [Input, Output]);
    assert_eq!(resolve_member_recipe(&second.plan, &authority, endpoint).unwrap().relationships, [Input]);
    let mut foreign = endpoint.clone();
    foreign.source_hash.push_str("-foreign");
    assert!(resolve_member_recipe(&second.plan, &authority, &foreign).is_none());

    use crate::angular_meta::class_role_authority::InstalledRolePlan;
    use crate::compression::Fidelity;
    use crate::mcp::semantic_compilation::compile::{CompilationRequest, compile_source_artifact_in_operation};
    use crate::workspace::scope::WorkspaceScope;
    let owner = file.to_str().unwrap();
    let scope = WorkspaceScope::new(root.path().to_str(), &[]).unwrap();
    let witnesses = tempfile::tempdir().unwrap();
    let ticket = witnesses.path().join("activation");
    std::fs::write(&ticket, "current").unwrap();
    let dependency = crate::layers::meta::semantic::SemanticDependency::current(ticket.to_str().unwrap().into());
    let project = |plan: Option<Arc<Plan<String>>>| {
        compile_source_artifact_in_operation(
            CompilationRequest {
                file_path: owner,
                source,
                fidelity: Fidelity::High,
                config: &crate::tests::test_config(),
                authorized_roots: &[root.path().to_path_buf()],
                typescript_project: None,
                focus: None,
                skip_set: None,
                path_alias: owner,
                previous_version: 0,
                canonical_owner: owner,
                #[cfg(feature = "csharp")]
                csharp_authority: None,
            },
            None,
            |_| Some(InstalledRolePlan {
                plan: None,
                class_enrolled: false,
                member_plan: Some(plan),
                scope: scope.clone(),
                dependencies: Vec::new(),
                member_dependencies: vec![dependency.clone()],
                guards: None,
            }),
            #[cfg(feature = "csharp")]
            |_| None,
        ).unwrap()
    };
    for (plan, expected) in [
        (Some(first.plan.clone()), vec![HasInput, HasOutput]),
        (Some(second.plan.clone()), vec![HasInput]),
        (None, Vec::new()),
    ] {
        let before = crate::work_observations_af_perf_002::snapshot().angular_member_recipe_evaluations;
        let evaluations = usize::from(plan.is_some());
        let artifact = project(plan);
        assert_eq!(crate::work_observations_af_perf_002::snapshot().angular_member_recipe_evaluations - before, evaluations);
        assert!(artifact.semantic_dependencies().contains(&dependency));
        for field in ["selected", "selectedAgain"] {
            let mut relations = Vec::new();
            for edge in artifact.semantic_edges().iter().filter(|edge| {
                edge.subject.name == "Panel" && edge.object.name == field
                    && matches!(edge.relation, HasInput | HasOutput)
            }) {
                assert!(edge.subject.canonical.is_some() && edge.object.canonical.is_some());
                relations.push(edge.relation);
            }
            assert_eq!(relations, expected);
        }
    }
    std::fs::write(ticket, "retired").unwrap();
    let stale = project(Some(second.plan.clone()));
    assert!(!stale.semantic_edges().iter().any(|edge| {
        edge.object.name == "selected" && matches!(edge.relation, HasInput | HasOutput)
    }));
}

#[cfg(feature = "angular")]
#[test]
fn semantic_catalog_knowledge_release_changes_rules_over_retained_native_versions() {
    use crate::angular_meta::class_role_authority::{
        RolePackages, resolve_facet_role, resolve_written_role,
    };
    use crate::ir::typescript_resolution::Resolution;
    use crate::ir::typescript_resolution::TypeScriptAuthority;
    use crate::ir::typescript_resolution::declaration_facets::ExpressionValue;
    use crate::semantic_intelligence::Refusal;
    use crate::semantic_intelligence::typescript::Operation;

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
            if revision == 2 && rule.export == "Directive" {
                rule.recognition[0].extend([
                    Condition {
                        atom: Atom::WrittenString {
                            property: "selector".into(),
                            value: "[behavior]".into(),
                        },
                        negated: false,
                    },
                    Condition {
                        atom: Atom::WrittenPresence {
                            property: "selector".into(),
                        },
                        negated: false,
                    },
                ]);
            }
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
        expression: limit(4),
    };
    let workspace = tempfile::tempdir().unwrap();
    let source = "import {Component, Directive} from '@angular/core'; @Component({}) export class Panel {} @Directive({selector: '[behavior]'}) export class Behavior {}";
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
        TypeScriptAuthority::capture_with_demands(
            &file,
            source,
            &[workspace.path().into()],
            None,
            &["selector"],
            &[
                ("@angular/core", "Component"),
                ("@angular/core", "Directive"),
            ],
        )
    };
    let legacy = capture("19.0.0");
    let current = capture("20.0.0");
    let mut missing_packages = current.clone();
    missing_packages.package_exports.clear();
    assert!(current.same_decorator_bindings(&current));
    assert!(!current.same_decorator_bindings(&missing_packages));
    let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
    let classify =
        |plan: &Plan<String>, authority: &TypeScriptAuthority, api: &str, expected_observations| {
            let operation = Operation::open(authority, source, generation, None).unwrap();
            let owner_name = match api {
                "Component" => "Panel",
                "Directive" => "Behavior",
                _ => unreachable!("unsupported fixture role"),
            };
            let (facet_index, owner) = authority
                .declaration_facets
                .iter()
                .enumerate()
                .find(|(_, facet)| facet.declaration.name == owner_name)
                .unwrap();
            let [decorator] = owner.decorators.as_slice() else {
                panic!("expected one written decorator on {owner_name}");
            };
            let ExpressionValue::Reference(Resolution::Resolved(endpoint)) =
                &decorator.callee.value
            else {
                panic!("expected resolved decorator on {owner_name}");
            };
            assert_eq!(endpoint.name, api);
            let mut observations = 0;
            let result = resolve_facet_role(
                plan,
                &mut RolePackages::new(&operation),
                (facet_index, owner),
                0,
                |field, proof| {
                    assert_eq!(field, "selector");
                    assert_eq!(proof, Ok(Evidence::Proved));
                    observations += 1;
                },
            )
            .map(|resolved| resolved.into_parts().0.clone());
            assert_eq!(observations, expected_observations);
            result
        };
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&mut db).unwrap();
    install(&mut db, &old_bytes, &trust, limits).unwrap();
    let first = activate(&mut db, None, &[old], &trust, limits, decode_claim).unwrap();
    let role_slot = crate::angular_meta::class_role_authority::SLOT;
    let first_revision = first.plan.classification_revision(role_slot).unwrap();
    assert_eq!(first_revision.package, 1);
    let mut reordered: crate::semantic_intelligence::catalog::Package =
        serde_json::from_slice(&old_bytes).unwrap();
    reordered.rules.reverse();
    let reordered_plan = crate::semantic_intelligence::catalog::Plan::compile(
        [reordered],
        limits.candidates,
        limits.expression,
        decode_claim,
    )
    .unwrap();
    assert_eq!(
        reordered_plan.classification_revision(role_slot),
        Some(first_revision)
    );
    let operation = Operation::open(&current, source, generation, None).unwrap();
    let owner = &current
        .declaration_facets
        .iter()
        .find(|facet| facet.declaration.name == "Panel")
        .unwrap()
        .declaration;
    let mut wrong_revision = owner.clone();
    wrong_revision.source_hash.push_str("-stale");
    let mut wrong_span = owner.clone();
    wrong_span.start += 1;
    let mut competing = current.clone();
    let mut conflicting_export = current
        .package_exports
        .iter()
        .find(|proof| proof.name == "@angular/core" && proof.declaration.name == "Component")
        .unwrap()
        .clone();
    conflicting_export.version = Some("99.0.0".into());
    competing.package_exports.push(conflicting_export);
    let competing_operation = Operation::open(&competing, source, generation, None).unwrap();
    assert_eq!(
        resolve_written_role(
            &first.plan,
            &mut RolePackages::new(&competing_operation),
            owner,
            0,
            |_, _| panic!("competing package proofs must stop property acquisition"),
        )
        .err(),
        Some(Refusal::CompetingProof),
    );
    let mut packages = RolePackages::new(&operation);
    for (owner, refusal) in [
        (wrong_revision, Refusal::DifferentIdentity),
        (wrong_span, Refusal::MissingProof),
    ] {
        assert_eq!(
            resolve_written_role(&first.plan, &mut packages, &owner, 0, |_, _| panic!(
                "an incompatible owner must not request property proof"
            ),)
            .err(),
            Some(refusal),
        );
    }
    assert_eq!(packages.observation_count(), 0);
    let (facet_index, facet) = current
        .declaration_facets
        .iter()
        .enumerate()
        .find(|(_, facet)| &facet.declaration == owner)
        .unwrap();
    let detached_facet = facet.clone();
    let other_facet_index = current
        .declaration_facets
        .iter()
        .position(|candidate| candidate.declaration.name == "Behavior")
        .unwrap();
    assert_ne!(facet_index, other_facet_index);
    for capture in [(facet_index, &detached_facet), (other_facet_index, facet)] {
        assert_eq!(
            resolve_facet_role(&first.plan, &mut packages, capture, 0, |_, _| {
                panic!("a mismatched facet must not request property proof")
            })
            .err(),
            Some(Refusal::MissingProof),
        );
    }
    assert_eq!(
        resolve_facet_role(
            &first.plan,
            &mut packages,
            (facet_index, facet),
            facet.decorators.len(),
            |_, _| panic!("an absent decorator must not request property proof"),
        )
        .err(),
        Some(Refusal::MissingProof),
    );
    assert_eq!(packages.observation_count(), 0);
    assert_eq!(
        classify(&first.plan, &legacy, "Component", 0).as_deref(),
        Ok("Component")
    );
    assert_eq!(
        classify(&first.plan, &current, "Directive", 0),
        Err(Refusal::NoApplicableRule)
    );
    assert_eq!(
        classify(&first.plan, &current, "Component", 0).as_deref(),
        Ok("Component")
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
    let second_revision = second.plan.classification_revision(role_slot).unwrap();
    assert_eq!(second_revision.package, 2);
    assert_eq!(second_revision.descriptor, first_revision.descriptor);
    assert_ne!(second_revision.digest, first_revision.digest);
    assert_eq!(
        first.plan.classification_revision(role_slot),
        Some(first_revision)
    );
    assert_eq!(
        classify(&second.plan, &legacy, "Component", 0).as_deref(),
        Ok("Component")
    );
    assert_eq!(
        classify(&second.plan, &legacy, "Directive", 0),
        Err(Refusal::NoApplicableRule)
    );
    assert_eq!(
        classify(&second.plan, &current, "Component", 0),
        Err(Refusal::NoApplicableRule)
    );
    assert_eq!(
        classify(&second.plan, &current, "Directive", 1).as_deref(),
        Ok("Directive")
    );
    assert_eq!(
        classify(&first.plan, &current, "Directive", 0),
        Err(Refusal::NoApplicableRule)
    );
    assert_eq!(
        classify(&first.plan, &current, "Component", 0).as_deref(),
        Ok("Component")
    );
}
