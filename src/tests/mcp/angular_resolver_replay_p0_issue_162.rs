//! Deterministic admission-work regressions and one fixed direct-authority measurement.
use crate::angular_meta::route_resolvers::{project, replay_metrics};
use crate::ir::typescript_resolution::TypeScriptAuthority;
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};
use std::time::Instant;
const SOURCE: &str = "import type {Routes} from '@angular/router';function A(){return true;}function B(){return false;}export const routes:Routes=[{path:'same',resolve:{first:A,second:B,again:A}},{path:'same',resolve:{first:A}},{path:'',resolve:{second:B}}];";
fn fixture() -> (tempfile::TempDir, TypeScriptAuthority, Vec<SemanticEdge>) {
    let root = tempfile::tempdir().unwrap();
    let p = root.path();
    let package = p.join("node_modules/@angular/router");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(p.join("tsconfig.json"),r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler","noLib":true,"types":[]},"include":["*.ts"]}"#).unwrap();
    std::fs::write(
        package.join("package.json"),
        r#"{"name":"@angular/router","version":"20.0.0","types":"index.d.ts"}"#,
    )
    .unwrap();
    std::fs::write(
        package.join("index.d.ts"),
        "export interface Route {path?:string;resolve?:unknown;}export type Routes=Route[];",
    )
    .unwrap();
    let file = p.join("routes.ts");
    std::fs::write(&file, SOURCE).unwrap();
    let a = TypeScriptAuthority::capture_with_declaration_fields(
        &file,
        SOURCE,
        &[p.to_path_buf()],
        None,
        crate::angular_meta::module_metadata::declaration_fields(),
    );
    assert!(a.capture_current, "fixture capture: {:?}", a.disposition);
    assert_eq!(a.resolve_mappings.len(), 5);
    let edges = project(&a);
    assert_eq!(
        edges.len(),
        4,
        "fixture must prove nonempty exact membership"
    );
    (root, a, edges)
}
#[test]
fn issue_162_replay_p0_unrelated_admission_has_zero_resolver_projections() {
    let (_root, a, _edges) = fixture();
    for relation in [SemanticRelation::Defines, SemanticRelation::ResolvedBy] {
        let edge = SemanticEdge {
            subject: EntityRef::new("angular", "Route", "legacy"),
            object: EntityRef::new("angular", "Resolver", "legacy"),
            relation,
            layer: "angular",
            call_evidence: None,
        };
        replay_metrics::reset();
        crate::work_observations_af_perf_002::reset();
        assert!(a.admits_relation_evidence(&[edge]));
        assert_eq!(
            replay_metrics::counts(),
            (0, 0),
            "noncanonical compatibility must not trigger canonical resolver projection"
        );
        assert_eq!(crate::work_observations_af_perf_002::snapshot().typescript_mapping_index_builds, 0);
    }
    replay_metrics::reset();
    assert!(a.admits_relation_evidence(&[]));
    assert_eq!(replay_metrics::counts(), (0, 0));
}
#[test]
fn issue_162_replay_p0_canonical_batch_projects_once_independent_of_edge_count() {
    let (_root, a, edges) = fixture();
    for n in [1, 2, 4, 8, 16] {
        let batch = edges.iter().cycle().take(n).cloned().collect::<Vec<_>>();
        replay_metrics::reset();
        assert!(a.admits_relation_evidence(&batch));
        let (projects, mappings) = replay_metrics::counts();
        eprintln!("P0_WORK edges={n} projections={projects} mapping_replays={mappings}");
        assert_eq!(
            projects, 1,
            "architecture defect: projection must be call-local, not per edge"
        );
    }
}
#[test]
fn issue_162_replay_p0_projection_does_not_repeat_mapping_proof() {
    let (_root, a, _edges) = fixture();
    crate::work_observations_af_perf_002::reset();
    assert!(a.resolve_mapping_at(a.resolve_mappings[0].pair).is_some());
    let work = crate::work_observations_af_perf_002::snapshot();
    assert_eq!(work.typescript_demanded_selection_scans, 1);
    assert_eq!(work.typescript_demanded_selection_visits, a.demanded_occurrences.len());
    replay_metrics::reset();
    crate::work_observations_af_perf_002::reset();
    assert_eq!(project(&a).len(), 4);
    let work = crate::work_observations_af_perf_002::snapshot();
    assert_eq!(work.typescript_mapping_index_builds, 1);
    assert_eq!(work.typescript_mapping_index_visits, a.resolve_mappings.len());
    assert_eq!(
        replay_metrics::counts(),
        (1, 5),
        "each of the five exact mappings is replayed once; demanded reference must not replay again"
    );
}

#[test]
fn issue_192_native_mapping_demands_qualify_selected_fields_independently() {
    use crate::ir::typescript_resolution::{CaptureDemands, declaration_facets::MappingReplay};
    use crate::angular_meta::route_resolvers::project_with_plan;
    use crate::semantic_intelligence::catalog::{Atom, Condition, Package, Plan};
    use std::num::NonZeroUsize;
    let (root, _, _) = fixture();
    let file = root.path().join("routes.ts");
    let source = SOURCE.replace("resolve:", "lookup:")
        .replacen("path:'same',lookup:", "path:'same',canActivate:[A],lookup:", 1);
    std::fs::write(&file, &source).unwrap();
    let fields = ["path", "resolve", "lookup"];
    let capture = |mapping_fields: &[&str]| TypeScriptAuthority::capture_with_projection_demands(
        &file, &source, &[root.path().into()], None,
        CaptureDemands { fields: &fields, call_apis: &[], mapping_fields, arrow_fields: &[] }, None,
    );
    let ordinary = capture(&["resolve"]);
    let selected = capture(&["lookup"]);
    assert!(ordinary.capture_current && selected.capture_current);
    assert!(ordinary.resolve_mappings.is_empty());
    assert_eq!(selected.resolve_mappings.len(), 5);
    assert!(!ordinary.preserves_acquisition_of(&selected));
    assert!(!selected.preserves_acquisition_of(&ordinary));
    let expanded = ordinary.recapture_with_projection_fields(
        &source, &[root.path().into()], None, (&[], &["lookup"], &[]), None,
    ).unwrap();
    let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
    assert!(expanded.preserves_acquisition_of(&ordinary));
    assert!(expanded.covers_mapping_acquisition(generation, &["resolve", "lookup"]));
    assert_eq!(expanded.resolve_mappings, selected.resolve_mappings);
    assert!(crate::semantic_intelligence::catalog::shadow::compatible_extension(&ordinary, &expanded));
    assert!(expanded.recapture_with_projection_fields(
        &source, &[root.path().into()], None, (&[], &["lookup"], &[]), None,
    ).is_none());
    let replay = MappingReplay::new(&selected).unwrap();
    for mapping in &selected.resolve_mappings {
        assert!(selected.resolve_mapping_at(mapping.pair).is_some());
        assert!(replay.by_value("lookup", mapping.owner, mapping.object, mapping.value, &mapping.name).is_some());
        assert!(replay.by_value("resolve", mapping.owner, mapping.object, mapping.value, &mapping.name).is_none());
    }
    assert!(project(&selected).is_empty(), "native shape evidence cannot assign a framework relation");
    let compile = |package: Package| Plan::compile(
        [package], NonZeroUsize::new(2).unwrap(), NonZeroUsize::new(2).unwrap(),
        |claim| Some(claim.to_owned()),
    ).unwrap();
    let mut successor = crate::angular_meta::route_resolvers::reference_package();
    successor.revision = 2;
    successor.descriptors[0].revision = 2;
    successor.rules[0].descriptor_revision = 2;
    successor.rules[0].claim = "lookup".into();
    successor.rules[0].recognition[0].push(Condition {
        atom: Atom::ExactVersion("20.0.0".into()), negated: false,
    });
    let mut foreign = successor.clone();
    foreign.rules[0].native_package = "foreign-router".into();
    assert!(Plan::compile([foreign], NonZeroUsize::MIN, NonZeroUsize::new(2).unwrap(),
        |claim| Some(claim.to_owned())).is_err());
    let plan = compile(successor.clone());
    let result = project_with_plan(&selected, &plan);
    assert_eq!(result.edges.len(), 4);
    assert_eq!(result.registrations.records.len(), 5);
    assert!(project_with_plan(&ordinary, &plan).edges.is_empty());

    let mut wrong_version = successor.clone();
    wrong_version.rules[0].recognition[0][0].atom = Atom::ExactVersion("19.0.0".into());
    assert!(project_with_plan(&selected, &compile(wrong_version)).edges.is_empty());
    let mut competing = successor.clone();
    let mut other = competing.rules[0].clone();
    other.id = "competing-field".into();
    other.claim = "resolve".into();
    competing.rules.push(other);
    assert!(project_with_plan(&selected, &compile(competing)).edges.is_empty());
    successor.rules.clear();
    let removed = compile(successor);
    assert!(project_with_plan(&selected, &removed).edges.is_empty());
    assert_eq!(project_with_plan(&selected, &plan).edges.len(), 4);

    use crate::angular_meta::class_role_authority::{InstalledRolePlan, InstalledRouteProjection};
    use crate::mcp::semantic_compilation::compile::{CompilationRequest, compile_source_artifact_in_operation};
    let owner = file.to_str().unwrap();
    let scope = crate::workspace::scope::WorkspaceScope::new(root.path().to_str().unwrap(), &[]).unwrap();
    let ticket = root.path().join("resolver-activation");
    std::fs::write(&ticket, "current").unwrap();
    let dependency = crate::layers::meta::semantic::SemanticDependency::current(ticket.to_str().unwrap().into());
    let plan = std::sync::Arc::new(plan);
    let initial_owner_plan = |plan: Option<std::sync::Arc<Plan<String>>>| InstalledRolePlan {
        plan: None, class_enrolled: false, member_plan: None, scope: scope.clone(),
        dependencies: Vec::new(), member_dependencies: Vec::new(),
        written_shapes: None,
        routes: Some(InstalledRouteProjection {
            owner: owner.to_owned(), plan, guards_enrolled: false, resolvers_enrolled: true,
            components_enrolled: false, children_enrolled: false, providers_enrolled: false,
            dependencies: vec![dependency.clone()],
        }),
    };
    let production = |request_owner: &str, plan: &InstalledRolePlan| compile_source_artifact_in_operation(
        CompilationRequest {
            file_path: request_owner, source: &source, fidelity: crate::compression::Fidelity::High,
            config: &crate::tests::test_config(), authorized_roots: &[root.path().into()],
            typescript_project: None, focus: None, skip_set: None, path_alias: request_owner,
            previous_version: 0, canonical_owner: request_owner,
            #[cfg(feature = "csharp")]
            csharp_authority: None,
        }, None,
        |owner| plan.for_owner(owner),
        #[cfg(feature = "csharp")]
        |_| None,
    ).unwrap();
    let resolver_count = |artifact: &crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact| {
        artifact.semantic_edges().iter().filter(|edge| edge.relation == SemanticRelation::ResolvedBy).count()
    };
    let unrelated_guard = |artifact: &crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact| {
        artifact.semantic_edges().iter().any(|edge| edge.relation == SemanticRelation::GuardedBy && edge.object.name == "A")
    };
    let pinned = initial_owner_plan(Some(plan));
    let mut installed = production(owner, &pinned);
    assert_eq!(resolver_count(&installed), 4);
    assert!(unrelated_guard(&installed));
    assert!(installed.typescript_authority().covers_mapping_acquisition(generation, &["lookup"]));
    assert!(installed.semantic_dependencies().contains(&dependency));
    let retained = installed.take_retained_authority();
    assert!(retained.admits_semantic_projection(installed.semantic_edges(), true));
    let second = root.path().join("other-routes.ts");
    std::fs::write(&second, &source).unwrap();
    let second_owner = second.to_str().unwrap();
    let second_artifact = production(second_owner, &pinned);
    assert_eq!(resolver_count(&second_artifact), 4);
    assert_eq!(pinned.routes.as_ref().unwrap().owner, owner);
    assert!(unrelated_guard(&second_artifact));
    let foreign = tempfile::tempdir().unwrap();
    assert!(pinned.for_owner(foreign.path().join("routes.ts").to_str().unwrap()).is_none());
    let removed = production(owner, &initial_owner_plan(Some(std::sync::Arc::new(removed))));
    assert_eq!(resolver_count(&removed), 0);
    assert!(unrelated_guard(&removed));
    let refused = production(owner, &initial_owner_plan(None));
    assert_eq!(resolver_count(&refused), 0);
    assert!(unrelated_guard(&refused));
    std::fs::write(ticket, "revoked").unwrap();
    assert!(!retained.is_current(&selected.source_hash));
    let stale = production(owner, &pinned);
    assert_eq!(resolver_count(&stale), 0);
    assert!(unrelated_guard(&stale));
}
#[test]
fn issue_162_replay_p0_fixed_measurement() {
    let started = Instant::now();
    let (_root, a, edges) = fixture();
    let fixture_us = started.elapsed().as_micros();
    replay_metrics::reset();
    let started = Instant::now();
    assert!(a.admits_relation_evidence(&edges));
    let elapsed = started.elapsed().as_micros();
    let (projections, mappings) = replay_metrics::counts();
    eprintln!(
        "P0_FIXED fixture_bytes={} files=4 objects=3 mappings=5 edges=4 fixture_us={fixture_us} admission_us={elapsed} projections={projections} mapping_replays={mappings} witnesses={}",
        SOURCE.len(),
        a.witnesses.len()
    );
    // Timing is descriptive. Deterministic work-count tests establish the invariant.
}

#[test]
fn issue_162_replay_p0_independent_runtime_and_forged_refusal() {
    let (root, a, edges) = fixture();
    let edge = edges
        .iter()
        .find(|e| e.subject.name == "same" && e.object.name == "B")
        .unwrap();
    let mapping = &a.resolve_mappings[1];
    assert_eq!(a.resolve_mapping_at(mapping.pair).unwrap().1.name, "B");
    for mode in 0..8 {
        let mut b = a.clone();
        let mut candidate = edge.clone();
        match mode {
            0 => b
                .reference_sites
                .retain(|(s, e, _)| (*s, *e) != mapping.value),
            1 => b
                .demanded_occurrences
                .retain(|o| (o.start, o.end) != mapping.value),
            2 => b.resolve_mappings.clear(),
            3 => b.capture_current = false,
            4 => candidate.object.name = "forged".into(),
            5 => candidate.layer = "typescript",
            6 => candidate.subject.canonical = None,
            _ => {
                let mut borrowed = b.resolve_mappings[0].clone();
                borrowed.value = mapping.value;
                borrowed.source_hash = "crossed-hash".into();
                b.resolve_mappings.push(borrowed);
            }
        }
        assert!(
            !b.admits_relation_evidence(&[candidate]),
            "independent refusal {mode}"
        );
    }
    // Host::seed supplies immutable owner bytes; the outer caller compares
    // the current owner hash. Here mutate an actually consumed dependency.
    let dependency = root.path().join("node_modules/@angular/router/index.d.ts");
    let original = std::fs::read_to_string(&dependency).unwrap();
    std::fs::write(&dependency, format!("{original} // dependency changed")).unwrap();
    assert!(
        !a.admits_relation_evidence(&edges),
        "consumed dependency witness must refuse stale proof"
    );
}
