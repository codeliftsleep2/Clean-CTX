use super::*;

const DECLARATIONS: &str = r#"
import {Component, Directive, NgModule} from '@angular/core';
const host = {'[attr.role]': '"note"'};
@Component({selector:'visible-child', standalone:true, template:''}) export class Child {}
@Component({selector:'visible-child', standalone:true, template:''}) export class Unrelated {}
@Directive({selector:'visible-child', standalone:true}) export class First {}
@Directive({selector:'visible-child', standalone:true, host}) export class Second {}
@Component({selector:'local-child', template:''}) export class Local {}
@NgModule({imports:[Child,First,Second], declarations:[Local], exports:[Child,First,Second,Local]})
export class Inner {}
@NgModule({exports:[Inner]}) export class Shared {}
@NgModule({imports:[Inner,Shared], exports:[Inner,Shared]}) export class Outer {}
"#;

fn publish_visibility(state: &crate::mcp::McpState, root: &Path, version: &str, files: &[&Path]) {
    crate::tests::angular_authority_fixture::install(root);
    std::fs::write(
        root.join("node_modules/@angular/core/package.json"),
        json!({"name":"@angular/core","version":version,"types":"index.d.ts"}).to_string(),
    )
    .unwrap();
    let api = root.join("node_modules/@angular/core/index.d.ts");
    let source = std::fs::read_to_string(&api).unwrap();
    std::fs::write(
        api,
        format!("{source}\nexport declare function Directive(metadata: unknown): any;\nexport declare function NgModule(metadata: unknown): any;\nexport declare function Pipe(metadata: unknown): any;\n"),
    )
    .unwrap();
    for file in files {
        let response = call(
            state,
            "provide_code_context",
            json!({
                "workspaceRoot": root, "filePath": file, "fidelity": "edit",
            }),
        );
        assert!(response.get("error").is_none(), "{response}");
    }
}

#[test]
fn angular_template_visibility_standalone_and_module_composition_reach_public_edges() {
    let _serial = crate::protocol::handler_response_serial();
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("scope.ts");
    std::fs::write(
        &file,
        format!(
            "{DECLARATIONS}\n{}",
            r#"
@Component({selector:'standalone-host', standalone:true, imports:[Outer], template:'<visible-child></visible-child><local-child></local-child>'})
export class StandaloneHost {}
@Component({selector:'direct-host', standalone:true, imports:[Child], template:'<visible-child></visible-child>'})
export class DirectHost {}
const exactImports = [Child];
@Component({selector:'alias-host', standalone:true, imports:[...exactImports], template:'<visible-child></visible-child>'})
export class AliasHost {}
let mutableImports = [Child];
@Component({selector:'mutable-host', standalone:true, imports:[...mutableImports], template:'<visible-child></visible-child>'})
export class MutableHost {}
@Component({selector:'module-host', template:'<visible-child></visible-child><local-child></local-child><internal-peer></internal-peer>'})
export class ModuleHost {}
@Component({selector:'internal-peer', template:''}) export class InternalPeer {}
@NgModule({imports:[Outer], declarations:[ModuleHost,InternalPeer]}) export class HostModule {}
@Component({selector:'conflict-host', standalone:true, imports:[Child,Unrelated], template:'<visible-child></visible-child>'})
export class ConflictHost {}
@Component({selector:'excluded-host', standalone:true, imports:[], template:'<visible-child></visible-child>'})
export class ExcludedHost {}
"#
        ),
    )
    .unwrap();
    let state = state();
    publish_visibility(&state, root.path(), "15.2.0", &[&file]);
    for owner in ["StandaloneHost", "ModuleHost", "DirectHost"] {
        let result = query(&state, root.path(), "Component", owner);
        let children = relation_edges(&result, "UsesComponent");
        let names: Vec<_> = children
            .iter()
            .map(|edge| edge["object"]["name"].as_str().unwrap())
            .collect();
        let expected = match owner {
            "ModuleHost" => vec!["Child", "Local", "InternalPeer"],
            "StandaloneHost" => vec!["Child", "Local"],
            _ => vec!["Child"],
        };
        assert_eq!(names, expected, "{result}");
        let directives = relation_edges(&result, "UsesDirective");
        assert_eq!(
            directives.len(),
            if owner == "DirectHost" { 0 } else { 2 },
            "{result}"
        );
    }
    let reverse = reverse_query(&state, root.path(), "Directive", "Second");
    assert_eq!(
        relation_edges(&reverse, "UsesDirective").len(),
        2,
        "{reverse}"
    );

    let alias = query(&state, root.path(), "Component", "AliasHost");
    let edges = relation_edges(&alias, "UsesComponent");
    assert_eq!(edges.len(), 1, "{alias}");
    assert_eq!(edges[0]["object"]["name"], "Child", "{alias}");
    let mutable = query(&state, root.path(), "Component", "MutableHost");
    assert!(
        relation_edges(&mutable, "UsesComponent").is_empty(),
        "{mutable}"
    );

    for (owner, status, visibility) in [
        ("ConflictHost", "ambiguous", "established"),
        ("ExcludedHost", "unresolved", "excluded"),
    ] {
        let result = query(
            &state,
            root.path(),
            "Template",
            &inline_identity(&file, owner),
        );
        let selectors = relation_edges(&result, "UsesSelector");
        assert_eq!(
            selectors[0]["evidence"]["resolution"]["status"], status,
            "{result}"
        );
        assert_eq!(
            selectors[0]["evidence"]["resolution"]["visibility"], visibility,
            "{result}"
        );
        let owner_result = query(&state, root.path(), "Component", owner);
        assert!(
            relation_edges(&owner_result, "UsesComponent").is_empty(),
            "{owner_result}"
        );
    }
}

#[test]
fn angular_template_visibility_unresolved_cycles_and_changed_contributors_refuse_component_use() {
    let _serial = crate::protocol::handler_response_serial();
    let root = tempfile::tempdir().unwrap();
    let child = root.path().join("child.ts");
    write_component(
        &child,
        "Child",
        "visible-child",
        "standalone:true, template:''",
    );
    let file = root.path().join("scope.ts");
    std::fs::write(
        &file,
        r#"
import {Component, NgModule} from '@angular/core';
import {Child} from './child';
@NgModule({exports:[CycleB]}) export class CycleA {}
@NgModule({exports:[CycleA]}) export class CycleB {}
@Component({selector:'cycle-host', standalone:true, imports:[Child,CycleA], template:'<visible-child/>'})
export class CycleHost {}
@Component({selector:'unknown-host', standalone:true, imports:[Child,unknown()], template:'<visible-child/>'})
export class UnknownHost {}
@Component({selector:'current-host', standalone:true, imports:[Child], template:'<visible-child/>'})
export class CurrentHost {}
"#,
    )
    .unwrap();
    let state = state();
    publish_visibility(&state, root.path(), "20.0.0", &[&child, &file]);
    for owner in ["CycleHost", "UnknownHost"] {
        let result = query(&state, root.path(), "Component", owner);
        assert!(
            relation_edges(&result, "UsesComponent").is_empty(),
            "{result}"
        );
        assert_eq!(result["coverage"]["source_complete"], false, "{result}");
    }
    let current = query(&state, root.path(), "Component", "CurrentHost");
    assert_eq!(
        relation_edges(&current, "UsesComponent").len(),
        1,
        "{current}"
    );
    write_component(
        &child,
        "Child",
        "changed-child",
        "standalone:true, template:''",
    );
    let changed = query(&state, root.path(), "Component", "CurrentHost");
    assert!(
        relation_edges(&changed, "UsesComponent").is_empty(),
        "{changed}"
    );
}

#[test]
fn angular_template_visibility_preserves_neutral_non_bindable_occurrences() {
    let _serial = crate::protocol::handler_response_serial();
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("scope.ts");
    let html = "<visible-child ngNonBindable><visible-child></visible-child></visible-child><visible-child></visible-child>";
    std::fs::write(root.path().join("scope.html"), html).unwrap();
    std::fs::write(
        &file,
        r#"
import {Component} from '@angular/core';
@Component({selector:'visible-child', standalone:true, template:''}) export class Child {}
@Component({selector:'test-host', standalone:true, imports:[Child], templateUrl:'./scope.html'})
export class Host {}
"#,
    )
    .unwrap();
    let state = state();
    publish_visibility(&state, root.path(), "20.0.0", &[&file]);
    let template = query(
        &state,
        root.path(),
        "Template",
        &canonical(&root.path().join("scope.html")),
    );
    let neutral = relation_edges(&template, "UsesSelector");
    assert_eq!(neutral.len(), 3, "{template}");
    let spans = opening_spans(html, "<visible-child");
    for (edge, span) in neutral.iter().zip(spans.iter().copied()) {
        assert_occurrence(edge, span);
    }
    assert_eq!(neutral[1]["evidence"]["resolution"]["status"], "incomplete");
    let owner = query(&state, root.path(), "Component", "Host");
    let typed = relation_edges(&owner, "UsesComponent");
    assert_eq!(typed.len(), 2, "{owner}");
    assert_occurrence(typed[0], spans[0]);
    assert_occurrence(typed[1], spans[2]);
}

#[test]
fn angular_template_visibility_reaches_exact_pipe_occurrences() {
    let _serial = crate::protocol::handler_response_serial();
    let root = tempfile::tempdir().unwrap();
    let p = root.path();
    let file = p.join("pipe-owners.ts");
    let template = p.join("shared.html");
    let html = r#"@if (modern) {
<div *ngIf="legacy" [title]="value | format" bind-id="value | format">{{ value | format:'a|b' | format }}</div>
}
{{ value || fallback }} {{ 'value | format' }}
<div ngNonBindable>{{ value | format }}</div>"#;
    std::fs::write(&template, html).unwrap();
    std::fs::write(&file, r#"
import {Component, Pipe} from '@angular/core';
@Pipe({name:'format', standalone:true}) export class Formatter {}
@Pipe({name:'format', standalone:true}) export class OtherFormatter {}
@Component({selector:'pipe-host', standalone:true, imports:[Formatter], templateUrl:'./shared.html'})
export class Host {}
@Component({selector:'pipe-conflict', standalone:true, imports:[Formatter,OtherFormatter], templateUrl:'./shared.html'})
export class Conflict {}
@Component({selector:'pipe-excluded', standalone:true, imports:[OtherFormatter], templateUrl:'./shared.html'})
export class OtherHost {}
"#).unwrap();
    let state = state();
    publish_visibility(&state, p, "20.0.0", &[&file]);
    let result = query(&state, p, "Component", "Host");
    let uses = relation_edges(&result, "UsesPipe");
    assert_eq!(uses.len(), 4, "{result}");
    for edge in &uses {
        assert_eq!(edge["object"]["name"], "Formatter");
        let evidence = &edge["evidence"];
        let occurrence = &evidence["pipe_occurrence"];
        let start = occurrence["span"]["start_byte"].as_u64().unwrap() as usize;
        let end = occurrence["span"]["end_byte"].as_u64().unwrap() as usize;
        assert_eq!(&html[start..end], "format");
        assert!(
            occurrence["control_ancestry"]
                .as_array()
                .unwrap()
                .iter()
                .any(|frame| frame["syntax"] == "Legacy")
        );
        assert!(
            occurrence["control_ancestry"]
                .as_array()
                .unwrap()
                .iter()
                .any(|frame| frame["syntax"] == "Modern")
        );
        assert_eq!(
            evidence["source"]["source_hash"],
            crate::cache::content_hash(html.as_bytes())
        );
    }
    let conflict = query(&state, p, "Component", "Conflict");
    assert!(
        relation_edges(&conflict, "UsesPipe").is_empty(),
        "{conflict}"
    );
    assert!(
        conflict["template_diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["code"] == "pipe_ambiguous")
    );
    let other = query(&state, p, "Component", "OtherHost");
    let other_uses = relation_edges(&other, "UsesPipe");
    assert_eq!(other_uses.len(), 4, "{other}");
    assert!(
        other_uses
            .iter()
            .all(|edge| edge["object"]["name"] == "OtherFormatter")
    );
    let reverse = reverse_query(&state, p, "Pipe", "Formatter");
    let reverse_uses = relation_edges(&reverse, "UsesPipe");
    assert_eq!(reverse_uses.len(), 4, "{reverse}");
    assert!(
        reverse_uses
            .iter()
            .all(|edge| edge["subject"]["name"] == "Host")
    );
    std::fs::write(&template, "{{ value }}").unwrap();
    let changed = query(&state, p, "Component", "Host");
    assert!(relation_edges(&changed, "UsesPipe").is_empty(), "{changed}");
}

#[test]
fn angular_template_visibility_matches_only_owner_visible_static_attributes() {
    let _serial = crate::protocol::handler_response_serial();
    let root = tempfile::tempdir().unwrap();
    let p = root.path();
    let file = p.join("owners.ts");
    let template = p.join("shared.html");
    let html = r#"@if (modern) { <button focusMark="on" *ngIf="legacy"></button> }
<visible-child focusMark></visible-child>
<button [focusMark]="value"></button>
<button focusMark="{{ value }}"></button>
{{ '<button focusMark></button>' }}
<div ngNonBindable><button focusMark></button></div>"#;
    std::fs::write(&template, html).unwrap();
    std::fs::write(&file, r#"
import {Component, Directive} from '@angular/core';
@Directive({selector:'[focusMark]', standalone:true}) export class First {}
@Directive({selector:'[focusMark]', standalone:true}) export class Second {}
@Directive({selector:'[focusMark]', standalone:true}) export class Unrelated {}
@Component({selector:'visible-child', standalone:true, template:''}) export class Child {}
@Component({selector:'first-host', standalone:true, imports:[First,Second,Child], templateUrl:'./shared.html'})
export class FirstHost {}
@Component({selector:'other-host', standalone:true, imports:[Child], templateUrl:'./shared.html'})
export class OtherHost {}
"#).unwrap();
    let state = state();
    publish_visibility(&state, p, "20.0.0", &[&file]);

    let first = query(&state, p, "Component", "FirstHost");
    let directives = relation_edges(&first, "UsesDirective");
    assert_eq!(directives.len(), 6, "{first}");
    let start = html.find("focusMark=\"on\"").unwrap();
    let first_span = (start, start + "focusMark=\"on\"".len());
    let start = html.find("<visible-child focusMark").unwrap() + "<visible-child ".len();
    let second_span = (start, start + "focusMark".len());
    let start = html.find("[focusMark]=\"value\"").unwrap();
    let bound_span = (start, start + "[focusMark]=\"value\"".len());
    for (matches, span) in directives
        .chunks_exact(2)
        .zip([first_span, second_span, bound_span])
    {
        let names: std::collections::BTreeSet<_> = matches
            .iter()
            .map(|edge| edge["object"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, std::collections::BTreeSet::from(["First", "Second"]));
        for edge in matches {
            assert_occurrence(edge, span);
            assert_eq!(
                edge["evidence"]["template_occurrence"]["written_selector"],
                "[focusMark]"
            );
        }
    }
    assert!(ancestry_has(directives[0], "Modern", "If", "modern"));
    assert!(ancestry_has(directives[0], "Legacy", "If", "legacy"));
    assert_eq!(relation_edges(&first, "UsesComponent").len(), 1, "{first}");
    let other = query(&state, p, "Component", "OtherHost");
    assert!(
        relation_edges(&other, "UsesDirective").is_empty(),
        "{other}"
    );
    assert_eq!(relation_edges(&other, "UsesComponent").len(), 1);
    let reverse = reverse_query(&state, p, "Directive", "First");
    assert_eq!(
        relation_edges(&reverse, "UsesDirective").len(),
        3,
        "{reverse}"
    );

    let shared = query(&state, p, "Template", &canonical(&template));
    let attributes: Vec<_> = relation_edges(&shared, "UsesSelector")
        .into_iter()
        .filter(|edge| edge["object"]["name"] == "[focusMark]")
        .collect();
    assert_eq!(attributes.len(), 5, "{shared}");
    for occurrence in &attributes[3..] {
        assert_eq!(occurrence["evidence"]["resolution"]["status"], "incomplete");
    }

    std::fs::write(&template, "<visible-child></visible-child>").unwrap();
    let changed = query(&state, p, "Component", "FirstHost");
    assert!(
        relation_edges(&changed, "UsesDirective").is_empty(),
        "{changed}"
    );
    assert_eq!(relation_edges(&changed, "UsesComponent").len(), 1);
}

#[test]
fn angular_template_visibility_matches_selector_patterns_and_element_conflicts() {
    let _serial = crate::protocol::handler_response_serial();
    let root = tempfile::tempdir().unwrap();
    let p = root.path();
    let file = p.join("patterns.ts");
    std::fs::write(
        p.join("patterns.html"),
        r#"
<card-box class="accent" role="Primary" [focusMark]="value"></card-box>
<button class="accent" role="primary" [(focusMark)]="value"></button>
<button class="accent" role="primary" [disabled]="gone" bind-focusMark="value"></button>
<button class="accent" [role]="value"></button>
<button class="accent" role="secondary"></button>
<button class="plain" role="primary"></button>
<card-box></card-box>
"#,
    )
    .unwrap();
    std::fs::write(&file, r#"
import {Component, Directive} from '@angular/core';
@Directive({selector:'[focusMark]', standalone:true}) export class Focus {}
@Directive({selector:'.accent', standalone:true}) export class Accent {}
@Directive({selector:'[role=primary]', standalone:true}) export class Role {}
@Directive({selector:'button.accent[role=primary]:not([disabled]), card-box.accent', standalone:true})
export class Compound {}
@Directive({selector:'.accent, [focusMark]', standalone:true}) export class Either {}
@Directive({selector:'button', standalone:true}) export class NativeTag {}
@Directive({selector:':not([disabled])', standalone:true}) export class Enabled {}
@Component({selector:'card-box', standalone:true, template:''}) export class Card {}
@Component({selector:'card-box.accent', standalone:true, template:''}) export class CompetingCard {}
@Component({selector:'pattern-host', standalone:true,
  imports:[Focus,Accent,Role,Compound,Either,NativeTag,Enabled,Card,CompetingCard], templateUrl:'./patterns.html'})
export class Host {}
"#).unwrap();
    let state = state();
    publish_visibility(&state, p, "20.0.0", &[&file]);
    let result = query(&state, p, "Component", "Host");
    let directives = relation_edges(&result, "UsesDirective");
    for (name, count) in [
        ("Focus", 3),
        ("Accent", 5),
        ("Role", 4),
        ("Compound", 2),
        ("Either", 5),
        ("NativeTag", 5),
        ("Enabled", 6),
    ] {
        assert_eq!(
            directives
                .iter()
                .filter(|edge| edge["object"]["name"] == name)
                .count(),
            count,
            "{name}: {result}"
        );
    }
    let components = relation_edges(&result, "UsesComponent");
    assert_eq!(components.len(), 1, "{result}");
    assert_eq!(components[0]["object"]["name"], "Card");
    let neutral = query(&state, p, "Template", &canonical(&p.join("patterns.html")));
    let occurrences = relation_edges(&neutral, "UsesSelector");
    assert!(
        occurrences
            .iter()
            .any(|edge| edge["object"]["name"] == "[role=primary]"
                && edge["evidence"]["resolution"]["status"] == "incomplete"),
        "{neutral}"
    );
    for selector in ["card-box", "card-box.accent"] {
        assert!(
            occurrences
                .iter()
                .any(|edge| edge["object"]["name"] == selector
                    && edge["evidence"]["resolution"]["status"] == "ambiguous"),
            "{neutral}"
        );
    }
}

#[test]
fn angular_template_visibility_shared_external_template_refines_each_owner_independently() {
    let _serial = crate::protocol::handler_response_serial();
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("owners.ts");
    let template = root.path().join("shared.html");
    let html = r#"@if (modern) { <shared-child *ngIf="legacy"></shared-child> }"#;
    std::fs::write(&template, html).unwrap();
    std::fs::write(
        &file,
        r#"
import {Component} from '@angular/core';
@Component({selector:'shared-child', standalone:true, template:''}) export class FirstChild {}
@Component({selector:'shared-child', standalone:true, template:''}) export class SecondChild {}
@Component({selector:'first-host', standalone:true, imports:[FirstChild], templateUrl:'./shared.html'})
export class FirstHost {}
@Component({selector:'second-host', standalone:true, imports:[SecondChild], templateUrl:'./shared.html'})
export class SecondHost {}
"#,
    )
    .unwrap();
    let state = state();
    publish_visibility(&state, root.path(), "20.0.0", &[&file]);
    let shared = query(&state, root.path(), "Template", &canonical(&template));
    let neutral = relation_edges(&shared, "UsesSelector");
    assert_eq!(neutral.len(), 2, "{shared}");
    let span = opening_spans(html, "<shared-child")[0];
    for (owner, child) in [("FirstHost", "FirstChild"), ("SecondHost", "SecondChild")] {
        let written = neutral
            .iter()
            .find(|edge| edge["evidence"]["resolution"]["owner"]["name"] == owner)
            .unwrap();
        assert_occurrence(written, span);
        assert!(ancestry_has(written, "Modern", "If", "modern"));
        assert!(ancestry_has(written, "Legacy", "If", "legacy"));
        assert_eq!(
            written["evidence"]["resolution"]["candidates"][0]["name"],
            child
        );
        let result = query(&state, root.path(), "Component", owner);
        let typed = relation_edges(&result, "UsesComponent");
        assert_eq!(typed.len(), 1, "{result}");
        assert_eq!(typed[0]["object"]["name"], child);
        assert_eq!(
            typed[0]["evidence"]["template_occurrence"],
            written["evidence"]["template_occurrence"]
        );
    }
}
