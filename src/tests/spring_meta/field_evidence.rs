use super::*;
use crate::compression::Fidelity;
use crate::compression::capture_pipeline::run_core_capture_pipeline_with_tree;

#[test]
fn issue_192_spring_written_fields_preserve_parser_ownership_and_independent_roles() {
    let source = r#"
        class Outer {
            @Autowired Map<String, Service> left, right;
            @Autowired @Autowired @Autowired @Value("x") String repeated;
            @foreign.Autowired Service foreign;
            @org.springframework.beans.factory.annotation.Autowired Service qualified;
            void run() { @Autowired Service local; }
            class Nested { @Autowired Service nested; }
        }
        enum Mode {
            DEFAULT;
            @Autowired Service enumService;
        }
    "#;
    let language = crate::compression::language::safe_java_language().unwrap();
    let (captures, tree) = run_core_capture_pipeline_with_tree(
        language, crate::queries::JAVA_QUERY, source, Fidelity::High,
        |_, raw, _| Some(raw.to_owned()),
    ).unwrap();
    let mut fields = Vec::new();
    let syntax = crate::ir::java_field_evidence::collect(&tree, &captures, false);
    visit_captured_fields(source, &syntax.fields, |field| fields.push(field));
    let expected = [
        (AnnotationKind::Autowired, "Outer", "left", "Map<String, Service>"),
        (AnnotationKind::Autowired, "Outer", "right", "Map<String, Service>"),
        (AnnotationKind::Value, "Outer", "repeated", "String"),
        (AnnotationKind::Autowired, "Outer", "qualified", "Service"),
        (AnnotationKind::Autowired, "Nested", "nested", "Service"),
        (AnnotationKind::Autowired, "Mode", "enumService", "Service"),
    ];
    assert!(fields.iter().map(|field| {
        (field.recipe.role, field.owner, field.name, field.type_name)
    }).eq(expected));
    assert_eq!(fields[0].annotation_span, fields[1].annotation_span);
    assert_ne!(fields[0].declarator_span, fields[1].declarator_span);
    assert_eq!(&source[fields[2].annotation_span.clone()], "@Value(\"x\")");
    assert!(source[fields[4].owner_span.clone()].starts_with("class Nested"));
    let nested = &source[fields[4].owner_span.clone()];
    assert_eq!(compare_field_operands(&written_field_baseline(nested), &fields[4..5]), (true, true));
    fields[4].recipe.projection = None;
    assert_eq!(compare_field_operands(&written_field_baseline(nested), &fields[4..5]), (false, true));
    let outer = &source[fields[0].owner_span.clone()];
    assert!(!compare_field_operands(&written_field_baseline(outer), &fields[..4]).0);
}
