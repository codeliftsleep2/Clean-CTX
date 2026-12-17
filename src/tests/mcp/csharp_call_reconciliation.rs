use crate::compression::Fidelity;
use crate::mcp::McpState;
use crate::workspace::index::SemanticFidelity;

const TARGET_IDENTITY: &str = "Target::Save()->void";
const CALLER_IDENTITY: &str = "Caller::Run(Target)->void";

fn state() -> McpState {
    McpState::new(crate::tests::test_config())
}

#[cfg(all(feature = "angular", feature = "dotnet"))]
#[test]
fn issue_192_reconciled_http_facts_follow_canonical_owner_replacement() {
    let workspace = tempfile::tempdir().unwrap();
    let fixture =
        crate::dotnet_meta::semantic::aspnet_http::tests::compile_orders(workspace.path());
    let owner = fixture.canonical_owner();
    let revision = fixture.source_hash();
    let state = state();
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter("clean_ctx::semantic_http=trace")
        .with_writer(std::io::sink)
        .finish();
    tracing::subscriber::with_default(subscriber, || publish(&state, std::path::Path::new(owner)));
    let generation = state.csharp_authority_generation();
    assert_eq!(
        state
            .csharp_call_authority
            .with_current_generation(generation, || 7),
        Some(7)
    );
    let published = state
        .workspace_index_read()
        .resolved_http_endpoints(owner, revision)
        .unwrap();
    assert!(
        published
            .facts
            .iter()
            .filter_map(|fact| fact.embedded())
            .any(|fact| fact.action.name == "Read")
    );
    assert!(
        published.facts.iter().any(|fact| {
            fact.embedded().is_none() && fact.occurrence().action.name == "Extended"
        })
    );
    let mut index = state.workspace_index_lock();
    index.replace_semantic_projection(
        owner,
        Vec::new(),
        SemanticFidelity::High,
        "replacement".into(),
    );
    assert!(index.resolved_http_endpoints(owner, revision).is_none());
    index.record_resolved_http_endpoints(owner, revision, Vec::new());
    assert!(
        index
            .resolved_http_endpoints(owner, "replacement")
            .is_none()
    );
    index.record_resolved_http_endpoints(owner, "replacement", Vec::new());
    assert!(
        index
            .resolved_http_endpoints(owner, "replacement")
            .unwrap()
            .facts
            .is_empty()
    );
    drop(index);
    state.mark_csharp_authority_dirty();
    assert_eq!(
        state
            .csharp_call_authority
            .with_current_generation(generation, || 7),
        None
    );
}

#[test]
fn issue_192_csharp_partition_observations_are_reused_only_within_one_lookup() {
    use super::CSharpPartitionLookup;

    let workspace = tempfile::tempdir().unwrap();
    let project = workspace.path();
    let sources = project.join("src");
    std::fs::create_dir(&sources).unwrap();
    std::fs::write(project.join("App.csproj"), "<Project />").unwrap();
    let first = sources.join("First.cs");
    let second = sources.join("Second.cs");
    let state = state();
    let mut lookup = CSharpPartitionLookup::default();
    assert_eq!(
        lookup.partition(&state, first.to_str().unwrap()),
        project.to_str().unwrap()
    );
    std::fs::write(project.join("Other.csproj"), "<Project />").unwrap();
    assert_eq!(
        lookup.partition(&state, second.to_str().unwrap()),
        project.to_str().unwrap()
    );
    assert_eq!(
        CSharpPartitionLookup::default().partition(&state, second.to_str().unwrap()),
        sources.to_str().unwrap(),
    );
}

#[cfg(feature = "angular")]
#[test]
fn issue_192_evaluated_project_coverage_detects_new_csharp_sources() {
    use crate::mcp::tool_handlers::hydration::csharp_project_membership_is_current;

    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("Orders.cs");
    std::fs::write(&source, "class Orders {}").unwrap();
    let state = state();
    let expected = [state.semantic_owner_path(source.to_str().unwrap())].into();
    assert!(csharp_project_membership_is_current(
        &state,
        root.path(),
        &expected
    ));
    std::fs::write(root.path().join("Client.ts"), "export {};\n").unwrap();
    assert!(csharp_project_membership_is_current(
        &state,
        root.path(),
        &expected
    ));
    std::fs::write(root.path().join("NewEndpoint.cs"), "class NewEndpoint {}").unwrap();
    assert!(!csharp_project_membership_is_current(
        &state,
        root.path(),
        &expected
    ));
}

fn publish(state: &McpState, file: &std::path::Path) {
    let file = file.to_string_lossy();
    state.invalidate_source_cache(&file);
    let (_, edges, _, hash) =
        crate::mcp::tool_helpers::compile_file_ir_candidate(&file, Fidelity::High, state, None)
            .expect("candidate compilation")
            .into_parts();
    let canonical = state.semantic_owner_path(&file);
    state.workspace_index_lock().replace_semantic_projection(
        &canonical,
        edges,
        SemanticFidelity::High,
        hash,
    );
    state
        .mark_csharp_call_authority_dirty_for_file(&canonical)
        .expect("C# reconciliation");
    state
        .prepare_exact_csharp_calls()
        .expect("exact-call preparation");
}

fn callers(state: &McpState) -> Vec<String> {
    state
        .workspace_index_read()
        .reverse_edges_by_identity("csharp", "Method", TARGET_IDENTITY)
        .into_iter()
        .map(|edge| edge.subject.name.clone())
        .collect()
}

fn fixture() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let caller = root.path().join("Caller.cs");
    let target = root.path().join("Target.cs");
    std::fs::write(
        &caller,
        "class Caller { void Run(Target target) { target.Save(); } }",
    )
    .unwrap();
    std::fs::write(&target, "class Target { public void Save() {} }").unwrap();
    (root, caller, target)
}

#[test]
fn cross_file_exact_call_is_file_order_independent() {
    let (_root, caller, target) = fixture();
    let caller_first = state();
    publish(&caller_first, &caller);
    assert!(callers(&caller_first).is_empty());
    publish(&caller_first, &target);
    assert_eq!(callers(&caller_first), [CALLER_IDENTITY]);
    caller_first.prepare_exact_csharp_calls().unwrap();
    assert_eq!(
        callers(&caller_first),
        [CALLER_IDENTITY],
        "a warm repeat must preserve the cold exact result"
    );

    let target_first = state();
    publish(&target_first, &target);
    publish(&target_first, &caller);
    assert_eq!(callers(&target_first), [CALLER_IDENTITY]);
}

#[test]
fn removal_and_signature_change_revoke_exact_calls() {
    let (_root, caller, target) = fixture();
    let state = state();
    publish(&state, &caller);
    publish(&state, &target);
    assert_eq!(callers(&state), [CALLER_IDENTITY]);

    let canonical_target = state.semantic_owner_path(&target.to_string_lossy());
    state.workspace_index_lock().remove_file(&canonical_target);
    state
        .mark_csharp_call_authority_dirty_for_file(&canonical_target)
        .unwrap();
    state.prepare_exact_csharp_calls().unwrap();
    assert!(callers(&state).is_empty());

    std::fs::write(
        &target,
        "class Target { public void Save(string value) {} }",
    )
    .unwrap();
    publish(&state, &target);
    assert!(callers(&state).is_empty());
}

#[test]
fn newly_introduced_ambiguity_revokes_and_removal_reestablishes() {
    let (root, caller, target) = fixture();
    let duplicate = root.path().join("Duplicate.cs");
    std::fs::write(&duplicate, "class Target { public void Save() {} }").unwrap();
    let state = state();
    publish(&state, &caller);
    publish(&state, &target);
    assert_eq!(callers(&state), [CALLER_IDENTITY]);

    publish(&state, &duplicate);
    assert!(
        callers(&state).is_empty(),
        "two declaration authorities must revoke the formerly exact edge"
    );

    let canonical_duplicate = state.semantic_owner_path(&duplicate.to_string_lossy());
    state
        .workspace_index_lock()
        .remove_file(&canonical_duplicate);
    state
        .mark_csharp_call_authority_dirty_for_file(&canonical_duplicate)
        .unwrap();
    state.prepare_exact_csharp_calls().unwrap();
    assert_eq!(callers(&state), [CALLER_IDENTITY]);
}
