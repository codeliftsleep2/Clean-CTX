use super::*;

#[test]
fn angular_decorator_queries_static_is_independent_written_evidence() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        format!(
            "{APIS}\nexport declare const ViewChild: any; export declare const ContentChild: any;"
        ),
    )
    .unwrap();
    let app = p.join("app.ts");
    std::fs::write(
        &app,
        r#"
import {Component, ViewChild, ContentChild} from '@angular/core';
export class Child {}
export class Token {}
const dynamic = true;
@Component({selector:'test-panel', template:''})
export class Panel {
  @ViewChild(Child, {static:true, read: Missing}) early!: unknown;
  @ContentChild('slot', {'static':false, descendants:true, read: Token}) late!: unknown;
  @ViewChild(Child, {static:dynamic, read:Token}) dynamic!: unknown;
  @ViewChild(Child, {static:false, static:true, read:Token}) competing!: unknown;
  @ViewChild(Child, {static:true, ...options}) spread!: unknown;
  @ViewChild(Child) omitted!: unknown;
}
"#,
    )
    .unwrap();
    query(
        &state,
        p,
        json!({"type":"entities_in_file","file_path":app,"fidelity":"high"}),
    );
    let result = query(
        &state,
        p,
        json!({
            "type":"forward_edges","domain":"angular","entity_type":"Component","name":"Panel"
        }),
    );
    let evidence = |name| {
        &result["edges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|edge| {
                edge["object"]["entity_type"] == "QueryField" && edge["object"]["name"] == name
            })
            .unwrap_or_else(|| panic!("{result}"))["evidence"]
    };
    for (name, value) in [("early", true), ("late", false)] {
        assert_eq!(evidence(name)["static"]["state"], "established");
        assert_eq!(evidence(name)["static"]["value"], value);
        assert!(evidence(name)["static"]["span"]["start_byte"].is_u64());
    }
    assert_eq!(evidence("early")["read_token"]["state"], "unresolved");
    assert_eq!(evidence("late")["descendants"]["value"], true);
    for (name, reason) in [
        ("dynamic", "static_value_unresolved"),
        ("competing", "duplicate_static"),
    ] {
        assert_eq!(evidence(name)["static"]["reason"], reason);
        assert_eq!(evidence(name)["read_token"]["name"], "Token");
    }
    assert_eq!(
        evidence("spread")["static"]["reason"],
        "unsupported_options"
    );
    assert_eq!(evidence("spread")["locator"]["name"], "Child");
    assert!(evidence("omitted").get("static").is_none());
}

#[test]
fn angular_decorator_queries_plural_forms_keep_locator_and_options() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    let apis = "export declare const ViewChildren: any; export declare const ContentChildren: any;";
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        format!("{APIS}\n{apis}"),
    )
    .unwrap();
    std::fs::write(p.join("foreign.ts"), apis).unwrap();
    let app = p.join("app.ts");
    std::fs::write(
        &app,
        r#"
import {Component, ViewChildren as Views, ContentChildren} from '@angular/core';
import {ViewChildren as Fake} from './foreign';
export class Child {}
export class Token {}
@Component({selector:'test-panel', template:''})
export class Panel {
  @Views(Child, {read: Token, static:true}) view!: unknown;
  @ContentChildren('slot', {descendants:true, read: Missing}) content!: unknown;
  @Fake(Child) foreign!: unknown;
  @Views(Child) @ContentChildren('slot') competing!: unknown;
}
"#,
    )
    .unwrap();
    query(
        &state,
        p,
        json!({"type":"entities_in_file","file_path":app,"fidelity":"high"}),
    );
    let result = query(
        &state,
        p,
        json!({
            "type":"forward_edges","domain":"angular","entity_type":"Component","name":"Panel"
        }),
    );
    let edges: Vec<_> = result["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|edge| edge["object"]["entity_type"] == "QueryField")
        .collect();
    assert_eq!(edges.len(), 2, "{result}");
    let view = edges
        .iter()
        .find(|edge| edge["relation"] == "HasViewQuery")
        .unwrap();
    assert_eq!(view["object"]["name"], "view");
    assert_eq!(view["evidence"]["locator"]["name"], "Child");
    assert_eq!(view["evidence"]["read_token"]["name"], "Token");
    let content = edges
        .iter()
        .find(|edge| edge["relation"] == "HasContentQuery")
        .unwrap();
    assert_eq!(content["object"]["name"], "content");
    assert_eq!(content["evidence"]["locator"]["name"], "slot");
    assert_eq!(content["evidence"]["read_token"]["state"], "unresolved");
    assert_eq!(content["evidence"]["descendants"]["value"], true);
    for edge in edges {
        assert_eq!(edge["evidence"]["claim"], "written_decorator_query");
        assert_eq!(edge["evidence"]["query_form"], "plural");
        assert!(edge["evidence"].get("required").is_none());
        assert!(edge["evidence"].get("static").is_none());
    }
    assert_eq!(result["coverage"]["source_complete"], false);
}

#[test]
fn angular_decorator_queries_keep_exact_legacy_singular_evidence() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    let apis = "export declare const ViewChild: any; export declare const ContentChild: any;";
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        format!("{APIS}\n{apis}\nexport declare const viewChild: any;"),
    )
    .unwrap();
    std::fs::write(p.join("foreign.ts"), apis).unwrap();
    let app = p.join("app.ts");
    std::fs::write(
        &app,
        r#"
import {Component, ViewChild as View, ContentChild, viewChild} from '@angular/core';
import {ViewChild as Fake} from './foreign';
export class Child {}
export class Token {}
@Component({selector:'test-panel', template:''})
export class Panel {
  @View(Child, {read: Token, static: true}) view!: Token;
  @ContentChild('slot', {descendants:false, read: Missing}) content!: Token;
  @Fake('slot') foreign!: Token;
  @View(Child) static invalid!: Child;
  @View(Child) @ContentChild('slot') competing!: Child;
  @View(Child) duplicate!: Child;
  duplicate!: Child;
  @View(Child) mixed = viewChild(Child);
  @View(makeLocator(), {read: Token, static: false}) qualified!: Token;
  @View() missingArgument!: Token;
}
"#,
    )
    .unwrap();
    query(
        &state,
        p,
        json!({"type":"entities_in_file","file_path":app,"fidelity":"high"}),
    );
    let result = query(
        &state,
        p,
        json!({
            "type":"forward_edges","domain":"angular","entity_type":"Component","name":"Panel"
        }),
    );
    let edges: Vec<_> = result["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|edge| edge["object"]["entity_type"] == "QueryField")
        .collect();
    assert_eq!(edges.len(), 3, "{result}");
    let view = edges
        .iter()
        .find(|edge| edge["object"]["name"] == "view")
        .unwrap();
    assert_eq!(view["object"]["name"], "view");
    assert_eq!(view["evidence"]["locator"]["name"], "Child");
    assert_eq!(view["evidence"]["read_token"]["name"], "Token");
    let content = edges
        .iter()
        .find(|edge| edge["relation"] == "HasContentQuery")
        .unwrap();
    assert_eq!(content["object"]["name"], "content");
    assert_eq!(content["evidence"]["locator"]["name"], "slot");
    assert_eq!(content["evidence"]["read_token"]["state"], "unresolved");
    assert_eq!(content["evidence"]["descendants"]["value"], false);
    let qualified = &edges
        .iter()
        .find(|edge| edge["object"]["name"] == "qualified")
        .unwrap()["evidence"];
    assert_eq!(qualified["locator"]["kind"], "unresolved");
    assert_eq!(
        qualified["locator"]["reason"],
        "unsupported_locator_expression"
    );
    assert!(qualified["locator"]["span"]["start_byte"].is_u64());
    assert_eq!(qualified["read_token"]["name"], "Token");
    assert_eq!(qualified["static"]["value"], false);
    assert!(qualified.get("template_occurrences").is_none());
    for edge in edges {
        assert_eq!(edge["evidence"]["claim"], "written_decorator_query");
        assert_eq!(edge["evidence"]["query_form"], "singular");
        assert!(edge["evidence"]["decorator_span"]["start_byte"].is_u64());
        assert!(edge["evidence"].get("required").is_none());
    }
    assert_eq!(result["coverage"]["source_complete"], false);
}
