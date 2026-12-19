use super::{APIS, expected, fixture, members};
use crate::compression::Fidelity;
use crate::layers::meta::semantic::{SemanticEdge, SemanticRelation};
use crate::mcp::semantic_compilation::compile::{CompilationRequest, compile_source_artifact};

#[test]
fn issue_192_angular_role_is_shared_by_constructor_injection_and_members() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    let core = format!("{APIS}\nexport declare function inject(token: unknown): unknown;");
    std::fs::write(p.join("node_modules/@angular/core/index.d.ts"), core).unwrap();
    std::fs::write(
        p.join("deps.ts"),
        "export class First {} export class Second {}",
    )
    .unwrap();
    let source = "import {Component,input,output,model,inject} from '@angular/core'; import {First,Second} from './deps'; @Component({standalone:true,imports:[OtherPanel]}) export class Panel {constructor(readonly dependency: First) {} dependencyField=inject(Second); title=input(''); requiredTitle=input.required<string>(); changed=output<string>(); selected=model(false);}";
    let source = format!(
        "{source}\n@Component({{selector: 'other-panel', standalone:true, providers:[{{provide: First,useValue: Second}}]}}) export class OtherPanel {{otherTitle=input('');}}"
    );
    let path = p.join("app.ts");
    std::fs::write(&path, &source).unwrap();
    let file = path.to_str().unwrap();
    // Work observations are thread-local. Enter through the production
    // compiler directly so the compilation runs on the observing thread.
    crate::work_observations_af_perf_002::reset();
    let artifact = compile_source_artifact(CompilationRequest {
        file_path: file,
        source: &source,
        fidelity: Fidelity::High,
        config: &crate::tests::test_config(),
        authorized_roots: &[p.to_path_buf()],
        typescript_project: None,
        focus: None,
        skip_set: None,
        path_alias: file,
        previous_version: 0,
        canonical_owner: file,
        #[cfg(feature = "csharp")]
        csharp_authority: None,
    })
    .unwrap();
    let work = crate::work_observations_af_perf_002::snapshot();
    assert_eq!(work.angular_role_native_checks, 1);
    assert_eq!(work.angular_role_evaluations, 2);
    let model_edges: Vec<_> = artifact
        .semantic_edges()
        .iter()
        .filter(|edge| edge.subject.name == "Panel" && edge.object.name == "selected")
        .filter(|edge| matches!(edge.relation, SemanticRelation::HasInput | SemanticRelation::HasOutput))
        .collect();
    let [input, output] = model_edges.as_slice() else {
        panic!("model must emit exactly one input and one output relationship");
    };
    assert_eq!(input.relation, SemanticRelation::HasInput);
    assert_eq!(output.relation, SemanticRelation::HasOutput);
    assert!(input.subject.canonical.is_some());
    assert!(input.object.canonical.is_some());
    assert_eq!(input.subject.canonical, output.subject.canonical);
    assert_eq!(input.object.canonical, output.object.canonical);
    assert_eq!(work.angular_class_decorator_selections, 2);
    assert_eq!(work.angular_standalone_eligibility_evaluations, 2);
    assert!(artifact.semantic_edges().iter().any(|edge| {
        edge.relation == SemanticRelation::ImportsModule
            && edge.subject.name == "Panel"
            && edge.object.name == "OtherPanel"
            && edge.object.canonical.is_some()
    }));
    assert_eq!(work.angular_embedded_dispatches, 1);
    assert_eq!(work.angular_provider_field_indexes, 1);
    assert_eq!(
        work.angular_member_fallback_parses, 0,
        "production member projection must reuse the retained TypeScript tree",
    );
    assert_eq!(
        work.angular_provider_fallback_parses, 0,
        "production provider projection must reuse the retained TypeScript tree",
    );
    assert!(
        work.angular_role_requests >= 6,
        "constructor, injection and member projections must share their class-role decision"
    );
    let is_provider = |edge: &SemanticEdge| {
        edge.relation == SemanticRelation::RegistersProvider
            && edge.subject.name == "OtherPanel"
            && edge.subject.canonical.is_some()
            && edge.object.name == "First"
            && edge.object.canonical.is_some()
    };
    let provider = artifact
        .semantic_edges()
        .iter()
        .find(|edge| is_provider(edge))
        .expect("the measured compilation must emit the exact provider registration");
    assert_eq!(members(&state, p), expected());
    let index = state.workspace_index_read();
    let other_edges = index.forward_edges_by_identity("angular", "Component", "OtherPanel");
    assert!(other_edges.iter().any(|edge| {
        is_provider(edge)
            && edge.subject.canonical == provider.subject.canonical
            && edge.object.canonical == provider.object.canonical
    }));
    assert!(other_edges.iter().any(|edge| {
        edge.relation == SemanticRelation::HasInput
            && edge.object.name == "otherTitle"
            && edge.object.canonical.is_some()
    }));
    let edges = index.forward_edges_by_identity("angular", "Component", "Panel");
    for token in ["First", "Second"] {
        assert!(
            edges
                .iter()
                .any(|edge| edge.relation == SemanticRelation::Injects
                    && edge.object.name == token
                    && edge.object.canonical.is_some()),
            "{token}"
        );
    }
}
