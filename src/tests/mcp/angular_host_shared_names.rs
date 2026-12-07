use super::*;

#[test]
fn angular_host_shared_names_are_owner_local_directional_and_identity_distinct() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        format!("{APIS}\nexport declare function Directive(metadata: unknown): any;"),
    )
    .unwrap();
    std::fs::write(
        p.join("app.ts"),
        r#"
import {Component, Directive, input, output} from '@angular/core';
@Directive({standalone:true}) export class First { active = input(false); changed = output(); }
@Directive({standalone:true}) export class Second { disabled = input(false); }
@Component({selector:'test-panel', template:'', hostDirectives:[
  {directive: First, inputs:['active: shared'], outputs:['changed: shared']},
  {directive: Second, inputs:['disabled: shared'], outputs:['missing: shared']}
]}) export class Panel {}
@Component({selector:'other-panel', template:'', hostDirectives:[
  {directive: First, inputs:['active: shared']},
  {directive: First, inputs:['active: shared']}
]}) export class OtherPanel {}
"#,
    )
    .unwrap();
    query(
        &state,
        p,
        json!({"type":"entities_in_file","file_path":p.join("app.ts"),"fidelity":"high"}),
    );
    let forward = |name| {
        query(
            &state,
            p,
            json!({
                "type":"forward_edges","domain":"angular","entity_type":"Component","name":name
            }),
        )
    };
    let panel = forward("Panel");
    let edges: Vec<_> = panel["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|edge| edge["relation"] == "UsesHostDirective")
        .collect();
    assert_eq!(edges.len(), 2, "{panel}");
    for (edge, member) in edges.iter().zip(["active", "disabled"]) {
        let entry = &edge["evidence"]["inputs"]["entries"][0];
        assert_eq!(entry["state"], "established");
        assert_eq!(entry["member"]["name"], member);
        assert_eq!(entry["shared_direct_name"]["established_member_count"], 2);
        assert!(
            edge["evidence"]["outputs"]["entries"][0]
                .get("shared_direct_name")
                .is_none()
        );
    }
    assert_eq!(
        edges[1]["evidence"]["outputs"]["entries"][0]["state"],
        "unresolved"
    );
    let other = forward("OtherPanel");
    let edges: Vec<_> = other["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|edge| edge["relation"] == "UsesHostDirective")
        .collect();
    assert_eq!(edges.len(), 2, "{other}");
    assert!(
        edges.iter().all(|edge| {
            edge["evidence"]["inputs"]["entries"][0]
                .get("shared_direct_name")
                .is_none()
        }),
        "{other}"
    );
}
