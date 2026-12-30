//! Shared neutral mechanism, separate Angular roles and exact demand ownership.
use super::typescript_children_selection_support::*;
use crate::ir::typescript_resolution::declaration_facets::ExpressionValue;
use crate::ir::typescript_resolution::{Namespace, Resolution, TypeScriptAuthority};
use crate::layers::meta::canonical_endpoint::CanonicalEndpoint;
use crate::layers::meta::semantic::SemanticRelation;
use serde_json::json;

pub(super) fn setup_role(
    form: &str,
    role: &str,
) -> (tempfile::TempDir, crate::config::CleanCtxConfig) {
    let (root, config) = setup(form);
    let p = root.path();
    let core = p.join("node_modules/@angular/core/index.d.ts");
    let mut text = std::fs::read_to_string(&core).unwrap();
    text.push_str("\nexport declare function NgModule(metadata:unknown):any;\n");
    std::fs::write(core, text).unwrap();
    for side in ["a", "b"] {
        let text = match role {
            "module" => {
                "import {NgModule} from '@angular/core'; @NgModule({}) export class Screen {}"
            }
            "routes" => {
                "import {Routes} from '@angular/router'; import {Screen as Eager} from './screen-a'; import {Token} from './left'; export const Screen:Routes=[{path:'selected',component:Eager,providers:[Token]}];"
            }
            _ => "export const Screen=123;",
        };
        std::fs::write(p.join(format!("feature-{side}.ts")), text).unwrap();
        std::fs::write(
            p.join(format!("lazy-{side}.ts")),
            format!("export {{Screen}} from './feature-{side}';"),
        )
        .unwrap();
        std::fs::write(
            p.join(format!("alias-{side}.ts")),
            format!("export {{Screen as PublicScreen}} from './feature-{side}';"),
        )
        .unwrap();
    }
    for owner in ["one.ts", "two.ts"] {
        let file = p.join(owner);
        let text = std::fs::read_to_string(&file)
            .unwrap()
            .replace("import('./screen-a')", "import('./feature-a')")
            .replace("import('./screen-b')", "import('./feature-b')");
        std::fs::write(file, text).unwrap();
    }
    (root, config)
}

pub(super) fn selected_role(
    state: &crate::mcp::McpState,
    p: &std::path::Path,
    a: &TypeScriptAuthority,
    target: &crate::ir::typescript_resolution::DeclarationId,
    role: &str,
) {
    let facet = a
        .declaration_facets
        .iter()
        .find(|f| f.declaration == *target)
        .expect("stage=selected-target-facet-prerequisite");
    if role == "module" {
        assert_eq!(
            crate::angular_meta::class_role_authority::declaration_role(a, target),
            Some(crate::angular_meta::decorators::ClassKind::Module),
            "stage=selected-native-Module-prerequisite"
        );
    } else if role == "routes" {
        let independent = capture(
            state,
            p,
            target.source.file_name().unwrap().to_str().unwrap(),
        );
        let native = crate::angular_meta::route_providers::project(&independent);
        assert!(native.iter().any(|edge|edge.relation==SemanticRelation::RegistersProvider&&matches!(&edge.subject.canonical,Some(CanonicalEndpoint::RouteOccurrence{route_occurrence}) if route_occurrence.root==(&facet.declaration).into())),"stage=selected-native-const-Routes-prerequisite");
        let exact = independent
            .declaration_facets
            .iter()
            .find(|f| f.declaration == *target)
            .unwrap();
        assert_eq!(
            serde_json::to_value(&facet.type_annotation).unwrap(),
            serde_json::to_value(&exact.type_annotation).unwrap(),
            "stage=selected-Routes-annotation-prerequisite"
        );
        assert_eq!(
            serde_json::to_value(&facet.initializer).unwrap(),
            serde_json::to_value(&exact.initializer).unwrap(),
            "stage=selected-Routes-initializer-prerequisite"
        );
        let ExpressionValue::Reference(Resolution::Resolved(api)) =
            &facet.type_annotation.as_ref().unwrap().value
        else {
            panic!("stage=selected-Routes-type-reference-prerequisite")
        };
        assert!(
            crate::angular_meta::class_role_authority::public_entry_api(
                a,
                api,
                "@angular/router",
                "@angular/router",
                "Routes",
                Namespace::Type
            ),
            "stage=selected-native-Routes-package-prerequisite"
        );
    } else {
        assert!(crate::angular_meta::class_role_authority::declaration_role(a, target).is_none());
    }
}
#[test]
fn issue_162_shared_selection_module_routes_and_ordinary_exports() {
    let _serial = crate::protocol::handler_response_serial();
    for role in ["module", "routes", "ordinary"] {
        for form in ["direct", "reexport", "alias"] {
            let (root, config) = setup_role(form, role);
            let p = root.path();
            let state = crate::mcp::McpState::new(config);
            for owner in ["one.ts", "two.ts"] {
                let a = capture(&state, p, owner);
                let selections = proofs(&a);
                assert_eq!(
                    selections
                        .iter()
                        .filter(|s| s.target.source.ends_with("feature-a.ts"))
                        .count(),
                    4
                );
                assert_eq!(
                    selections
                        .iter()
                        .filter(|s| s.target.source.ends_with("feature-b.ts"))
                        .count(),
                    3
                );
                for selected in selections {
                    selected_role(&state, p, &a, &selected.target, role);
                }
                assert_eq!(crate::angular_meta::route_components::project(&a).len(), 1);
                assert!(
                    crate::angular_meta::route_lazy_components::project(&a).is_empty(),
                    "neutral loadChildren proof cannot publish Component membership"
                );
            }
            if role == "ordinary" {
                let response = call(
                    &state,
                    p,
                    "workspace_query",
                    json!({"type":"forward_edges","domain":"angular","entity_type":"Route","name":"same"}),
                );
                assert!(!response["edges"].as_array().unwrap().iter().any(|e|e["relation"]=="LoadsChildren"||e["relation"]=="RouteMapsTo"));
            }
        }
    }
}
fn rename_fields(v: &mut crate::ir::typescript_resolution::declaration_facets::ExpressionFacet) {
    match &mut v.value {
        ExpressionValue::Array(values) => {
            for v in values {
                rename_fields(v);
            }
        }
        ExpressionValue::Object(fields) => {
            for (name, v) in fields {
                if name == "loadChildren" {
                    *name = "providers".into();
                }
                rename_fields(v);
            }
        }
        _ => {}
    }
}
#[test]
fn issue_162_shared_selection_origin_duplicate_and_crossed_field_refusal() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, config) = setup("direct");
    let p = root.path();
    let state = crate::mcp::McpState::new(config.clone());
    let a = capture(&state, p, "one.ts");
    proofs(&a);
    let at = a.arrow_selections[0].outer;
    let mut bad = a.clone();
    for f in &mut bad.declaration_facets {
        if let Some(v) = &mut f.initializer {
            rename_fields(v);
        }
    }
    assert!(
        bad.arrow_selection_at(at).is_none(),
        "unsupported origin cannot borrow proof"
    );
    for field in ["loadChildren", "loadComponent"] {
        std::fs::write(p.join("one.ts"),format!("import type {{Routes}} from '@angular/router'; import {{Screen}} from './screen-a'; import {{Token}} from './left'; export const routes:Routes=[{{path:'eager',component:Screen,providers:[Token]}},{{path:'duplicate',{field}:()=>import('./screen-a').then(m=>m.Screen),{field}:()=>import('./screen-b').then(m=>m.Screen)}}];")).unwrap();
        let state = crate::mcp::McpState::new(config.clone());
        let duplicate = capture(&state, p, "one.ts");
        assert_eq!(duplicate.arrow_selections.len(), 2);
        assert!(
            duplicate
                .arrow_selections
                .iter()
                .all(|s| duplicate.arrow_selection_at(s.outer).is_none()),
            "duplicate origin {field}"
        );
    }
}

#[test]
fn issue_162_shared_selection_two_origins_and_unapproved_property() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, config) = setup("direct");
    let p = root.path();
    std::fs::write(p.join("one.ts"),"import type {Routes} from '@angular/router'; export const routes:Routes=[{path:'mixed',loadComponent:()=>import('./screen-a').then(m=>m.Screen),loadChildren:()=>import('./screen-b').then(m=>m.Screen)}];").unwrap();
    std::fs::write(p.join("metadata.ts"),"import {Component} from '@angular/core'; @Component({useFactory:()=>import('./screen-a').then(m=>m.Screen)}) export class Other {}").unwrap();
    let state = crate::mcp::McpState::new(config);
    let a = capture(&state, p, "one.ts");
    assert_eq!(a.arrow_selections.len(), 2);
    assert!(
        a.arrow_selections
            .iter()
            .all(|s| a.arrow_selection_at(s.outer).is_some())
    );
    assert_eq!(
        crate::angular_meta::route_lazy_components::project(&a).len(),
        1
    );
    let metadata = capture(&state, p, "metadata.ts");
    assert!(
        metadata.arrow_selections.is_empty(),
        "already-demanded unapproved property cannot nominate neutral selection"
    );
}

#[test]
fn issue_192_native_arrow_demands_are_independent_of_framework_role() {
    use crate::ir::typescript_resolution::CaptureDemands;
    let (root, _) = setup("direct");
    let file = root.path().join("one.ts");
    let source = "import type {Routes} from '@angular/router'; function Gate() {} export const routes:Routes=[{path:'selected',canActivate:[Gate],resolve:{data:Gate},loadScreenV2:()=>import('./screen-a').then(m=>m.Screen)}];";
    std::fs::write(&file, source).unwrap();
    let roots = [root.path().to_path_buf()];
    let authority = TypeScriptAuthority::capture_with_projection_demands(
        &file, source, &roots, None,
        CaptureDemands { fields: &["path", "loadScreenV2"], call_apis: &[], mapping_fields: &[], arrow_fields: &[] },
        None,
    );
    assert!(authority.capture_current);
    assert!(authority.arrow_selections.is_empty());
    let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
    assert!(!authority.covers_arrow_acquisition(generation, &["loadScreenV2"]));
    let selected = authority.recapture_with_projection_fields(source, &roots, None, (&[], &[], &["loadScreenV2"]), None).unwrap();
    assert!(selected.preserves_acquisition_of(&authority));
    assert!(selected.covers_arrow_acquisition(generation, &["loadScreenV2"]));
    assert_eq!(selected.arrow_selections.len(), 1);
    let span = selected.arrow_selections[0].outer;
    crate::work_observations_af_perf_002::reset();
    let proof = selected.arrow_selection_for_field(span, Some("loadScreenV2")).unwrap();
    assert_eq!(proof.target.name, "Screen");
    let work = crate::work_observations_af_perf_002::snapshot();
    assert_eq!(work.typescript_demanded_selection_scans, 1);
    assert_eq!(work.typescript_demanded_selection_visits, selected.demanded_occurrences.len());
    assert!(selected.arrow_selection_for_field(span, Some("loadComponent")).is_none());
    assert!(crate::angular_meta::route_lazy_components::project(&selected).is_empty());
    use crate::semantic_intelligence::catalog::{Plan, RouteTargetRole};
    let mut package = crate::angular_meta::route_targets::reference_package();
    package.revision = 2;
    for descriptor in &mut package.descriptors { descriptor.revision = 2; }
    for rule in &mut package.rules {
        rule.claim = "loadScreenV2".into();
        rule.descriptor_revision = 2;
    }
    let compile = |package| Plan::compile([package], std::num::NonZeroUsize::new(3).unwrap(), std::num::NonZeroUsize::MIN, |claim| Some(claim.to_owned())).unwrap();
    let plan = compile(package.clone());
    let edges = crate::angular_meta::route_targets::project_with_plan(&selected, RouteTargetRole::LazyComponent, &plan);
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].object.name, "Screen");
    assert!(edges[0].object.canonical.is_some());
    for role in [RouteTargetRole::EagerComponent, RouteTargetRole::LazyChildren] {
        assert!(crate::angular_meta::route_targets::project_with_plan(&selected, role, &plan).is_empty());
    }
    crate::work_observations_af_perf_002::reset();
    assert_eq!(crate::angular_meta::route_targets::project_all_with_plan(&selected, &plan).len(), 1);
    let shared = crate::work_observations_af_perf_002::snapshot();
    assert_eq!(shared.route_target_arrow_replays, 1);
    assert_eq!(shared.route_target_role_evaluations, 2);
    assert!(selected.recapture_with_projection_fields(source, &roots, None, (&[], &[], &["loadScreenV2"]), None).is_none());
    let restored: TypeScriptAuthority = serde_json::from_value(serde_json::to_value(&selected).unwrap()).unwrap();
    assert!(restored.arrow_selection_for_field(span, Some("loadScreenV2")).is_some());
    assert!(restored.arrow_selection_for_field(span, Some("loadComponent")).is_none());

    use crate::angular_meta::class_role_authority::{InstalledRolePlan, InstalledRouteProjection};
    use crate::mcp::semantic_compilation::compile::{CompilationRequest, compile_source_artifact_in_operation};
    let owner = file.to_str().unwrap();
    let scope = crate::workspace::scope::WorkspaceScope::new(root.path().to_str().unwrap(), &[]).unwrap();
    let witness = root.path().join("route-target-activation");
    std::fs::write(&witness, "current").unwrap();
    let dependency = crate::layers::meta::semantic::SemanticDependency::current(witness.to_str().unwrap().into());
    let plan = std::sync::Arc::new(plan);
    let production = |plan: Option<std::sync::Arc<Plan<String>>>| compile_source_artifact_in_operation(
        CompilationRequest {
            file_path: owner, source, fidelity: crate::compression::Fidelity::High,
            config: &crate::tests::test_config(), authorized_roots: &roots,
            typescript_project: None, focus: None, skip_set: None, path_alias: owner,
            previous_version: 0, canonical_owner: owner,
            #[cfg(feature = "csharp")]
            csharp_authority: None,
        }, None,
        |_| Some(InstalledRolePlan {
            plan: None, class_enrolled: false, member_plan: None, scope: scope.clone(),
            dependencies: Vec::new(), member_dependencies: Vec::new(),
            written_shapes: None,
            routes: Some(InstalledRouteProjection {
                owner: owner.to_owned(), plan, guards_enrolled: false, resolvers_enrolled: false,
                components_enrolled: true, children_enrolled: true, providers_enrolled: false, dependencies: vec![dependency.clone()],
            }),
        }),
        #[cfg(feature = "csharp")]
        |_| None,
    ).unwrap();
    let target_edges = |artifact: &crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact| artifact.semantic_edges().iter().filter(|edge| matches!(edge.relation, SemanticRelation::RouteMapsTo | SemanticRelation::LoadsChildren)).count();
    let unrelated = |artifact: &crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact| {
        [SemanticRelation::GuardedBy, SemanticRelation::ResolvedBy].into_iter().all(|relation| artifact.semantic_edges().iter().any(|edge| edge.relation == relation && edge.object.name == "Gate"))
    };
    let mut installed = production(Some(plan.clone()));
    assert_eq!(target_edges(&installed), 1);
    assert!(unrelated(&installed));
    assert!(installed.typescript_authority().covers_arrow_acquisition(generation, &["loadScreenV2"]));
    assert!(installed.semantic_dependencies().contains(&dependency));
    let retained = installed.take_retained_authority();
    assert!(retained.admits_semantic_projection(installed.semantic_edges(), true));
    let incomplete: Vec<_> = installed.semantic_edges().iter().filter(|edge| edge.relation != SemanticRelation::RouteMapsTo).cloned().collect();
    assert!(!retained.admits_semantic_projection(&incomplete, true));
    package.revision = 3;
    package.descriptors.iter_mut().find(|descriptor| descriptor.name == RouteTargetRole::LazyComponent.slot()).unwrap().revision = 3;
    package.rules.retain(|rule| rule.descriptor != RouteTargetRole::LazyComponent.slot());
    let retired = production(Some(std::sync::Arc::new(compile(package))));
    assert_eq!(target_edges(&retired), 0);
    assert!(unrelated(&retired));
    let refused = production(None);
    assert_eq!(target_edges(&refused), 0);
    assert!(unrelated(&refused));
    std::fs::write(witness, "revoked").unwrap();
    assert!(!retained.is_current(&selected.source_hash));
    let stale = production(Some(plan));
    assert_eq!(target_edges(&stale), 0);
    assert!(unrelated(&stale));
}
