// src/tests/mcp/rxjs_meta_presentation.rs
//
// Production-path regression for intelligible, method-local RxJS annotations.

#![cfg(all(feature = "typescript", feature = "angular"))]

use crate::mcp::tools::dispatch_tools_call;
use serde_json::json;

fn fixture() -> String {
    let padding = " rxjs-meta-presentation-economics-padding".repeat(300);
    format!(
        r#"import {{ Injectable }} from '@angular/core';
import {{ Observable, of }} from 'rxjs';
 import {{ map as project }} from 'rxjs/operators';
 import * as rx from 'rxjs/operators';

@Injectable()
export class BigProbe {{
  method1(x: number, y: string, z: boolean = false): Observable<number> {{
    return of(x).pipe(project(v => v + 1), rx.filter(v => v > 0));
  }}

  method2(x: number, y: string, z: boolean = false): Observable<number> {{
    return of(x).pipe(project(v => v + 2), rx.filter(v => v > 1));
  }}
}}
/*{padding} */
"#
    )
}

#[test]
fn rxjs_operator_and_combinator_import_bindings_are_exact() {
    use crate::angular_meta::rx::{RxJsKind, extract_rx_shape};
    let source = "import { of, combineLatest as combine } from 'rxjs'; import * as operators from 'rxjs/operators'; import { map } from './foreign'; const output = of(1).pipe(map(x => x), operators.map(x => x)); const joined = combine([loadOne(), loadTwo()]); function shadow(combine: (x: unknown) => unknown) { return combine([]); }";
    let shape = extract_rx_shape(source, crate::compression::Fidelity::High).unwrap();
    let operators = &shape.pipes[0].operators;
    assert_eq!(operators.len(), 2);
    assert_eq!(operators[0].kind, RxJsKind::PipeRx);
    assert_eq!(operators[1].kind, RxJsKind::Map);
    assert_eq!(shape.combinators.len(), 1);
    assert_eq!(shape.combinators[0].name, "combineLatest");
    assert_eq!(shape.combinators[0].args, ["[loadOne(), loadTwo()]"]);
}

#[test]
fn http_client_observable_markers_keep_the_method_and_written_arguments() {
    let source = r#"
import { inject as obtain } from '@angular/core';
import * as http from '@angular/common/http';
import { HttpClient as Foreign } from './foreign';
class Client {
  private api = obtain(http.HttpClient);
  saved = this.api.post(buildUrl(1), {});
  request = this.api.request('HEAD', buildUrl(2));
  fake = obtain(Foreign);
  ignored = this.fake.get('/ignored');
}

"#;
    let shape =
        crate::angular_meta::rx::extract_rx_shape(source, crate::compression::Fidelity::High)
            .unwrap();
    let origins: Vec<_> = shape
        .observables
        .iter()
        .map(|entry| (entry.name.as_str(), entry.source.as_deref()))
        .collect();
    assert_eq!(
        origins,
        [
            ("saved", Some("http.post(buildUrl(1))")),
            ("request", Some("http.request('HEAD', buildUrl(2))")),
        ]
    );
}

#[test]
fn rxjs_creation_and_subject_initializers_share_exact_bindings() {
    use crate::angular_meta::rx::{SubjectKind, extract_rx_shape};
    let source = "import { of as values, BehaviorSubject as State } from 'rxjs'; import * as rx from 'rxjs'; import { Subject } from './foreign'; const items = values(1); const state = new State<Map<string, number>>(makeDefault()); const ready = new rx.Subject(); const falseSubject = new Subject<number>(); function shadow(values: (n: number) => number) { const falseObservable = values(1); }";
    let shape = extract_rx_shape(source, crate::compression::Fidelity::High).unwrap();
    assert_eq!(shape.observables.len(), 1);
    assert_eq!(shape.observables[0].name, "items");
    assert_eq!(shape.observables[0].source.as_deref(), Some("of"));
    assert_eq!(shape.subjects.len(), 2);
    assert_eq!(shape.subjects[0].kind, SubjectKind::BehaviorSubject);
    assert_eq!(
        shape.subjects[0].type_param.as_deref(),
        Some("Map<string, number>")
    );
    assert_eq!(
        shape.subjects[0].initial_value.as_deref(),
        Some("makeDefault()")
    );
    assert_eq!(shape.subjects[1].name, "ready");
    assert_eq!(shape.subjects[1].type_param, None);
}

#[test]
fn provide_code_context_keeps_rxjs_annotations_method_local_and_intelligible() {
    let _serial = crate::protocol::handler_response_serial();
    let root = tempfile::tempdir().expect("temp workspace");
    let path = root.path().join("big-probe.ts");
    std::fs::write(&path, fixture()).expect("fixture");
    let mut config = crate::tests::test_config();
    config
        .additional_roots
        .push(root.path().to_string_lossy().into_owned());
    let state = crate::mcp::McpState::new(config);

    crate::protocol::captured_responses().clear();
    dispatch_tools_call(
        &json!(1),
        "provide_code_context",
        &json!({
            "arguments": {
                "filePath": path.to_string_lossy(),
                "workspaceRoot": root.path().to_string_lossy(),
                "intent": "refactor",
                "fidelity": "high"
            }
        }),
        &state,
    );
    let response = crate::protocol::captured_responses()
        .pop()
        .expect("registered handler response");
    assert!(response.get("error").is_none(), "{response}");
    let text = response["result"]["content"][0]["text"]
        .as_str()
        .expect("model-visible text");
    assert!(
        text.starts_with("// SCHEMA vNext"),
        "fixture must exercise SCHEMA-vNext rather than raw passthrough:\n{text}"
    );

    let pipe_lines: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("T @pipeRx = "))
        .collect();
    assert_eq!(pipe_lines.len(), 2, "pipe annotations:\n{text}");
    assert!(
        pipe_lines[0].contains("method1"),
        "first pipe must identify method1: {pipe_lines:?}"
    );
    assert!(
        pipe_lines[1].contains("method2"),
        "second pipe must identify method2 instead of method1: {pipe_lines:?}"
    );

    let observable_lines: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("T @obs = "))
        .collect();
    assert!(
        observable_lines
            .iter()
            .all(|line| !line.ends_with(')') && !line.contains("false)")),
        "parameter fragments must not render as observable annotations: {observable_lines:?}"
    );
}

#[test]
fn observable_type_and_origin_stay_with_the_exact_declaration() {
    let source = r#"
import type {Observable as Stream} from 'rxjs';
import {map} from 'rxjs';
import {HttpClient as Client} from '@angular/common/http';
import {Observable} from './foreign';
class First {
  declare items: Stream<Map<string, number>>;
  declare wrong: Observable<number>;
}
class Second {
  constructor(private api: Client) {}
  items: Stream<number> = this.api.get<number>(buildUrl()).pipe(map(x => x));
}
"#;
    let shape =
        crate::angular_meta::rx::extract_rx_shape(source, crate::compression::Fidelity::High)
            .unwrap();
    let entries: Vec<_> = shape
        .observables
        .iter()
        .map(|entry| {
            (
                entry.name.as_str(),
                entry.type_param.as_deref(),
                entry.source.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        entries,
        [
            ("items", Some("Map<string, number>"), None),
            ("items", Some("number"), Some("http.get(buildUrl())")),
        ]
    );
}
