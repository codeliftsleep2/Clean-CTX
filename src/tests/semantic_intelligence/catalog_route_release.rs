use super::*;

#[cfg(feature = "angular")]
#[test]
fn semantic_catalog_route_guard_release_reuses_native_route_and_independent_slots() {
    use crate::angular_meta::route_guards::project_with_plan;
    use crate::ir::typescript_resolution::TypeScriptAuthority;
    use crate::layers::meta::semantic::SemanticRelation::{GuardedBy, GuardedByCanLoad, GuardedByCanMatch, RegistersProvider, ResolvedBy};
    use crate::semantic_intelligence::catalog::{RouteGuardRole, ROUTE_PROVIDER_SLOT, ROUTE_RESOLVER_SLOT};

    let mut first: Package = serde_json::from_str(include_str!("../../angular_meta/route-guard-reference.json")).unwrap();
    let resolver = crate::angular_meta::route_resolvers::reference_package();
    first.descriptors.extend(resolver.descriptors);
    first.rules.extend(resolver.rules);
    let provider = crate::angular_meta::route_providers::reference_package();
    first.descriptors.extend(provider.descriptors);
    first.rules.extend(provider.rules);
    let mut next = first.clone();
    next.revision = 2;
    let slot = RouteGuardRole::Activate.slot();
    next.descriptors.iter_mut().find(|descriptor| descriptor.name == slot).unwrap().revision = 2;
    let rule = next.rules.iter_mut().find(|rule| rule.descriptor == slot).unwrap();
    rule.descriptor_revision = 2;
    rule.claim = "canActivateV2".into();
    rule.recognition[0].push(Condition { atom: Atom::ExactVersion("21.0.0".into()), negated: false });
    next.descriptors.iter_mut().find(|descriptor| descriptor.name == ROUTE_RESOLVER_SLOT).unwrap().revision = 2;
    let rule = next.rules.iter_mut().find(|rule| rule.descriptor == ROUTE_RESOLVER_SLOT).unwrap();
    rule.descriptor_revision = 2;
    rule.claim = "lookup".into();
    rule.recognition[0].push(Condition { atom: Atom::ExactVersion("21.0.0".into()), negated: false });
    next.descriptors.iter_mut().find(|descriptor| descriptor.name == ROUTE_PROVIDER_SLOT).unwrap().revision = 2;
    let rule = next.rules.iter_mut().find(|rule| rule.descriptor == ROUTE_PROVIDER_SLOT).unwrap();
    rule.descriptor_revision = 2;
    rule.claim = "serviceProviders".into();
    rule.recognition[0].push(Condition { atom: Atom::ExactVersion("21.0.0".into()), negated: false });
    let mut removed = next.clone();
    removed.revision = 3;
    removed.descriptors.iter_mut().find(|descriptor| descriptor.name == ROUTE_RESOLVER_SLOT).unwrap().revision = 3;
    removed.rules.retain(|rule| rule.descriptor != ROUTE_RESOLVER_SLOT);
    let previous = Revision { namespace: first.namespace.clone(), revision: 1 };
    let successor = Revision { namespace: next.namespace.clone(), revision: 2 };
    let retirement = Revision { namespace: removed.namespace.clone(), revision: 3 };
    let first_bytes = serde_json::to_vec(&first).unwrap();
    let next_bytes = serde_json::to_vec(&next).unwrap();
    let retired_bytes = serde_json::to_vec(&removed).unwrap();
    let trust = Trust {
        approved: BTreeMap::from([
            (previous.clone(), Sha256::digest(&first_bytes).into()),
            (successor.clone(), Sha256::digest(&next_bytes).into()),
            (retirement.clone(), Sha256::digest(&retired_bytes).into()),
        ]),
        revoked: BTreeSet::new(),
        delegated_packages: BTreeMap::new(),
    };
    let limits = Limits { packages: limit(1), package_bytes: limit(16_384), candidates: limit(7), expression: limit(2) };
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&mut db).unwrap();
    install(&mut db, &first_bytes, &trust, limits).unwrap();
    let predecessor = activate(&mut db, None, &[previous], &trust, limits, decode_claim).unwrap();
    install(&mut db, &next_bytes, &trust, limits).unwrap();
    let successor = activate(&mut db, Some(predecessor.epoch), &[successor], &trust, limits, decode_claim).unwrap();
    install(&mut db, &retired_bytes, &trust, limits).unwrap();
    let retirement = activate(&mut db, Some(successor.epoch), &[retirement], &trust, limits, decode_claim).unwrap();
    assert_eq!(successor.plan.route_guard_digest(), retirement.plan.route_guard_digest());
    assert_eq!(successor.plan.route_provider_revision().unwrap().digest, retirement.plan.route_provider_revision().unwrap().digest);
    assert_ne!(successor.plan.route_resolver_revision(), retirement.plan.route_resolver_revision());

    let root = tempfile::tempdir().unwrap();
    let router = root.path().join("node_modules/@angular/router");
    std::fs::create_dir_all(&router).unwrap();
    std::fs::write(router.join("index.d.ts"), "export interface Route { path:string; canActivate?:unknown[]; canActivateV2?:unknown[]; canActivateAlternative?:unknown[]; canMatch?:unknown[]; canLoad?:unknown[]; } export type Routes = Route[];").unwrap();
    std::fs::write(router.join("package.json"), r#"{"name":"@angular/router","version":"21.0.0","types":"index.d.ts"}"#).unwrap();
    let file = root.path().join("routes.ts");
    std::fs::write(root.path().join("tokens.ts"), "export class OldToken {} export class NewToken {}").unwrap();
    let source = "import type {Routes} from '@angular/router'; import {OldToken,NewToken} from './tokens'; function First() {} function Second() {} function Third() {} function Fourth() {} export const routes:Routes = [{path:'x',canActivate:[First],canActivateV2:[Fourth],canActivateAlternative:[First],canMatch:[Second],canLoad:[Third],resolve:{data:Second},lookup:{data:Third},providers:[OldToken],serviceProviders:[NewToken]}];";
    std::fs::write(&file, source).unwrap();
    let mut fields = crate::angular_meta::module_metadata::declaration_fields().to_vec();
    fields.extend(["canActivateV2", "canActivateAlternative"]);
    let native = TypeScriptAuthority::capture_with_demands(&file, source, &[root.path().into()], None, &fields, &[]);
    assert!(native.declaration_facets.iter().all(|facet| facet.decorators.is_empty()));
    assert!(crate::angular_meta::route_objects::has_source_route_root(&native));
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
    let shared = Plan::compile([shared], limit(7), limit(2), decode_claim).unwrap();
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
    let competing = Plan::compile([next], limit(8), limit(2), decode_claim).unwrap();
    assert_eq!(claims(&competing), [(GuardedByCanMatch, "Second".to_owned()), (GuardedByCanLoad, "Third".to_owned())]);

    use crate::angular_meta::class_role_authority::{InstalledRouteProjection, InstalledRolePlan};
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
                written_shapes: None,
                scope: scope.clone(),
                dependencies: Vec::new(),
                routes: Some(InstalledRouteProjection {
                    owner: owner.to_owned(),
                    guards_enrolled: true,
                    resolvers_enrolled: true,
                    components_enrolled: false,
                    children_enrolled: false, providers_enrolled: true,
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
    let resolver_targets = |artifact: &crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact| {
        artifact.semantic_edges().iter().filter(|edge| edge.relation == ResolvedBy)
            .map(|edge| edge.object.name.clone()).collect::<Vec<_>>()
    };
    let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
    let provider_targets = |artifact: &crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact| {
        artifact.semantic_edges().iter().filter(|edge| edge.relation == RegistersProvider && edge.subject.entity_type == "Route")
            .map(|edge| edge.object.name.clone()).collect::<Vec<_>>()
    };
    let old = project(Some(predecessor.plan.clone()));
    assert_eq!(activation_targets(&old), ["First"]);
    assert_eq!(resolver_targets(&old), ["Second"]);
    assert_eq!(provider_targets(&old), ["OldToken"]);
    assert!(!old.typescript_authority().covers_acquisition(generation, &["canActivateV2"], &[]));
    crate::work_observations_af_perf_002::reset();
    let mut revised = project(Some(successor.plan.clone()));
    assert_eq!(crate::work_observations_af_perf_002::snapshot().route_demand_root_passes, 1);
    assert_eq!(activation_targets(&revised), ["Fourth"]);
    assert_eq!(resolver_targets(&revised), ["Third"]);
    assert_eq!(provider_targets(&revised), ["NewToken"]);
    assert!(revised.typescript_authority().covers_acquisition(generation, &["serviceProviders"], &[]));
    assert!(revised.typescript_authority().covers_mapping_acquisition(generation, &["lookup"]));
    assert!(revised.typescript_authority().covers_acquisition(generation, &["canActivateV2"], &[]));
    assert!(revised.semantic_dependencies().contains(&dependency));
    let retained = revised.take_retained_authority();
    assert!(retained.admits_semantic_projection(revised.semantic_edges(), true));
    assert!(!retained.admits_semantic_projection(old.semantic_edges(), true));
    let mut overclaimed = revised.semantic_edges().to_vec();
    let mut legacy = overclaimed.iter().find(|edge| edge.relation == ResolvedBy).unwrap().clone();
    legacy.subject.canonical = None;
    legacy.object.canonical = None;
    overclaimed.push(legacy);
    assert!(!retained.admits_semantic_projection(&overclaimed, true));
    let incomplete: Vec<_> = revised.semantic_edges().iter().filter(|edge| edge.relation != GuardedByCanMatch).cloned().collect();
    assert!(!retained.admits_semantic_projection(&incomplete, true));
    let mut retired = project(Some(retirement.plan));
    assert!(resolver_targets(&retired).is_empty());
    assert_eq!(activation_targets(&retired), ["Fourth"]);
    assert_eq!(provider_targets(&retired), ["NewToken"]);
    let retired_authority = retired.take_retained_authority();
    assert!(retired_authority.admits_semantic_projection(retired.semantic_edges(), true));
    assert!(!retired_authority.admits_semantic_projection(revised.semantic_edges(), true));
    use crate::workspace::index::{SemanticFidelity, SemanticProjectionInput, WorkspaceIndex};
    let mut index = WorkspaceIndex::new();
    let publish = |index: &mut WorkspaceIndex, artifact: &crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact,
                   authority: &crate::mcp::semantic_compilation::retained::RetainedAuthority| {
        index.replace_semantic_projection_with_complete_authority(owner, SemanticProjectionInput {
            edges: artifact.semantic_edges().to_vec(),
            fidelity: SemanticFidelity::High,
            source_hash: artifact.source_hash().to_owned(),
            dependencies: artifact.semantic_dependencies().to_vec(),
            typescript_authority: authority.typescript_authority.clone(),
            angular_route_projection: authority.angular_route_projection.clone(),
            resolver_registrations: authority.resolver_registrations.clone(),
            resolver_registration_scope: authority.resolver_registration_scope,
        }, true)
    };
    publish(&mut index, &revised, &retained).unwrap();
    publish(&mut index, &retired, &retired_authority).unwrap();
    let route_plan = index.retained_angular_route_projection(owner).unwrap();
    assert!(route_plan.providers_enrolled);
    assert_eq!(index.resolver_registrations(owner).unwrap().records.len(), 0);
    let registrations: Vec<_> = retired.semantic_edges().iter().filter(|edge| {
        edge.relation == RegistersProvider && edge.subject.entity_type == "Route"
    }).cloned().collect();
    let mut rendered = [serde_json::json!({})];
    crate::angular_meta::provider_position::evidence::attach(&index, Some(&scope), &registrations, &mut rendered);
    assert_eq!(rendered[0]["evidence"]["provider_strategies"]["position"], "serviceProviders");
    let refused = project(None);
    assert!(activation_targets(&refused).is_empty());
    assert!(resolver_targets(&refused).is_empty());
    assert!(provider_targets(&refused).is_empty());
    std::fs::write(ticket, "2").unwrap();
    assert!(publish(&mut index, &revised, &retained).is_err());
    let mut stale_evidence = [serde_json::json!({})];
    crate::angular_meta::provider_position::evidence::attach(&index, Some(&scope), &registrations, &mut stale_evidence);
    assert!(stale_evidence[0].get("evidence").is_none());
    assert!(!retained.is_current(&native.source_hash));
    let stale = project(Some(successor.plan.clone()));
    assert!(activation_targets(&stale).is_empty());
    assert!(resolver_targets(&stale).is_empty());
    assert!(provider_targets(&stale).is_empty());
}

