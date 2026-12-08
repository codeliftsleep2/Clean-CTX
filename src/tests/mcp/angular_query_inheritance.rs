use super::*;

#[test]
fn angular_query_inheritance_walks_current_chain_and_tracks_intermediate_shadows() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        format!("{APIS}\nexport declare const ViewChild: any; export declare const contentChild: any; export declare const Directive: any;"),
    ).unwrap();
    std::fs::write(
        p.join("grand.ts"),
        r#"
import {Directive, ViewChild} from '@angular/core';
@Directive({}) export class Grand {
  @ViewChild('slot') item!: unknown;
  @ViewChild('slot') shadowed!: unknown;
  @ViewChild(Missing, {static:false}) qualified!: unknown;
}
"#,
    )
    .unwrap();
    std::fs::write(
        p.join("base.ts"),
        r#"
import {Directive, contentChild} from '@angular/core';
import {Grand} from './grand';
@Directive({}) export class Base extends Grand {
  projected = contentChild('slot');
  shadowed = 0;
}
"#,
    )
    .unwrap();
    std::fs::write(
        p.join("app.ts"),
        r#"
import {Component, Directive} from '@angular/core';
import {Base} from './base';
@Component({selector:'normal-host', template:''})
export class Normal extends Base {}
@Directive({}) export class LoopA extends LoopB {}
@Directive({}) export class LoopB extends LoopA {}
"#,
    )
    .unwrap();
    for file in ["grand.ts", "base.ts", "app.ts"] {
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
    let result = forward("Component", "Normal");
    let edges: Vec<_> = result["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|edge| edge["object"]["entity_type"] == "QueryField")
        .collect();
    assert_eq!(edges.len(), 3, "{result}");
    let item = edges
        .iter()
        .find(|edge| edge["object"]["name"] == "item")
        .unwrap();
    let inheritance = &item["evidence"]["inheritance"];
    assert_eq!(inheritance["declared_by"]["name"], "Grand");
    assert_eq!(inheritance["path"].as_array().unwrap().len(), 2);
    assert_eq!(inheritance["path"][0]["owner"]["name"], "Normal");
    assert_eq!(inheritance["path"][0]["base"]["name"], "Base");
    assert_eq!(inheritance["path"][1]["base"]["name"], "Grand");
    let qualified = &edges
        .iter()
        .find(|edge| edge["object"]["name"] == "qualified")
        .unwrap()["evidence"];
    assert_eq!(qualified["locator"]["reason"], "locator_binding_unresolved");
    assert_eq!(qualified["inheritance"], *inheritance);
    assert_eq!(qualified["static"]["value"], false);
    assert!(qualified.get("template_occurrences").is_none());
    assert!(
        result["query_inheritance_diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["code"] == "derived_member_shadows_query"
                && entry["member"] == "shadowed")
    );
    let cycle = forward("Directive", "LoopA");
    assert!(
        cycle["query_inheritance_diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["code"] == "base_cycle"),
        "{cycle}"
    );
}

#[test]
fn angular_query_inheritance_preserves_origin_and_refuses_overrides() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        format!("{APIS}\nexport declare const ViewChild: any; export declare const contentChild: any; export declare const Directive: any;"),
    ).unwrap();
    let base = p.join("base.ts");
    let base_source = r#"
import {Directive, ViewChild, contentChild} from '@angular/core';
export class Target {}
@Directive({}) export class Base {
  @ViewChild(Target) item!: Target;
  projected = contentChild('slot');
}
"#;
    std::fs::write(&base, base_source).unwrap();
    std::fs::write(
        p.join("app.ts"),
        r#"
import {Component} from '@angular/core';
import {Base as Parent} from './base';
@Component({selector:'normal-child', template:''})
export class Normal extends Parent {}
@Component({selector:'override-child', template:''})
export class Overrides extends Parent { item = 1; }
@Component({selector:'unknown-child', template:''})
export class Unresolved extends choose(Parent) {}
"#,
    )
    .unwrap();
    let publish = |file| {
        query(
            &state,
            p,
            json!({
                "type":"entities_in_file","file_path":p.join(file),"fidelity":"high"
            }),
        )
    };
    publish("base.ts");
    publish("app.ts");
    let forward = |name| {
        query(
            &state,
            p,
            json!({
                "type":"forward_edges","domain":"angular","entity_type":"Component","name":name
            }),
        )
    };
    let normal = forward("Normal");
    let edges: Vec<_> = normal["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|edge| edge["object"]["entity_type"] == "QueryField")
        .collect();
    assert_eq!(edges.len(), 2, "{normal}");
    for edge in edges {
        assert_eq!(edge["subject"]["name"], "Normal");
        assert_eq!(
            edge["evidence"]["inheritance"]["declared_by"]["name"],
            "Base"
        );
        assert!(
            edge["object"]["file"]
                .as_str()
                .unwrap()
                .ends_with("base.ts")
        );
        assert!(edge["evidence"]["inheritance"]["base_reference_span"]["start_byte"].is_u64());
    }
    let overridden = forward("Overrides");
    assert!(
        overridden["edges"].as_array().unwrap().iter().all(|edge| {
            edge["object"]["entity_type"] != "QueryField" || edge["object"]["name"] != "item"
        }),
        "{overridden}"
    );
    assert_eq!(
        overridden["query_inheritance_diagnostics"][0]["code"],
        "derived_member_shadows_query"
    );
    let unresolved = forward("Unresolved");
    assert_eq!(
        unresolved["query_inheritance_diagnostics"][0]["code"],
        "base_identity_unresolved"
    );
    assert_eq!(unresolved["coverage"]["source_complete"], false);
    std::fs::write(base, base_source.replace("@ViewChild(Target) ", "")).unwrap();
    let changed = forward("Normal");
    assert!(
        changed["edges"].as_array().unwrap().iter().all(|edge| {
            edge["object"]["entity_type"] != "QueryField" || edge["object"]["name"] != "item"
        }),
        "{changed}"
    );
}
