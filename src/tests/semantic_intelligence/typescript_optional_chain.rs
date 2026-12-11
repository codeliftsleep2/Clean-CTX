use super::optional_chain;
use std::collections::HashMap;

#[test]
fn semantic_native_coverage_optional_receiver_spine_respects_chain_boundaries() {
    let cases = [
        ("a?.b.c()", true),
        ("a?.[key].c()", true),
        ("a?.b().c()", true),
        ("a?.b!.c()", true),
        ("(a?.b).c()", false),
        ("wrap(a?.b())", false),
        ("a[b?.c()].d()", false),
        ("a.b?.()", true),
        ("a.b()", false),
    ];
    let source = cases.map(|(text, _)| text).join(";\n");
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&crate::compression::language::safe_typescript_language().unwrap())
        .unwrap();
    let tree = parser.parse(&source, None).unwrap();
    let root = tree.root_node();
    assert!(!root.has_error());
    let mut known = HashMap::new();
    for (statement, (written, expected)) in root.named_children(&mut root.walk()).zip(cases) {
        let call = statement.named_child(0).unwrap();
        assert_eq!(call.kind(), "call_expression");
        assert_eq!(call.utf8_text(source.as_bytes()).unwrap(), written);
        assert_eq!(optional_chain(call, &mut known), expected, "{written}");
        assert!(known.contains_key(&call.id()));
    }
    assert_eq!(root.named_child_count(), cases.len());
}
