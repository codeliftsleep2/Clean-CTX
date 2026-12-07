use super::*;
use OmissionReason::*;
use Relevance::*;

fn classify(body: &str, predicate: Predicate<'_>) -> Vec<(OmissionReason, Relevance)> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&crate::compression::language::safe_typescript_language().unwrap())
        .unwrap();
    let source = format!("const entry = {{{body}}};");
    let tree = parser.parse(&source, None).unwrap();
    assert!(!tree.root_node().has_error(), "{body}");
    let (_, omissions) = extract_for(tree.root_node(), &source, Some(predicate), || true);
    omissions
        .into_iter()
        .map(|omission| (omission.reason, omission.relevance.unwrap()))
        .collect()
}

#[test]
fn resolver_predicate_classifies_forward_container_causes() {
    for (body, expected) in [
        (
            "enabled, run() {}",
            vec![(UnsupportedRouteMembers, Irrelevant)],
        ),
        ("...defaults", vec![(UnsupportedRouteMembers, Potential)]),
        ("[field]: value", vec![(UnsupportedRouteMembers, Potential)]),
        (
            "path:'other', [field]: value",
            vec![(UnsupportedRouteMembers, Potential)],
        ),
        (
            "path:'users', enabled, resolve:{user:U}",
            vec![(UnsupportedRouteMembers, Direct)],
        ),
        (
            "path:'users', resolve:build()",
            vec![(NonLiteralResolve, Direct)],
        ),
        (
            "path:'other', resolve:build()",
            vec![(NonLiteralResolve, Irrelevant)],
        ),
        (
            "path:'users', resolve:{user}",
            vec![
                (UnsupportedResolveMembers, Direct),
                (UnsupportedRouteMembers, Irrelevant),
            ],
        ),
        (
            "path:'other', resolve:{[key]: U}",
            vec![
                (UnsupportedResolveMembers, Irrelevant),
                (UnsupportedRouteMembers, Potential),
            ],
        ),
        (
            "path:'other', path:'users', resolve:{user:U}",
            vec![(DuplicatePath, Direct)],
        ),
        (
            "path:'other', path:fromConfig, resolve:{user:U}",
            vec![(DuplicatePath, Potential)],
        ),
    ] {
        assert_eq!(
            classify(body, Predicate::RouteLiteral("users")),
            expected,
            "{body}"
        );
    }
}

#[test]
fn resolver_predicate_classifies_exact_reverse_references() {
    for (body, expected) in [
        (
            "enabled, run() {}",
            vec![(UnsupportedRouteMembers, Irrelevant)],
        ),
        ("...defaults", vec![(UnsupportedRouteMembers, Potential)]),
        (
            "path:'other', resolve:{[key]: ns.U}",
            vec![
                (UnsupportedResolveMembers, Direct),
                (UnsupportedRouteMembers, Potential),
            ],
        ),
        (
            "path:'other', resolve:{[key]: U}",
            vec![
                (UnsupportedResolveMembers, Irrelevant),
                (UnsupportedRouteMembers, Potential),
            ],
        ),
        (
            "path:'other', resolve:build()",
            vec![(NonLiteralResolve, Potential)],
        ),
        (
            "path:'other', resolve:{user:U}, resolve:{user:build()}",
            vec![(DuplicateResolve, Potential)],
        ),
        (
            "path:'other', resolve:{user:U, 'user':V, ok:ns.U}",
            vec![(DuplicateMappingKey, Irrelevant)],
        ),
        (
            "path:'other', resolve:{user:U, 'user':ns.U}",
            vec![(DuplicateMappingKey, Direct)],
        ),
        (
            "path:fromConfig, resolve:{user:ns.U}",
            vec![(UnsupportedPath, Potential)],
        ),
    ] {
        assert_eq!(
            classify(body, Predicate::WrittenReference("ns.U")),
            expected,
            "{body}"
        );
    }
}
