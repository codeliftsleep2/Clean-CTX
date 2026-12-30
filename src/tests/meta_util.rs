// src/tests/meta_util.rs
//
// Tests for the canonical trilingual class-source span contract (C-22).
// Covers: TS decorators, C# attributes, Java annotations, non-decorated
// fallback, edge cases.

use crate::compression::capture_pipeline::CapEntry;

#[test]
fn lexical_regions_match_legacy_scanner_at_every_byte_boundary() {
    let fixtures = [
        "const code = value; // line comment\nnext();",
        "before /* block\ncomment */ after",
        r#"const single = 'escaped \' quote'; const double = "value";"#,
        "const template = `before ${call({ nested: true })} after`;",
        r#"// comment
const mixed = `text ${"inner"}`; /* tail */"#,
    ];

    for source in fixtures {
        let regions = crate::meta_util::LexicalRegions::new(source);
        for pos in 0..=source.len() {
            assert_eq!(
                regions.contains(pos),
                crate::meta_util::is_inside_comment_or_string(source, pos),
                "lexical membership differs at byte {pos} in {source:?}"
            );
        }
    }
}

// ── find_class_source_start: TS decorators ────────────────────────

#[test]
fn ts_decorator_simple() {
    let source = "@Component()\nexport class Foo {}";
    // "class" starts at byte 13 (after "@Component()\n")
    let class_pos = source.find("class ").unwrap();
    let start = crate::meta_util::find_class_source_start(source, class_pos);
    assert_eq!(start, 0, "should find the '@' at byte 0");
}

#[test]
fn ts_decorator_with_args() {
    let source = "@NgModule({ imports: [] })\nexport class AppModule {}";
    let class_pos = source.find("class ").unwrap();
    let start = crate::meta_util::find_class_source_start(source, class_pos);
    assert_eq!(start, 0, "should find the '@' before NgModule");
}

#[test]
fn ts_stacked_decorators() {
    let source = "@Directive({ selector: '[appHighlight]' })\n@Injectable()\nexport class HighlightDirective {}";
    let class_pos = source.find("class ").unwrap();
    let start = crate::meta_util::find_class_source_start(source, class_pos);
    assert_eq!(start, 0, "should find the first '@' before Directive");
}

// ── find_class_source_start: C# attributes ────────────────────────

#[test]
fn csharp_attribute_simple() {
    let source = "[ApiController]\npublic class WeatherController {}";
    let class_pos = source.find("class ").unwrap();
    let start = crate::meta_util::find_class_source_start(source, class_pos);
    assert_eq!(
        start,
        source.find('[').unwrap(),
        "should find the '[' at the attribute start"
    );
}

#[test]
fn csharp_stacked_attributes() {
    let source =
        "[ApiController]\n[Route(\"api/[controller]\")]\npublic class WeatherController {}";
    let class_pos = source.find("class ").unwrap();
    let start = crate::meta_util::find_class_source_start(source, class_pos);
    assert_eq!(
        start,
        source.find('[').unwrap(),
        "should find the first '['"
    );
}

#[test]
fn csharp_attribute_with_modifier() {
    let source = "[Authorize]\npublic sealed class AdminController {}";
    let class_pos = source.find("class ").unwrap();
    let start = crate::meta_util::find_class_source_start(source, class_pos);
    assert_eq!(
        start,
        source.find('[').unwrap(),
        "should find the '[' before modifiers"
    );
}

// ── find_class_source_start: Java annotations ─────────────────────

#[test]
fn java_annotation_simple() {
    let source = "@RestController\npublic class UserController {}";
    let class_pos = source.find("class ").unwrap();
    let start = crate::meta_util::find_class_source_start(source, class_pos);
    assert_eq!(start, 0, "should find the '@' at byte 0");
}

#[test]
fn java_stacked_annotations() {
    let source = "@RestController\n@RequestMapping(\"/api/users\")\npublic class UserController {}";
    let class_pos = source.find("class ").unwrap();
    let start = crate::meta_util::find_class_source_start(source, class_pos);
    assert_eq!(start, 0, "should find the first '@'");
}

#[test]
fn java_annotation_with_modifiers() {
    let source = "@Override\npublic final class ConcreteStrategy {}";
    let class_pos = source.find("class ").unwrap();
    let start = crate::meta_util::find_class_source_start(source, class_pos);
    assert_eq!(start, source.find('@').unwrap(), "should find the '@'");
}

// ── find_class_source_start: non-decorated fallback ────────────────

#[test]
fn no_decorator_returns_class_pos() {
    let source = "export class Foo {}";
    let class_pos = source.find("class ").unwrap();
    let start = crate::meta_util::find_class_source_start(source, class_pos);
    assert_eq!(
        start, class_pos,
        "non-decorated class returns class_pos unchanged"
    );
}

#[test]
fn no_decorator_with_modifiers() {
    let source = "public abstract class Foo {}";
    let class_pos = source.find("class ").unwrap();
    let start = crate::meta_util::find_class_source_start(source, class_pos);
    assert_eq!(
        start, class_pos,
        "modifier-only class returns class_pos unchanged"
    );
}

// ── class_source_from_capture: full contract ──────────────────────

fn make_cap(name: &str, raw_text: &str, start_byte: usize) -> CapEntry {
    CapEntry {
        name: name.to_string(),
        text: String::new(), // not used by class_source_from_capture
        raw_text: raw_text.to_string(),
        start_byte,
        // Faithful span: raw_text is the captured node located at start_byte.
        end_byte: start_byte + raw_text.len(),
    }
}

#[test]
fn class_source_from_capture_ts_decorated() {
    let source = "@Component({ selector: 'app-x' })\nexport class X {}";
    let raw_text = "class X {}";
    let start_byte = source.find(raw_text).expect("raw_text must be in source");
    let cap = make_cap("class.root", raw_text, start_byte);
    let result = crate::meta_util::class_source_from_capture(source, &cap);
    assert!(
        result.contains("@Component"),
        "must include the decorator, got: {:?}",
        result
    );
    assert!(
        result.contains("class X {}"),
        "must include the class body, got: {:?}",
        result
    );
}

#[test]
fn class_source_from_capture_csharp_attributed() {
    let source = "[ApiController]\npublic class WeatherController {}";
    let raw_text = "class WeatherController {}";
    let start_byte = source.find(raw_text).expect("raw_text must be in source");
    let cap = make_cap("class.root", raw_text, start_byte);
    let result = crate::meta_util::class_source_from_capture(source, &cap);
    assert!(
        result.contains("[ApiController]"),
        "must include the attribute, got: {:?}",
        result
    );
    assert!(
        result.contains("class WeatherController {}"),
        "must include the class body, got: {:?}",
        result
    );
}

#[test]
fn class_source_from_capture_java_annotated() {
    let source = "@RestController\npublic class UserController {}";
    let raw_text = "class UserController {}";
    let start_byte = source.find(raw_text).expect("raw_text must be in source");
    let cap = make_cap("class.root", raw_text, start_byte);
    let result = crate::meta_util::class_source_from_capture(source, &cap);
    assert!(
        result.contains("@RestController"),
        "must include the annotation, got: {:?}",
        result
    );
    assert!(
        result.contains("class UserController {}"),
        "must include the class body, got: {:?}",
        result
    );
}

#[test]
fn class_source_from_capture_non_decorated() {
    let source = "export class Foo {}";
    let cap = make_cap("class.root", "class Foo {}", 7);
    let result = crate::meta_util::class_source_from_capture(source, &cap);
    assert_eq!(
        result, "class Foo {}",
        "non-decorated class returns raw_text as-is"
    );
}

#[test]
fn class_source_from_capture_empty_source() {
    let source = "";
    let cap = make_cap("class.root", "", 0);
    let result = crate::meta_util::class_source_from_capture(source, &cap);
    assert_eq!(result, "", "empty source returns empty slice");
}

// ── C-22 identity regression: class_source_from_capture round-trip ─

#[test]
fn class_source_from_capture_c22_identity() {
    // The capture text must be reconstructible from the source+CapEntry.
    // This is the C-22 invariant: class_source_from_capture must return
    // exactly the source text that the meta-layer extractors need.
    let source =
        "@Injectable({ providedIn: 'root' })\nexport class UserService {\n  constructor() {}\n}";
    let raw_text = "class UserService {\n  constructor() {}\n}";
    let start_byte = source.find(raw_text).unwrap();
    let cap = make_cap("class.root", raw_text, start_byte);
    let result = crate::meta_util::class_source_from_capture(source, &cap);

    // The result should start with the decorator and contain the class.
    let expected_start = source.find("@Injectable").unwrap();
    let expected_end = start_byte + raw_text.len();
    let expected = &source[expected_start..expected_end];
    assert_eq!(
        result, expected,
        "C-22 identity broken: class_source_from_capture must reconstruct the exact span"
    );
}

// ── extract_decl_name: TypeScript declaration targets ────────────

#[test]
fn extract_decl_name_prefers_typed_field_target() {
    assert_eq!(
        crate::meta_util::extract_decl_name("confirmForm: UntypedFormGroup =").as_deref(),
        Some("confirmForm")
    );
    assert_eq!(
        crate::meta_util::extract_decl_name("field: AnyType =").as_deref(),
        Some("field")
    );
}

#[test]
fn extract_decl_name_supports_typed_locals_and_field_modifiers() {
    for declaration in [
        "const control: FormControl =",
        "let control: FormControl =",
        "var control: FormControl =",
        "private readonly form: FormGroup =",
        "form!: FormGroup =",
    ] {
        let expected = if declaration.contains("control") {
            "control"
        } else {
            "form"
        };
        assert_eq!(
            crate::meta_util::extract_decl_name(declaration).as_deref(),
            Some(expected),
            "declaration: {declaration}"
        );
    }
}

#[test]
fn extract_decl_name_ignores_generic_and_union_annotation_tokens() {
    assert_eq!(
        crate::meta_util::extract_decl_name("items: FormArray<FormControl<string>> =").as_deref(),
        Some("items")
    );
    assert_eq!(
        crate::meta_util::extract_decl_name("value: Foo | null =").as_deref(),
        Some("value")
    );
}

#[test]
fn extract_decl_name_preserves_assignment_property_and_optional_behavior() {
    for (before, expected) in [
        ("foo =", Some("foo")),
        ("this.foo =", Some("foo")),
        ("foo:", Some("foo")),
        ("foo?", Some("foo")),
        ("this.foo?", Some("foo")),
        ("{", None),
    ] {
        assert_eq!(
            crate::meta_util::extract_decl_name(before).as_deref(),
            expected,
            "input: {before}"
        );
    }
}

#[test]
fn issue_192_written_object_members_retain_complete_values_and_order() {
    use crate::meta_util::visit_written_object_members;

    let source = r#"{ "colon:key": choose ? {a: 1} : {b: 2}, shorthand, missing: }"#;
    let mut properties = Vec::new();
    visit_written_object_members(source, |position, key, value| {
        properties.push((position, key, value));
    }).unwrap();
    assert_eq!(properties, [
        (0, r#""colon:key""#, Some("choose ? {a: 1} : {b: 2}")),
        (1, "shorthand", None),
        (2, "missing", None),
    ]);
    assert!(visit_written_object_members("{ key: value, ...other }", |_, _, _| {}).is_none());
    assert!(visit_written_object_members("{ key: value, [name]: other }", |_, _, _| {}).is_none());
}
