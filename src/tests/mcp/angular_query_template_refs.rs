use super::*;

#[test]
fn angular_query_template_refs_use_the_exact_inline_owner() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let source = r##"
import {Component, Directive, viewChild, contentChild, ViewChild} from '@angular/core';
@Directive({}) export class Base {
  @ViewChild('panel') inherited!: unknown;
}
@Component({selector:'test-first', template:'<div #panel></div><div #dup></div><div #dup></div>'})
export class First extends Base {
  direct = viewChild('panel');
  competing = viewChild('dup');
  projected = contentChild('panel');
}
@Component({selector:'test-second', template:'<!-- <div #panel></div> --><div data-ref="#panel"></div>'})
export class Second extends Base {
  direct = viewChild('panel');
}
"##;
    let path = root.path();
    install_apis(path);
    publish(&state, path, source);
    let first = forward(&state, path, "First");
    let direct = reference(&first, "direct");
    let inherited = reference(&first, "inherited");
    assert_eq!(direct["state"], "established", "{first}");
    assert_eq!(direct, inherited);
    let start = direct["span"]["start_byte"].as_u64().unwrap() as usize;
    let end = direct["span"]["end_byte"].as_u64().unwrap() as usize;
    assert_eq!(start, source.find("#panel").unwrap());
    assert_eq!(&source[start..end], "#panel");
    assert_eq!(
        direct["source_hash"],
        crate::cache::content_hash(source.as_bytes())
    );
    assert_eq!(
        reference(&first, "competing")["reason"],
        "competing_references"
    );
    assert!(reference(&first, "projected").is_null());
    let second = forward(&state, path, "Second");
    for member in ["direct", "inherited"] {
        assert_eq!(
            reference(&second, member)["reason"],
            "reference_not_observed",
            "{second}"
        );
    }
}

#[test]
fn angular_query_template_refs_read_current_external_source() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let path = root.path();
    install_apis(path);
    let html = "<div #panel></div>";
    std::fs::write(path.join("view.html"), html).unwrap();
    publish(
        &state,
        path,
        r#"
import {Component, viewChild} from '@angular/core';
@Component({selector:'test-external', templateUrl:'./view.html'})
export class External { panel = viewChild('panel'); }
"#,
    );
    let before = forward(&state, path, "External");
    let proof = reference(&before, "panel");
    assert_eq!(proof["state"], "established", "{before}");
    assert_eq!(proof["span"]["start_byte"], html.find("#panel").unwrap());
    assert_eq!(
        proof["source_hash"],
        crate::cache::content_hash(html.as_bytes())
    );

    std::fs::write(path.join("view.html"), "<div #other></div>").unwrap();
    let after = forward(&state, path, "External");
    let missing = reference(&after, "panel");
    assert_eq!(missing["state"], "unresolved", "{after}");
    assert_eq!(missing["reason"], "reference_not_observed", "{after}");

    let moved_html = "<div #other></div>\n<section #panel></section>";
    std::fs::write(path.join("view.html"), moved_html).unwrap();
    let restored = forward(&state, path, "External");
    let moved = reference(&restored, "panel");
    assert_eq!(moved["state"], "established", "{restored}");
    assert_eq!(moved["template"], proof["template"]);
    assert_eq!(
        moved["span"]["start_byte"],
        moved_html.find("#panel").unwrap(),
        "{restored}"
    );
    assert_eq!(
        moved["source_hash"],
        crate::cache::content_hash(moved_html.as_bytes()),
        "{restored}"
    );
}

#[test]
fn angular_query_template_refs_keep_non_bindable_host_and_skip_descendants() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let path = root.path();
    install_apis(path);
    let html = "<div ngNonBindable #host><span #sample #panel></span></div><div #panel></div>";
    std::fs::write(path.join("view.html"), html).unwrap();
    publish(
        &state,
        path,
        r#"
import {Component, viewChild} from '@angular/core';
@Component({selector:'test-non-bindable', templateUrl:'./view.html'})
export class Example {
  host = viewChild('host');
  sample = viewChild('sample');
  panel = viewChild('panel');
}
"#,
    );
    let result = forward(&state, path, "Example");
    assert_eq!(
        reference(&result, "host")["state"],
        "established",
        "{result}"
    );
    assert_eq!(
        reference(&result, "sample")["reason"],
        "reference_not_observed"
    );
    let panel = reference(&result, "panel");
    assert_eq!(panel["state"], "established", "{result}");
    assert_eq!(panel["span"]["start_byte"], html.rfind("#panel").unwrap());
}

#[test]
fn angular_query_template_refs_ignore_unrelated_metadata_shorthand() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let path = root.path();
    install_apis(path);
    publish(
        &state,
        path,
        r#"
import {Component, viewChild} from '@angular/core';
const imports = [];
const template = '<div #other></div>';
@Component({selector:'test-shorthand', standalone:true, imports, template:'<div #panel></div>'})
export class Supported { panel = viewChild('panel'); }
@Component({selector:'test-competing', template:'<div #panel></div>', template})
export class Competing { panel = viewChild('panel'); }
"#,
    );
    let supported = forward(&state, path, "Supported");
    assert_eq!(
        reference(&supported, "panel")["state"],
        "established",
        "{supported}"
    );
    let competing = forward(&state, path, "Competing");
    assert_eq!(
        reference(&competing, "panel")["reason"],
        "template_ownership_unresolved",
        "{competing}"
    );
}

#[test]
fn angular_query_template_refs_keep_shared_external_owners_independent() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let path = root.path();
    install_apis(path);
    let html = "<section #first></section><section #second></section>";
    std::fs::write(path.join("shared.html"), html).unwrap();
    publish(
        &state,
        path,
        r#"
import {Component, viewChild} from '@angular/core';
@Component({selector:'test-first', templateUrl:'./shared.html'})
export class First { panel = viewChild('first'); }
@Component({selector:'test-second', templateUrl:'./shared.html'})
export class Second { panel = viewChild('second'); }
"#,
    );
    let first = forward(&state, path, "First");
    let second = forward(&state, path, "Second");
    let first = reference(&first, "panel");
    let second = reference(&second, "panel");
    assert_eq!(first["state"], "established");
    assert_eq!(second["state"], "established");
    for key in ["template", "file", "source_hash"] {
        assert_eq!(first[key], second[key]);
    }
    assert_eq!(first["span"]["start_byte"], html.find("#first").unwrap());
    assert_eq!(second["span"]["start_byte"], html.find("#second").unwrap());
}

fn install_apis(path: &Path) {
    std::fs::write(
        path.join("node_modules/@angular/core/index.d.ts"),
        format!("{APIS}\nexport declare const Directive: any, viewChild: any, viewChildren: any, contentChild: any, ViewChild: any, ViewChildren: any;"),
    ).unwrap();
}

fn publish(state: &crate::mcp::McpState, path: &Path, source: &str) {
    let file = path.join("app.ts");
    std::fs::write(&file, source).unwrap();
    query(
        state,
        path,
        json!({"type":"entities_in_file","file_path":file,"fidelity":"high"}),
    );
}

fn forward(state: &crate::mcp::McpState, path: &Path, name: &str) -> Value {
    query(
        state,
        path,
        json!({
            "type":"forward_edges","domain":"angular","entity_type":"Component","name":name,
        }),
    )
}

fn reference<'a>(result: &'a Value, member: &str) -> &'a Value {
    &query_evidence(result, member)["template_reference"]
}

fn query_evidence<'a>(result: &'a Value, member: &str) -> &'a Value {
    &result["edges"]
        .as_array()
        .unwrap()
        .iter()
        .find(|edge| {
            edge["object"]["entity_type"] == "QueryField" && edge["object"]["name"] == member
        })
        .unwrap_or_else(|| panic!("{member}: {result}"))["evidence"]
}

#[test]
fn angular_query_template_associations_join_exact_owner_and_locator() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    install_apis(p);
    let child = r#"
import {Component} from '@angular/core';
@Component({selector:'visible-child', standalone:true, template:''})
export class Child {}
"#;
    for name in ["visible.ts", "other.ts"] {
        let file = p.join(name);
        std::fs::write(&file, child).unwrap();
        query(
            &state,
            p,
            json!({"type":"entities_in_file","file_path":file,"fidelity":"high"}),
        );
    }
    let html = r#"@if (show) { <visible-child #shown accent></visible-child> }
@for (item of items; track item) { <visible-child accent></visible-child> }
<conflict-child></conflict-child><unknown-child></unknown-child>"#;
    let template = p.join("shared.html");
    std::fs::write(&template, html).unwrap();
    publish(
        &state,
        p,
        r#"
import {Component, Directive, viewChild, viewChildren, contentChild, ViewChild, ViewChildren} from '@angular/core';
import {Child as Visible} from './visible';
import {Child as Other} from './other';
@Directive({selector:'visible-child[accent]', standalone:true}) export class Highlight {}
@Component({selector:'conflict-child', standalone:true, template:''}) export class ConflictA {}
@Component({selector:'conflict-child', standalone:true, template:''}) export class ConflictB {}
@Directive({}) export class Base { @ViewChild(Visible) inherited!: unknown; }
@Component({selector:'first-host', standalone:true, imports:[Visible, Highlight, ConflictA, ConflictB], templateUrl:'./shared.html'})
export class First extends Base {
  required = viewChild.required(Visible, {read: Highlight});
  plural = viewChildren(Visible);
  @ViewChildren(Highlight) directives!: unknown;
  direct = viewChild(Visible);
  foreign = viewChild(Other);
  conflict = viewChild(ConflictA);
  content = contentChild(Visible);
  written = viewChild('shown');
}
@Component({selector:'second-host', standalone:true, imports:[Other], templateUrl:'./shared.html'})
export class Second {
  visible = viewChild(Visible);
  other = viewChild(Other);
}
@Component({selector:'inline-host', standalone:true, imports:[Visible], template:'<visible-child></visible-child>'})
export class Inline { direct = viewChild(Visible); }
"#,
    );
    let first = forward(&state, p, "First");
    let association = &query_evidence(&first, "direct")["template_occurrences"];
    assert_eq!(association["state"], "observed", "{first}");
    assert_eq!(association["exhaustive"], false);
    assert_eq!(association["declaration"]["name"], "Child");
    assert!(
        association["declaration"]["file"]
            .as_str()
            .unwrap()
            .ends_with("visible.ts")
    );
    assert!(
        association["source"]["file"]
            .as_str()
            .unwrap()
            .ends_with("shared.html")
    );
    assert_eq!(
        association["source"]["source_hash"],
        crate::cache::content_hash(html.as_bytes())
    );
    let occurrences = association["occurrences"].as_array().unwrap();
    assert_eq!(occurrences.len(), 2);
    for (occurrence, kind) in occurrences.iter().zip(["If", "For"]) {
        assert_eq!(occurrence["written_selector"], "visible-child");
        assert_eq!(occurrence["control_ancestry"][0]["kind"], kind);
    }
    for member in ["required", "plural", "inherited"] {
        assert_eq!(
            query_evidence(&first, member)["template_occurrences"],
            *association
        );
    }
    assert_eq!(
        query_evidence(&first, "inherited")["inheritance"]["declared_by"]["name"],
        "Base"
    );
    assert_eq!(
        query_evidence(&first, "required")["read_token"]["name"],
        "Highlight"
    );
    let directive = &query_evidence(&first, "directives")["template_occurrences"];
    assert_eq!(directive["declaration"]["name"], "Highlight");
    let directive_occurrences = directive["occurrences"].as_array().unwrap();
    assert_eq!(directive_occurrences.len(), occurrences.len());
    for (directive, component) in directive_occurrences.iter().zip(occurrences) {
        assert_eq!(directive["written_selector"], "visible-child[accent]");
        assert_eq!(directive["span"], component["span"]);
        assert_eq!(directive["control_ancestry"], component["control_ancestry"]);
    }
    for member in ["foreign", "conflict", "content", "written"] {
        assert!(
            query_evidence(&first, member)
                .get("template_occurrences")
                .is_none()
        );
    }
    assert_eq!(reference(&first, "written")["state"], "established");

    let second = forward(&state, p, "Second");
    assert!(
        query_evidence(&second, "visible")
            .get("template_occurrences")
            .is_none()
    );
    let other = &query_evidence(&second, "other")["template_occurrences"];
    assert_eq!(other["template"], association["template"]);
    assert!(
        other["declaration"]["file"]
            .as_str()
            .unwrap()
            .ends_with("other.ts")
    );
    let inline = forward(&state, p, "Inline");
    let inline = &query_evidence(&inline, "direct")["template_occurrences"];
    assert_eq!(inline["state"], "observed");
    assert!(
        inline["source"]["file"]
            .as_str()
            .unwrap()
            .ends_with("app.ts")
    );
    assert_eq!(inline["source"]["span_basis"], "template");
    assert_eq!(inline["occurrences"][0]["span"]["start_byte"], 0);
    assert_ne!(
        inline["source"]["template_hash"],
        inline["source"]["source_hash"]
    );

    let changed_html = "<visible-child #shown></visible-child>";
    std::fs::write(&template, changed_html).unwrap();
    let changed = forward(&state, p, "First");
    let changed = &query_evidence(&changed, "direct")["template_occurrences"];
    assert_eq!(changed["occurrences"].as_array().unwrap().len(), 1);
    assert_eq!(
        changed["source"]["source_hash"],
        crate::cache::content_hash(changed_html.as_bytes())
    );

    std::fs::write(
        p.join("visible.ts"),
        child.replace("visible-child", "retired-child"),
    )
    .unwrap();
    let retired = forward(&state, p, "First");
    assert!(
        retired["edges"].as_array().unwrap().iter().all(|edge| {
            edge["object"]["name"] != "direct"
                || edge["evidence"].get("template_occurrences").is_none()
        }),
        "{retired}"
    );
}
