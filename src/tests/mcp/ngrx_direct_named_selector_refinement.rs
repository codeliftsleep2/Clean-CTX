//! Public MCP RED contract for exact direct-relative Selector refinement.

use crate::mcp::tools::dispatch_tools_call;
use serde_json::{Value, json};

const SELECTOR: &str = r#"
import { createSelector } from '@ngrx/store';
const selectState = (state: unknown) => state;
export const selectThing = createSelector(selectState, state => state);
"#;

const CONSUMER: &str = r#"
import { Component } from '@angular/core';
import { Store, select } from '@ngrx/store';
import { selectThing } from './selectors';
@Component({selector: 'probe', template: ''})
export class ProbeComponent {
  constructor(private store: Store<unknown>) {}
  read() { return this.store.pipe(select(selectThing)); }
}
"#;

const SERVICE: &str = r#"
import { Injectable } from '@angular/core';
import { Store, select } from '@ngrx/store';
import { selectThing } from './selectors';
@Injectable()
export class ProbeService {
  constructor(private store: Store<unknown>) {}
  read() { return this.store.pipe(select(selectThing)); }
}
"#;

const PROPERTY_SERVICE: &str = r#"
import { Injectable } from '@angular/core';
import { Store, select } from '@ngrx/store';
import { createEffect } from '@ngrx/effects';
import { selectThing } from './selectors';
@Injectable()
export class ProbeService {
  selected = createEffect(
    () => this.store.pipe(select(selectThing)),
    { dispatch: false }
  );
  constructor(private store: Store<unknown>) {}
}
"#;

const FEATURE_SELECTOR: &str = r#"
import { createFeatureSelector, createSelector } from '@ngrx/store';
const state = (value: unknown) => value;
export const selectOther = createSelector(state, value => value);
export const selectThing = createFeatureSelector<unknown>('thing');
"#;

fn call(state: &crate::mcp::McpState, tool: &str, arguments: Value) -> Value {
    crate::protocol::captured_responses().clear();
    dispatch_tools_call(&json!(140), tool, &json!({"arguments": arguments}), state);
    let response = crate::protocol::captured_responses()
        .pop()
        .expect("MCP response");
    assert!(response.get("error").is_none(), "{response}");
    assert_ne!(response["result"]["isError"], true, "{response}");
    response["result"]["structuredContent"].clone()
}

fn publish(state: &crate::mcp::McpState, root: &std::path::Path, path: &std::path::Path) {
    call(
        state,
        "provide_code_context",
        json!({"workspaceRoot": root, "filePath": path, "fidelity": "high"}),
    );
}

fn selects(
    state: &crate::mcp::McpState,
    root: &std::path::Path,
    consumer: &std::path::Path,
    entity_type: &str,
    name: &str,
) -> Vec<Value> {
    call(
        state,
        "workspace_query",
        json!({
            "workspaceRoot": root,
            "type": "forward_edges",
            "domain": "angular",
            "entity_type": entity_type,
            "name": name,
            "file_path": consumer
        }),
    )["edges"]
        .as_array()
        .expect("edges")
        .iter()
        .filter(|edge| edge["relation"] == "Selects")
        .cloned()
        .collect()
}

#[test]
fn direct_named_selector_import_refines_to_the_exact_declaration() {
    let _serial = crate::protocol::handler_response_serial();
    let aliased = CONSUMER
        .replace("{ selectThing }", "{ selectThing as chosen }")
        .replace("select(selectThing)", "select(chosen)");
    let namespaced = CONSUMER
        .replace("{ Store, select }", "{ Store }")
        .replace("import { selectThing }", "import * as selectors")
        .replace(
            "select(selectThing)",
            "operators.select(selectors.selectThing)",
        );
    let namespaced = format!("import * as operators from '@ngrx/store';\n{namespaced}");
    for (consumer_first, source) in [
        (false, CONSUMER),
        (true, CONSUMER),
        (true, &aliased),
        (true, &namespaced),
    ] {
        let root = tempfile::tempdir().expect("workspace");
        let selector = root.path().join("selectors.ts");
        let consumer = root.path().join("consumer.ts");
        std::fs::write(&selector, SELECTOR).expect("selector");
        std::fs::write(&consumer, source).expect("consumer");
        let mut config = crate::tests::test_config();
        config
            .additional_roots
            .push(root.path().to_string_lossy().into_owned());
        let state = crate::mcp::McpState::new(config);
        let order = if consumer_first {
            [&consumer, &selector]
        } else {
            [&selector, &consumer]
        };
        for path in order {
            publish(&state, root.path(), path);
        }
        let edges = selects(
            &state,
            root.path(),
            &consumer,
            "Component",
            "ProbeComponent",
        );
        assert_eq!(edges.len(), 1, "{edges:?}");
        assert_eq!(edges[0]["object"]["name"], "selectThing");
        assert_eq!(
            edges[0]["object"]["file"],
            json!(selector.to_string_lossy())
        );
    }
}

#[test]
fn direct_named_selector_import_preserves_exact_service_ownership() {
    let _serial = crate::protocol::handler_response_serial();
    let root = tempfile::tempdir().expect("workspace");
    let selector = root.path().join("selectors.ts");
    let service = root.path().join("service.ts");
    std::fs::write(&selector, SELECTOR).expect("selector");
    std::fs::write(&service, SERVICE).expect("service");
    let mut config = crate::tests::test_config();
    config
        .additional_roots
        .push(root.path().to_string_lossy().into_owned());
    let state = crate::mcp::McpState::new(config);
    publish(&state, root.path(), &service);
    publish(&state, root.path(), &selector);
    let edges = selects(&state, root.path(), &service, "Service", "ProbeService");
    assert_eq!(edges.len(), 1, "{edges:?}");
    assert_eq!(
        edges[0]["object"]["file"],
        json!(selector.to_string_lossy())
    );
}

#[test]
fn property_initializer_select_refines_with_exact_same_class_service_authority() {
    let _serial = crate::protocol::handler_response_serial();
    let root = tempfile::tempdir().expect("workspace");
    let selector = root.path().join("selectors.ts");
    let service = root.path().join("service.ts");
    std::fs::write(&selector, SELECTOR).expect("selector");
    std::fs::write(&service, PROPERTY_SERVICE).expect("service");
    let mut config = crate::tests::test_config();
    config
        .additional_roots
        .push(root.path().to_string_lossy().into_owned());
    let state = crate::mcp::McpState::new(config);
    publish(&state, root.path(), &service);
    publish(&state, root.path(), &selector);
    let edges = selects(&state, root.path(), &service, "Service", "ProbeService");
    assert_eq!(edges.len(), 1, "{edges:?}");
    assert_eq!(
        edges[0]["object"]["file"],
        json!(selector.to_string_lossy())
    );
}

#[test]
fn direct_named_feature_selector_refines_to_the_exact_declaration() {
    let _serial = crate::protocol::handler_response_serial();
    let root = tempfile::tempdir().expect("workspace");
    let selector = root.path().join("selectors.ts");
    let service = root.path().join("service.ts");
    std::fs::write(&selector, FEATURE_SELECTOR).expect("selector");
    std::fs::write(&service, PROPERTY_SERVICE).expect("service");
    let mut config = crate::tests::test_config();
    config
        .additional_roots
        .push(root.path().to_string_lossy().into_owned());
    let state = crate::mcp::McpState::new(config);
    publish(&state, root.path(), &service);
    publish(&state, root.path(), &selector);
    let edges = selects(&state, root.path(), &service, "Service", "ProbeService");
    assert_eq!(edges.len(), 1, "{edges:?}");
    assert_eq!(
        edges[0]["object"]["file"],
        json!(selector.to_string_lossy())
    );
}

#[test]
fn component_property_initializer_uses_the_exact_same_class_store() {
    let _serial = crate::protocol::handler_response_serial();
    let root = tempfile::tempdir().expect("workspace");
    let selector = root.path().join("selectors.ts");
    let component = root.path().join("component.ts");
    let source = CONSUMER.replace(
        "read() { return this.store.pipe(select(selectThing)); }",
        "selected = this.store.pipe(select(selectThing));",
    );
    std::fs::write(&selector, SELECTOR).expect("selector");
    std::fs::write(&component, source).expect("component");
    let mut config = crate::tests::test_config();
    config
        .additional_roots
        .push(root.path().to_string_lossy().into_owned());
    let state = crate::mcp::McpState::new(config);
    publish(&state, root.path(), &component);
    publish(&state, root.path(), &selector);
    let edges = selects(
        &state,
        root.path(),
        &component,
        "Component",
        "ProbeComponent",
    );
    assert_eq!(edges.len(), 1, "{edges:?}");
}

#[test]
fn unsafe_property_initializer_authority_shapes_fail_closed() {
    let _serial = crate::protocol::handler_response_serial();
    for (case, source) in [
        (
            "static",
            PROPERTY_SERVICE.replace("  selected =", "  static selected ="),
        ),
        (
            "undecorated",
            PROPERTY_SERVICE.replace("@Injectable()\n", ""),
        ),
        (
            "lookalike-store",
            PROPERTY_SERVICE.replace(
                "import { Store, select } from '@ngrx/store';",
                "import { select } from '@ngrx/store';\nimport { Store } from './foreign';",
            ),
        ),
        (
            "ordinary-function",
            PROPERTY_SERVICE.replace(
                "() => this.store.pipe(select(selectThing))",
                "function () { return this.store.pipe(select(selectThing)); }",
            ),
        ),
        (
            "other-class-property",
            PROPERTY_SERVICE
                .replace(
                    "export class ProbeService {",
                    "class StoreOwner { constructor(private store: Store<unknown>) {} }\n\
                 export class ProbeService {",
                )
                .replace("  constructor(private store: Store<unknown>) {}", ""),
        ),
    ] {
        let root = tempfile::tempdir().expect("workspace");
        let selector = root.path().join("selectors.ts");
        let service = root.path().join("service.ts");
        std::fs::write(&selector, SELECTOR).expect("selector");
        std::fs::write(&service, source).expect("service");
        std::fs::write(root.path().join("foreign.ts"), "export class Store<T> {}")
            .expect("foreign");
        let mut config = crate::tests::test_config();
        config
            .additional_roots
            .push(root.path().to_string_lossy().into_owned());
        let state = crate::mcp::McpState::new(config);
        publish(&state, root.path(), &selector);
        publish(&state, root.path(), &service);
        assert!(
            selects(&state, root.path(), &service, "Service", "ProbeService").is_empty(),
            "{case}",
        );
    }
}

#[test]
fn unsupported_selector_imports_and_destinations_fail_closed() {
    let _serial = crate::protocol::handler_response_serial();
    for (case, destination, consumer) in [
        (
            "ordinary",
            "export const selectThing = 123;",
            CONSUMER.to_owned(),
        ),
        (
            "type-only-feature-alias",
            "import type { createFeatureSelector as feature } from '@ngrx/store';\n\
             export const selectThing = feature<unknown>('thing');",
            CONSUMER.to_owned(),
        ),
        (
            "foreign-feature-factory",
            "import { createFeatureSelector } from './factory';\n\
             export const selectThing = createFeatureSelector<unknown>('thing');",
            CONSUMER.to_owned(),
        ),
        (
            "ordinary-feature-function",
            "function createFeatureSelector<T>(name: string): T { throw name; }\n\
             export const selectThing = createFeatureSelector<unknown>('thing');",
            CONSUMER.to_owned(),
        ),
        (
            "type-only-alias",
            SELECTOR,
            CONSUMER
                .replace(
                    "import { selectThing }",
                    "import type { selectThing as chosen }",
                )
                .replace("select(selectThing)", "select(chosen)"),
        ),
        (
            "type-only-namespace",
            SELECTOR,
            CONSUMER
                .replace("import { selectThing }", "import type * as selectors")
                .replace("select(selectThing)", "select(selectors.selectThing)"),
        ),
        (
            "local-shadow",
            SELECTOR,
            CONSUMER.replace(
                "read() { return",
                "read() { const selectThing = 123; return",
            ),
        ),
        (
            "foreign-operator",
            SELECTOR,
            CONSUMER.replace(
                "import { Store, select } from '@ngrx/store';",
                "import { Store } from '@ngrx/store';\nimport { select } from './operators';",
            ),
        ),
    ] {
        let root = tempfile::tempdir().expect("workspace");
        let selector = root.path().join("selectors.ts");
        let consumer_path = root.path().join("consumer.ts");
        std::fs::write(&selector, destination).expect("selector");
        std::fs::write(&consumer_path, consumer).expect("consumer");
        std::fs::write(
            root.path().join("operators.ts"),
            "export const select = (x: unknown) => x;",
        )
        .expect("operator");
        let mut config = crate::tests::test_config();
        config
            .additional_roots
            .push(root.path().to_string_lossy().into_owned());
        let state = crate::mcp::McpState::new(config);
        publish(&state, root.path(), &selector);
        publish(&state, root.path(), &consumer_path);
        assert!(
            selects(
                &state,
                root.path(),
                &consumer_path,
                "Component",
                "ProbeComponent",
            )
            .is_empty(),
            "{case}",
        );
    }

    let root = tempfile::tempdir().expect("workspace");
    let selector = root.path().join("selectors.ts");
    let barrel = root.path().join("index.ts");
    let consumer = root.path().join("consumer.ts");
    std::fs::write(&selector, SELECTOR).expect("selector");
    std::fs::write(&barrel, "export * from './selectors';").expect("barrel");
    std::fs::write(&consumer, CONSUMER.replace("'./selectors'", "'./index'")).expect("consumer");
    let mut config = crate::tests::test_config();
    config
        .additional_roots
        .push(root.path().to_string_lossy().into_owned());
    let state = crate::mcp::McpState::new(config);
    for path in [&selector, &barrel, &consumer] {
        publish(&state, root.path(), path);
    }
    assert!(
        selects(
            &state,
            root.path(),
            &consumer,
            "Component",
            "ProbeComponent",
        )
        .is_empty(),
        "wildcard barrels remain unsupported",
    );
}

#[test]
fn selector_authority_retargets_revokes_restores_and_deletes() {
    let _serial = crate::protocol::handler_response_serial();
    let root = tempfile::tempdir().expect("workspace");
    let selector = root.path().join("selectors.ts");
    let alternate = root.path().join("alternate.ts");
    let barrel = root.path().join("barrel.ts");
    let consumer = root.path().join("consumer.ts");
    std::fs::write(&selector, SELECTOR).expect("selector");
    std::fs::write(&alternate, SELECTOR).expect("alternate");
    std::fs::write(
        &barrel,
        "export { selectThing as published } from './selectors';",
    )
    .expect("barrel");
    let consumer_source = CONSUMER
        .replace("'./selectors'", "'./barrel'")
        .replace("selectThing", "published");
    std::fs::write(&consumer, consumer_source).expect("consumer");
    let mut config = crate::tests::test_config();
    config
        .additional_roots
        .push(root.path().to_string_lossy().into_owned());
    let state = crate::mcp::McpState::new(config);
    for path in [&consumer, &selector, &alternate, &barrel] {
        publish(&state, root.path(), path);
    }
    let query = || {
        selects(
            &state,
            root.path(),
            &consumer,
            "Component",
            "ProbeComponent",
        )
    };
    assert_eq!(
        query()[0]["object"]["file"],
        json!(selector.to_string_lossy())
    );

    std::fs::write(
        &barrel,
        "export { selectThing as published } from './alternate';",
    )
    .expect("retarget");
    publish(&state, root.path(), &barrel);
    assert_eq!(
        query()[0]["object"]["file"],
        json!(alternate.to_string_lossy())
    );

    std::fs::write(&alternate, "export const selectThing = 123;").expect("revoke");
    publish(&state, root.path(), &alternate);
    assert!(query().is_empty());

    std::fs::write(&alternate, SELECTOR).expect("restore");
    publish(&state, root.path(), &alternate);
    assert_eq!(query().len(), 1);

    std::fs::remove_file(&alternate).expect("delete");
    call(
        &state,
        "refresh_workspace",
        json!({"workspaceRoot": root.path()}),
    );
    assert!(query().is_empty());
}
