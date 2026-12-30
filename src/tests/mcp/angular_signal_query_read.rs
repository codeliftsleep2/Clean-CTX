use super::*;

#[test]
fn angular_signal_queries_content_descendants_is_independent_written_evidence() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        format!("{APIS}\nexport declare const viewChild: any; export declare const contentChild: any; export declare const contentChildren: any;"),
    ).unwrap();
    let app = p.join("app.ts");
    std::fs::write(
        &app,
        r#"
import {Component, contentChild, contentChildren, viewChild} from '@angular/core';
export class Token {}
const dynamic = true;
@Component({selector:'test-panel', template:''})
export class Panel {
  direct = contentChild('slot', {descendants:false, read:Token});
  nested = contentChildren('slot', {'descendants':true, read:Missing});
  unknown = contentChildren('slot', {descendants:dynamic, read:Token});
  conflicting = contentChild('slot', {descendants:false, descendants:true, read:Token});
  readConflict = contentChild('slot', {descendants:false, read:Token, read:Missing});
  spread = contentChild('slot', {descendants:true, ...unknownOptions});
  omitted = contentChild('slot');
  view = viewChild('slot', {descendants:false});
}
"#,
    )
    .unwrap();
    query(
        &state,
        p,
        json!({"type":"entities_in_file","file_path":app,"fidelity":"high"}),
    );
    crate::work_observations_af_perf_002::reset();
    let result = query(
        &state,
        p,
        json!({
            "type":"forward_edges","domain":"angular","entity_type":"Component","name":"Panel"
        }),
    );
    assert_eq!(crate::work_observations_af_perf_002::snapshot().typescript_member_lookup_visits, 8);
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
    for (name, value) in [("direct", false), ("nested", true), ("readConflict", false)] {
        let observed = evidence(name);
        assert_eq!(observed["locator"]["name"], "slot");
        assert_eq!(observed["descendants"]["state"], "established");
        assert_eq!(observed["descendants"]["value"], value);
        assert!(observed["descendants"]["span"]["start_byte"].is_u64());
    }
    assert_eq!(evidence("nested")["read_token"]["state"], "unresolved");
    assert_eq!(
        evidence("readConflict")["read_token"]["reason"],
        "duplicate_read"
    );
    for (name, reason) in [
        ("unknown", "descendants_value_unresolved"),
        ("conflicting", "duplicate_descendants"),
    ] {
        assert_eq!(evidence(name)["descendants"]["reason"], reason);
        assert_eq!(evidence(name)["read_token"]["name"], "Token");
    }
    assert_eq!(
        evidence("spread")["descendants"]["reason"],
        "unsupported_options"
    );
    assert!(evidence("omitted").get("descendants").is_none());
    assert!(evidence("view").get("descendants").is_none());
}

#[test]
fn angular_signal_queries_plural_forms_reuse_locator_and_read_evidence() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    let plural_apis =
        "export declare const viewChildren: any; export declare const contentChildren: any;";
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        format!("{APIS}\n{plural_apis}"),
    )
    .unwrap();
    std::fs::write(p.join("foreign.ts"), plural_apis).unwrap();
    let app = p.join("app.ts");
    std::fs::write(
        &app,
        r#"
import {Component, viewChildren as views, contentChildren} from '@angular/core';
import {viewChildren as fake} from './foreign';
export class Child {}
export class Token {}
@Component({selector:'test-panel', template:''})
export class Panel {
  children = views(Child, {read: Token});
  content = contentChildren('slot', {read: Missing});
  required = views.required(Child);
  fake = fake(Child);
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
    assert_eq!(view["object"]["name"], "children");
    assert_eq!(view["evidence"]["locator"]["name"], "Child");
    assert_eq!(view["evidence"]["read_token"]["name"], "Token");
    let content = edges
        .iter()
        .find(|edge| edge["relation"] == "HasContentQuery")
        .unwrap();
    assert_eq!(content["object"]["name"], "content");
    assert_eq!(content["evidence"]["locator"]["name"], "slot");
    assert_eq!(content["evidence"]["read_token"]["state"], "unresolved");
    for edge in edges {
        assert_eq!(edge["evidence"]["query_form"], "plural");
        assert_eq!(edge["evidence"]["required"], false);
    }
    assert_eq!(result["coverage"]["source_complete"], false);
}

#[test]
fn angular_signal_queries_read_token_is_independent_of_locator() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        format!(
            "{APIS}\nexport declare const viewChild: any; export declare const contentChild: any;"
        ),
    )
    .unwrap();
    std::fs::write(p.join("tokens.ts"), "export class ElementToken {}").unwrap();
    let app = p.join("app.ts");
    std::fs::write(
        &app,
        r#"
import {Component, viewChild, contentChild} from '@angular/core';
import {ElementToken as Token} from './tokens';
export class Child {}
const debugName = 'label';
const read = Child;
@Component({selector:'test-panel', template:''})
export class Panel {
  view = viewChild.required(Child, {read: Token, debugName});
  content = contentChild('slot', {'read': Token, descendants: false});
  missing = viewChild('slot', {read: Missing});
  competing = viewChild(Child, {read: Token, read: Child});
  spread = viewChild(Child, {read: Token, ...unknown});
  shorthandRead = viewChild(Child, {read: Token, read});
  defaultRead = viewChild('slot', {debugName, static:true});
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
    let view = evidence("view");
    assert_eq!(view["query_form"], "singular");
    assert_eq!(view["required"], true);
    assert_eq!(view["locator"]["name"], "Child");
    assert_eq!(view["read_token"]["state"], "established");
    assert_eq!(view["read_token"]["name"], "ElementToken");
    assert!(
        view["read_token"]["file"]
            .as_str()
            .unwrap()
            .ends_with("tokens.ts")
    );
    assert_ne!(view["read_token"]["span"], view["locator"]["span"]);
    let content = evidence("content");
    assert_eq!(content["locator"]["kind"], "template_reference_name");
    assert_eq!(content["locator"]["name"], "slot");
    assert_eq!(content["read_token"]["name"], "ElementToken");
    for (name, reason) in [
        ("missing", "read_binding_unresolved"),
        ("competing", "duplicate_read"),
        ("spread", "unsupported_options"),
        ("shorthandRead", "unsupported_options"),
    ] {
        let query = evidence(name);
        assert_eq!(query["read_token"]["state"], "unresolved");
        assert_eq!(query["read_token"]["reason"], reason);
        assert!(query["locator"].is_object());
    }
    assert!(evidence("defaultRead").get("read_token").is_none());
    assert!(evidence("defaultRead").get("static").is_none());
    assert_eq!(result["coverage"]["source_complete"], false);
}
