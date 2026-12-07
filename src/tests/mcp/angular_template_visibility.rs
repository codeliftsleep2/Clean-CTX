use super::*;

const DECLARATIONS: &str = r#"
import {Component, Directive, NgModule} from '@angular/core';
@Component({selector:'visible-child', standalone:true, template:''}) export class Child {}
@Component({selector:'visible-child', standalone:true, template:''}) export class Unrelated {}
@Directive({selector:'visible-child', standalone:true}) export class First {}
@Directive({selector:'visible-child', standalone:true}) export class Second {}
@Component({selector:'local-child', standalone:false, template:''}) export class Local {}
@NgModule({imports:[Child,First,Second], declarations:[Local], exports:[Child,First,Second,Local]})
export class Inner {}
@NgModule({exports:[Inner]}) export class Shared {}
@NgModule({imports:[Inner,Shared], exports:[Inner,Shared]}) export class Outer {}
"#;

fn publish_visibility(state: &crate::mcp::McpState, root: &Path, files: &[&Path]) {
    crate::tests::angular_authority_fixture::install(root);
    let api = root.join("node_modules/@angular/core/index.d.ts");
    let source = std::fs::read_to_string(&api).unwrap();
    std::fs::write(
        api,
        format!("{source}\nexport declare function Directive(metadata: unknown): any;\nexport declare function NgModule(metadata: unknown): any;\n"),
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
@Component({selector:'standalone-host', standalone:true, imports:[Outer], template:'<visible-child/><local-child/>'})
export class StandaloneHost {}
@Component({selector:'direct-host', standalone:true, imports:[Child], template:'<visible-child/>'})
export class DirectHost {}
@Component({selector:'module-host', standalone:false, template:'<visible-child/><local-child/><internal-peer/>'})
export class ModuleHost {}
@Component({selector:'internal-peer', standalone:false, template:''}) export class InternalPeer {}
@NgModule({imports:[Outer], declarations:[ModuleHost,InternalPeer]}) export class HostModule {}
@Component({selector:'conflict-host', standalone:true, imports:[Child,Unrelated], template:'<visible-child/>'})
export class ConflictHost {}
@Component({selector:'excluded-host', standalone:true, imports:[], template:'<visible-child/>'})
export class ExcludedHost {}
"#
        ),
    )
    .unwrap();
    let state = state();
    publish_visibility(&state, root.path(), &[&file]);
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
    publish_visibility(&state, root.path(), &[&child, &file]);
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
    publish_visibility(&state, root.path(), &[&file]);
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
