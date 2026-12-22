use crate::ir::typescript_object_members::project_exported_object_members;
use crate::layers::meta::semantic::SemanticRelation;

#[test]
fn object_member_identity_is_declaration_scoped() {
    let edges = project_exported_object_members(
        "export const A = { X: '[F] Same' }; export const B = { X: '[F] Same' };",
        "actions.ts",
        None,
    );
    let names: Vec<_> = edges
        .iter()
        .map(|edge| edge.subject.name.as_str())
        .collect();
    assert_eq!(names, ["A.X", "B.X"]);
    assert!(
        edges
            .iter()
            .all(|edge| edge.subject.file.as_deref() == Some("actions.ts"))
    );
}

#[test]
fn non_exported_objects_and_non_identifier_members_do_not_publish_identity() {
    let edges = project_exported_object_members(
        "const A = { X: 'x' }; export const B = { ['X']: 'x', ok: 'y' };",
        "actions.ts",
        None,
    );
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].subject.name, "B.ok");
}

#[test]
fn shorthand_members_retain_their_exact_value_declaration_binding() {
    let edges = project_exported_object_members(
        "export const ACTION_1 = 'v1'; export const Actions = { ACTION_1 };",
        "actions.ts",
        None,
    );
    let reference = edges
        .iter()
        .find(|edge| edge.relation == SemanticRelation::ReferencesValue)
        .expect("shorthand member value binding");
    assert_eq!(reference.subject.name, "Actions.ACTION_1");
    assert_eq!(reference.object.name, "ACTION_1");
    assert_eq!(reference.object.file.as_deref(), Some("actions.ts"));
}

#[cfg(feature = "typescript")]
#[test]
fn retained_typescript_tree_preserves_exported_object_projection() {
    let source = "import { value as local } from './state'; export const Map = { slot: local };";
    let (_, tree) = crate::ir::invocation_evidence::collect_typescript_source_with_tree(source)
        .expect("TypeScript capture");
    let standalone = project_exported_object_members(source, "actions.ts", None);
    let retained = project_exported_object_members(source, "actions.ts", Some(&tree));
    assert!(standalone.iter().any(|edge| {
        edge.relation == SemanticRelation::ReferencesValue
            && edge.object.name == "value"
            && edge.object.file.as_deref() == Some("./state")
    }));
    assert_eq!(
        serde_json::to_value(retained).unwrap(),
        serde_json::to_value(standalone).unwrap()
    );
}
