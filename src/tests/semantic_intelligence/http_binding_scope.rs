use super::*;
use crate::workspace::scope::WorkspaceScope;

#[test]
fn semantic_http_shadow_binding_is_exact_scoped_and_unique() {
    let workspace = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let root = workspace.path();
    let project = root.join("server");
    std::fs::create_dir(&project).unwrap();
    let scope = WorkspaceScope::new(root.to_str(), &[]).unwrap();
    let consumer = CanonicalInvocation {
        source: root.join("client.ts"),
        source_hash: "client-revision".into(),
        start: 10,
        end: 25,
    };
    let binding = || Binding {
        consumer: consumer.clone(),
        destination: CanonicalDeclaration {
            source: project.join("Api.cs"),
            source_hash: "server-revision".into(),
            start: 30,
            end: 55,
            name: "Handle".into(),
            kind: "method_declaration".into(),
        },
        project: project.clone(),
        service: "orders".into(),
        domain_revision: 3,
    };
    let pinned = Bindings::admit(vec![binding()], &scope).unwrap();
    assert_eq!(
        pinned.get(&consumer, 3).unwrap().binding.destination,
        binding().destination
    );
    let mut edited = consumer.clone();
    edited.source_hash.push_str("-edited");
    assert!(pinned.get(&edited, 3).is_none());
    assert!(pinned.get(&consumer, 4).is_none());
    assert!(Bindings::admit(vec![binding(), binding()], &scope).is_none());

    let mut outside = binding();
    outside.destination.source = other.path().join("Api.cs");
    assert!(Bindings::admit(vec![outside], &scope).is_none());
    let mut foreign_project = binding();
    foreign_project.destination.source = root.join("DifferentProject.cs");
    assert!(Bindings::admit(vec![foreign_project], &scope).is_none());
}
