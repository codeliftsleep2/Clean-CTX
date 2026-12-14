use serde_json::{Value, json};
use std::path::Path;

#[path = "angular_decorator_queries.rs"]
mod decorator_queries;
#[path = "angular_host_composition.rs"]
mod host_composition;
#[path = "angular_host_shared_names.rs"]
mod host_shared_names;
#[path = "angular_query_inheritance.rs"]
mod query_inheritance;
#[path = "angular_query_template_refs.rs"]
mod query_template_refs;
#[path = "angular_signal_query_read.rs"]
mod signal_query_read;

#[test]
fn angular_host_exposure_target_signal_aliases_use_public_names() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        r#"
export declare function Component(metadata: unknown): any;
export declare function Directive(metadata: unknown): any;
export declare const input: {
  <T>(value: T, options?: {alias?: string}): unknown;
  required<T>(options?: {alias?: string}): unknown;
};
export declare function output(options?: {alias?: string}): unknown;
"#,
    )
    .unwrap();
    std::fs::write(p.join("app.ts"), r#"
import {Component, Directive, input, output} from '@angular/core';
@Directive({standalone:true}) export class Behavior {
  disabled = input(false, {alias:'isDisabled'});
  label = input.required({alias:'accessibleLabel'});
  first = input(false, {alias:'shared'});
  second = input(false, {'alias':'shared'});
  changed = output({alias:'didChange'});
}
@Directive({standalone:true}) export class Unresolved {
  item = input(false, {...options, alias:'written'});
}
@Component({selector:'test-panel', template:'', hostDirectives:[
  {directive: Behavior, inputs:['isDisabled: menuDisabled', 'accessibleLabel', 'shared', 'disabled'],
    outputs:['didChange: menuChanged', 'isDisabled']},
  {directive: Unresolved, inputs:['written', 'item']}
]})
export class Panel {}
"#).unwrap();
    query(
        &state,
        p,
        json!({"type":"entities_in_file","file_path":p.join("app.ts"),"fidelity":"high"}),
    );
    let value = query(
        &state,
        p,
        json!({
            "type":"forward_edges","domain":"angular","entity_type":"Component","name":"Panel"
        }),
    );
    let edge = |name| {
        value["edges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|edge| edge["relation"] == "UsesHostDirective" && edge["object"]["name"] == name)
            .unwrap_or_else(|| panic!("{value}"))
    };
    let behavior = edge("Behavior");
    let inputs = &behavior["evidence"]["inputs"]["entries"];
    assert_eq!(inputs[0]["original"], "isDisabled");
    assert_eq!(inputs[0]["exposed"], "menuDisabled");
    assert_eq!(inputs[0]["member"]["name"], "disabled");
    assert_eq!(inputs[1]["member"]["name"], "label");
    assert_eq!(inputs[2]["reason"], "ambiguous_target_binding");
    assert_eq!(inputs[3]["state"], "unresolved");
    let outputs = &behavior["evidence"]["outputs"]["entries"];
    assert_eq!(outputs[0]["member"]["name"], "changed");
    assert_eq!(outputs[0]["exposed"], "menuChanged");
    assert_eq!(outputs[1]["state"], "unresolved");
    let unresolved = edge("Unresolved");
    assert!(
        unresolved["evidence"]["inputs"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["state"] == "unresolved")
    );
}

#[test]
fn angular_host_directives_exact_written_targets_and_currentness() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    let directive_api = "export declare function Directive(metadata: unknown): any;";
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        format!("{APIS}\n{directive_api}\nexport declare function Input(alias?: string): any;"),
    )
    .unwrap();
    std::fs::write(p.join("foreign.ts"), directive_api).unwrap();
    let target_source = r#"
import {Directive} from '@angular/core';
@Directive({standalone:true, inputs:['external: x']}) export class External { external = ''; }
"#;
    let target_file = p.join("targets.ts");
    std::fs::write(&target_file, target_source).unwrap();
    std::fs::write(
        p.join("app.ts"),
        r#"
import {Component, Directive} from '@angular/core';
import {Directive as Lookalike} from './foreign';
import {External as Renamed} from './targets';
@Directive({standalone:true}) export class Local {}
@Directive({standalone:false}) export class NonStandalone {}
@Lookalike({standalone:true, inputs:['field']}) export class Foreign { field = ''; }
@Component({selector:'child-widget', template:''}) export class Child {}
@Component({selector:'test-panel', template:'', hostDirectives:[
  Local, {directive: Renamed, inputs: ['x: y']}, NonStandalone, {directive: Foreign, inputs: ['field']}, Child,
  {directive: Local, directive: Renamed}, { ...unknown, directive: Local }, ...unknown
]})
export class Panel {}
@Directive({standalone:true, hostDirectives:[Local]}) export class Wrapper {}
@Directive({standalone:true, hostDirectives:[SelfHost]}) export class SelfHost {}
"#,
    )
    .unwrap();
    for file in ["targets.ts", "app.ts"] {
        query(
            &state,
            p,
            json!({"type":"entities_in_file","file_path":p.join(file),"fidelity":"high"}),
        );
    }
    let forward = |kind, name| {
        query(
            &state,
            p,
            json!({
                "type":"forward_edges","domain":"angular","entity_type":kind,"name":name
            }),
        )
    };
    let panel = forward("Component", "Panel");
    let edges: Vec<_> = panel["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|edge| edge["relation"] == "UsesHostDirective")
        .collect();
    assert_eq!(edges.len(), 2, "{panel}");
    assert_eq!(edges[0]["evidence"]["form"], "direct");
    assert_eq!(edges[0]["object"]["name"], "Local");
    assert_eq!(edges[1]["evidence"]["form"], "object");
    assert_eq!(edges[1]["object"]["name"], "External");
    assert!(
        edges[1]["object"]["file"]
            .as_str()
            .unwrap()
            .ends_with("targets.ts")
    );
    assert_eq!(edges[1]["evidence"]["inputs"]["state"], "established");
    assert_eq!(
        edges[1]["evidence"]["inputs"]["entries"][0]["member"]["name"],
        "external"
    );
    assert_eq!(panel["coverage"]["source_complete"], false);
    let wrapper = forward("Directive", "Wrapper");
    assert!(
        wrapper["edges"].as_array().unwrap().iter().any(|edge| {
            edge["relation"] == "UsesHostDirective" && edge["object"]["name"] == "Local"
        }),
        "{wrapper}"
    );
    let self_host = forward("Directive", "SelfHost");
    assert!(
        self_host["edges"]
            .as_array()
            .unwrap()
            .iter()
            .all(|edge| edge["relation"] != "UsesHostDirective"),
        "{self_host}"
    );
    std::fs::write(
        &target_file,
        target_source.replace("external: x", "external: renamed"),
    )
    .unwrap();
    let stale = forward("Component", "Panel");
    assert!(
        stale["edges"].as_array().unwrap().iter().all(|edge| {
            edge["object"]["name"] != "External"
                || edge["evidence"]["inputs"]["entries"][0]["state"] != "established"
        }),
        "{stale}"
    );

    std::fs::write(
        &target_file,
        target_source
            .replace(", inputs:['external: x']", "")
            .replace("external = ''", "removed = ''"),
    )
    .unwrap();
    for file in ["targets.ts", "app.ts"] {
        query(
            &state,
            p,
            json!({"type":"entities_in_file","file_path":p.join(file),"fidelity":"high"}),
        );
    }
    let removed = forward("Component", "Panel");
    let external = removed["edges"]
        .as_array()
        .unwrap()
        .iter()
        .find(|edge| {
            edge["relation"] == "UsesHostDirective" && edge["object"]["name"] == "External"
        })
        .unwrap_or_else(|| panic!("{removed}"));
    assert_eq!(
        external["evidence"]["inputs"]["entries"][0]["state"],
        "unresolved"
    );
    assert!(
        external["evidence"]["inputs"]["entries"][0]
            .get("metadata_binding")
            .is_none()
    );

    std::fs::write(
        &target_file,
        target_source.replace("standalone:true", "standalone:false"),
    )
    .unwrap();
    let changed = forward("Component", "Panel");
    assert!(
        changed["edges"].as_array().unwrap().iter().all(|edge| {
            edge["relation"] != "UsesHostDirective" || edge["object"]["name"] != "External"
        }),
        "{changed}"
    );
}

#[test]
fn angular_signal_queries_preserve_exact_owners_locators_and_refusals() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    let source = r#"
import {Component, Directive, viewChild as view, contentChild} from '@angular/core';
import {viewChild as lookalike} from './foreign';
export class Target {}
@Component({selector:'test-panel', template:''})
export class Panel {
  element = view.required(Target);
  projected = contentChild('slot');
  foreign = lookalike('slot');
  static wrongOwner = view('slot');
  unsupported = view(makeLocator(), {read: Target});
  unresolved = contentChild(Missing, {read: Target, descendants: false});
  missingArgument = view();
  spreadArgument = view(...locators);
  extraArgument = view(Target, {}, {});
  ambiguous = view('first');
  ambiguous = view('second');
}
@Directive({selector:'test-panel'})
export class Behavior { item = contentChild(Target); }
"#;
    let query_apis = "export declare const viewChild: any; export declare const contentChild: any;";
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        format!("{APIS}\nexport declare function Directive(metadata:unknown):any;\n{query_apis}"),
    )
    .unwrap();
    std::fs::write(p.join("foreign.ts"), query_apis).unwrap();
    std::fs::write(p.join("app.ts"), source).unwrap();
    query(
        &state,
        p,
        json!({"type":"entities_in_file","file_path":p.join("app.ts"),"fidelity":"high"}),
    );
    let forward = |kind, name| {
        query(
            &state,
            p,
            json!({
                "type":"forward_edges","domain":"angular","entity_type":kind,"name":name
            }),
        )
    };
    let panel = forward("Component", "Panel");
    let queries: Vec<_> = panel["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|edge| {
            matches!(
                edge["relation"].as_str(),
                Some("HasViewQuery" | "HasContentQuery")
            )
        })
        .collect();
    assert_eq!(queries.len(), 4, "{panel}");
    let view = queries
        .iter()
        .find(|edge| edge["object"]["name"] == "element")
        .unwrap();
    assert_eq!(view["object"]["name"], "element");
    assert_eq!(view["evidence"]["required"], true);
    assert_eq!(view["evidence"]["locator"]["kind"], "declaration");
    assert_eq!(view["evidence"]["locator"]["name"], "Target");
    let content = queries
        .iter()
        .find(|edge| edge["object"]["name"] == "projected")
        .unwrap();
    assert_eq!(content["object"]["name"], "projected");
    assert_eq!(content["evidence"]["required"], false);
    assert_eq!(
        content["evidence"]["locator"]["kind"],
        "template_reference_name"
    );
    assert_eq!(content["evidence"]["locator"]["name"], "slot");
    assert!(
        content["evidence"]["locator"]
            .get("declaration_span")
            .is_none()
    );
    assert_eq!(panel["coverage"]["source_complete"], false);
    for (member, expression, reason) in [
        (
            "unsupported",
            "makeLocator()",
            "unsupported_locator_expression",
        ),
        ("unresolved", "Missing", "locator_binding_unresolved"),
    ] {
        let evidence = &queries
            .iter()
            .find(|edge| edge["object"]["name"] == member)
            .unwrap()["evidence"];
        assert_eq!(evidence["locator"]["kind"], "unresolved");
        assert_eq!(evidence["locator"]["reason"], reason);
        let start = source.find(expression).unwrap();
        assert_eq!(evidence["locator"]["span"]["start_byte"], start);
        assert_eq!(
            evidence["locator"]["span"]["end_byte"],
            start + expression.len()
        );
        assert_eq!(evidence["read_token"]["name"], "Target");
        assert!(evidence.get("template_reference").is_none());
        assert!(evidence.get("template_occurrences").is_none());
        if member == "unresolved" {
            assert_eq!(evidence["descendants"]["value"], false);
        }
    }

    let directive = forward("Directive", "Behavior");
    assert!(
        directive["edges"].as_array().unwrap().iter().any(|edge| {
            edge["relation"] == "HasContentQuery"
                && edge["subject"]["name"] == "Behavior"
                && edge["object"]["name"] == "item"
        }),
        "{directive}"
    );

    std::fs::write(
        p.join("app.ts"),
        source.replace(
            "element = view.required(Target);",
            "element = lookalike(Target);",
        ),
    )
    .unwrap();
    let changed = forward("Component", "Panel");
    assert!(
        changed["edges"]
            .as_array()
            .unwrap()
            .iter()
            .all(|edge| edge["relation"] != "HasViewQuery" || edge["object"]["name"] != "element"),
        "{changed}"
    );
}

const APIS: &str = r#"
export declare function Component(metadata:unknown):any;
export declare const input: {<T>(value?:T):unknown; required:<T>()=>unknown;};
export declare function output<T>():unknown;
export declare const model: {<T>(value:T):unknown; required:<T>()=>unknown;};
"#;

fn fixture() -> (tempfile::TempDir, crate::mcp::McpState) {
    let root = tempfile::tempdir().unwrap();
    let p = root.path();
    crate::tests::angular_authority_fixture::install(p);
    // Selected Angular 20 callable shapes; role comes from package/export
    // evidence, not these signatures or an external compiler oracle.
    std::fs::write(p.join("node_modules/@angular/core/index.d.ts"), APIS).unwrap();
    std::fs::write(p.join("foreign.ts"), APIS).unwrap();
    std::fs::write(
        p.join("api.ts"),
        "export {input as read, output as emit, model as bind} from '@angular/core';",
    )
    .unwrap();
    let mut config = crate::tests::test_config();
    config.cbm.enabled = false;
    config
        .additional_roots
        .push(p.to_string_lossy().into_owned());
    (root, crate::mcp::McpState::new(config))
}

fn query(state: &crate::mcp::McpState, root: &Path, mut args: Value) -> Value {
    args["workspaceRoot"] = json!(root);
    crate::protocol::captured_responses().clear();
    crate::mcp::tools::dispatch_tools_call(
        &json!(162),
        "workspace_query",
        &json!({"arguments":args}),
        state,
    );
    let response = crate::protocol::captured_responses().pop().unwrap();
    assert!(response.get("error").is_none(), "{response}");
    response["result"]["structuredContent"].clone()
}

fn members(state: &crate::mcp::McpState, root: &Path) -> Vec<(String, String)> {
    query(
        state,
        root,
        json!({"type":"entities_in_file","file_path":root.join("app.ts"),"fidelity":"high"}),
    );
    let result = query(
        state,
        root,
        json!({"type":"forward_edges","domain":"angular","entity_type":"Component","name":"Panel"}),
    );
    let mut actual: Vec<_> = result["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|edge| matches!(edge["relation"].as_str(), Some("HasInput" | "HasOutput")))
        .map(|edge| {
            (
                edge["relation"].as_str().unwrap().to_owned(),
                edge["object"]["name"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    actual.sort();
    actual
}

fn expected() -> Vec<(String, String)> {
    [
        ("HasInput", "requiredTitle"),
        ("HasInput", "selected"),
        ("HasInput", "title"),
        ("HasOutput", "changed"),
        ("HasOutput", "selected"),
    ]
    .into_iter()
    .map(|(relation, name)| (relation.to_owned(), name.to_owned()))
    .collect()
}

fn control() -> &'static str {
    "import {Component,input,output,model} from '@angular/core'; @Component({}) export class Panel {title=input(''); requiredTitle=input.required<string>(); changed=output<string>(); selected=model(false);}"
}

#[test]
fn issue_162_member_authority_barrel_namespace_aliases_amid_noise() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    std::fs::write(p.join("app.ts"), control()).unwrap();
    assert_eq!(
        members(&state, p),
        expected(),
        "nonempty established member control"
    );
    let source = r#"
import {Component} from '@angular/core';
import {read as localInput, emit as localOutput} from './api';
import * as memberApi from './api';
import {input as foreignInput} from './foreign';
const prose = 'title=input(); @Component({})';
const object = {input:()=>0};
function wrap(value:unknown) {return value;}
function shadow(localInput:()=>unknown) {return localInput();}
@Component({selector:'audit-panel'}) export class Panel {
 title=localInput('');
 requiredTitle=memberApi.read.required<string>();
 changed=localOutput<string>();
 selected=memberApi.bind(false);
 foreign=foreignInput('');
 ordinary=object.input();
 nested=wrap(localInput(''));
 method(localOutput:()=>unknown) {return localOutput();}
}
"#;
    std::fs::write(p.join("app.ts"), source).unwrap();
    for _ in 0..2 {
        assert_eq!(
            members(&state, p),
            expected(),
            "actual member APIs must survive aliases while foreign/ordinary/nested sites stay out"
        );
    }
    assert_eq!(std::fs::read_to_string(p.join("app.ts")).unwrap(), source);
}

#[test]
fn issue_162_member_authority_package_spelling_cannot_restore_foreign_owner_or_api() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    let source = control();
    std::fs::write(p.join("app.ts"), source).unwrap();
    assert_eq!(members(&state, p), expected());
    let original = std::fs::read(p.join("tsconfig.json")).unwrap();
    std::fs::write(
        p.join("tsconfig.json"),
        json!({"compilerOptions":{
            "module":"esnext","moduleResolution":"bundler","moduleDetection":"legacy",
            "noLib":true,"types":[],"paths":{"@angular/core":["./foreign.ts"]}
        }})
        .to_string(),
    )
    .unwrap();
    assert!(
        members(&state, p).is_empty(),
        "member extraction must not reintroduce Angular owner/API roles from package spelling"
    );
    std::fs::write(p.join("tsconfig.json"), original).unwrap();
    assert_eq!(
        members(&state, p),
        expected(),
        "repair must restore actual member facts"
    );
    assert_eq!(std::fs::read_to_string(p.join("app.ts")).unwrap(), source);
}

#[test]
fn issue_162_member_required_model_aliases_cannot_borrow_foreign_or_object_roles() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    std::fs::write(p.join("app.ts"), control()).unwrap();
    assert_eq!(
        members(&state, p),
        expected(),
        "nonempty established control"
    );
    let source = r#"
import {Component} from '@angular/core';
import {bind as localModel} from './api';
import * as api from './api';
import {model as foreignModel} from './foreign';
const ordinary = {required:()=>0};
const misleading = "selected=localModel.required();";
function noise<T>(localModel:T) { return localModel; }
@Component({}) export class Panel {
 selected=localModel.required<string>();
 other=api.bind.required<number>();
 foreign=foreignModel.required<string>();
 object=ordinary.required();
 method(localModel:{required:()=>unknown}) { return localModel.required(); }
}
"#;
    std::fs::write(p.join("app.ts"), source).unwrap();
    let wanted: Vec<_> = [
        ("HasInput", "other"),
        ("HasInput", "selected"),
        ("HasOutput", "other"),
        ("HasOutput", "selected"),
    ]
    .into_iter()
    .map(|(relation, member)| (relation.to_owned(), member.to_owned()))
    .collect();
    for _ in 0..2 {
        assert_eq!(
            members(&state, p),
            wanted,
            "required models retain the existing member projection through exact APIs"
        );
    }
    assert_eq!(std::fs::read_to_string(p.join("app.ts")).unwrap(), source);
}

#[path = "angular_class_role_reuse_issue_192.rs"]
mod class_role_reuse;
