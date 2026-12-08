use super::*;

#[test]
fn angular_host_composition_reports_aliases_at_their_written_hop() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        format!("{APIS}\nexport declare function Directive(metadata: unknown): any;\nexport declare function Output(alias?: string): any;"),
    )
    .unwrap();
    let app = p.join("app.ts");
    std::fs::write(&app, r#"
import {Component, Directive, input} from '@angular/core';
const host = {};
const transform = (value: string) => value;
@Directive({standalone:false}) export class BindingBase {
  value = input('', {transform, alias:'publicValue'});
}
@Directive({standalone:true, host, outputs:['changed: publicEvent']})
export class Leaf extends BindingBase { changed = 0; }
@Directive({standalone:true, host, hostDirectives:[{directive:Leaf, inputs:['publicValue: left'], outputs:['publicEvent: leftEvent']}]})
export class Left {}
@Directive({standalone:true, hostDirectives:[{directive:Leaf, inputs:['publicValue: right'], outputs:['publicEvent: rightEvent']}]})
export class Right {}
@Component({selector:'test-panel', template:'', hostDirectives:[{directive:Left, inputs:['left: invented']}, Right]})
export class Panel {}
"#).unwrap();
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
    let composition = &result["host_directive_composition"][0];
    let exposures = composition["indirect_exposures"].as_array().unwrap();
    assert_eq!(exposures.len(), 4, "{result}");
    for (exposure, via, alias) in [
        (&exposures[0], "Left", "left"),
        (&exposures[2], "Right", "right"),
    ] {
        assert_eq!(exposure["direction"], "inputs");
        assert_eq!(exposure["path"][0]["target"]["name"], via);
        assert_eq!(exposure["path"][1]["owner"]["name"], via);
        assert_eq!(
            exposure["exposure"]["entries"][0]["member"]["name"],
            "value"
        );
        assert_eq!(exposure["exposure"]["entries"][0]["exposed"], alias);
        let inheritance = &exposure["exposure"]["entries"][0]["inheritance"];
        assert_eq!(inheritance["host_owner"]["name"], via);
        assert_eq!(inheritance["target"]["name"], "Leaf");
        assert_eq!(inheritance["declared_by"]["name"], "BindingBase");
        assert_eq!(inheritance["path"].as_array().unwrap().len(), 1);
    }
    let conflicts = composition["alias_conflicts"].as_array().unwrap();
    assert_eq!(conflicts.len(), 2, "{result}");
    assert_eq!(conflicts[0]["direction"], "inputs");
    assert_eq!(conflicts[0]["exposed_names"], json!(["left", "right"]));
    assert_eq!(conflicts[1]["direction"], "outputs");
    assert_eq!(
        conflicts[1]["exposed_names"],
        json!(["leftEvent", "rightEvent"])
    );
    for exposure in [&exposures[1], &exposures[3]] {
        let entry = &exposure["exposure"]["entries"][0];
        assert_eq!(entry["member"]["name"], "changed");
        assert_eq!(
            entry["metadata_binding"]["entries"][0]["public_name"],
            "publicEvent"
        );
        assert_eq!(
            entry["metadata_binding"]["entries"][0]["declared_by"]["name"],
            "Leaf"
        );
    }
    let left = result["edges"]
        .as_array()
        .unwrap()
        .iter()
        .find(|edge| edge["relation"] == "UsesHostDirective" && edge["object"]["name"] == "Left")
        .unwrap();
    assert_eq!(
        left["evidence"]["inputs"]["entries"][0]["state"],
        "unresolved"
    );
    assert_eq!(
        left["evidence"]["inputs"]["entries"][0]["exposed"],
        "invented"
    );
}

#[test]
fn angular_host_composition_reports_one_proved_path_and_qualifies_cycles() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        format!("{APIS}\nexport declare function Directive(metadata: unknown): any;"),
    )
    .unwrap();
    let source = r#"
import {Component, Directive} from '@angular/core';
@Directive({standalone:true}) export class Leaf {}
@Directive({standalone:true, hostDirectives:[Leaf]}) export class Left {}
@Directive({standalone:true, hostDirectives:[Leaf]}) export class Right {}
@Directive({standalone:true, hostDirectives:[CycleB]}) export class CycleA {}
@Directive({standalone:true, hostDirectives:[CycleA, unavailable()]}) export class CycleB {}
@Component({selector:'test-panel', template:'', hostDirectives:[Left, Right, CycleA]})
export class Panel {}
"#;
    let app = p.join("app.ts");
    std::fs::write(&app, source).unwrap();
    let publish = || {
        query(
            &state,
            p,
            json!({"type":"entities_in_file","file_path":app,"fidelity":"high"}),
        )
    };
    let forward = || {
        query(
            &state,
            p,
            json!({
                "type":"forward_edges","domain":"angular","entity_type":"Component","name":"Panel"
            }),
        )
    };
    publish();
    let result = forward();
    let composition = &result["host_directive_composition"][0];
    assert_eq!(composition["owner"]["name"], "Panel", "{result}");
    assert_eq!(composition["state"], "partial", "{result}");
    let indirect = composition["indirect_targets"].as_array().unwrap();
    assert_eq!(indirect.len(), 2, "{result}");
    assert_eq!(indirect[0]["target"]["name"], "Leaf");
    assert_eq!(indirect[0]["path"][0]["owner"]["name"], "Panel");
    assert_eq!(indirect[0]["path"][0]["target"]["name"], "Left");
    assert_eq!(indirect[0]["path"][1]["target"]["name"], "Leaf");
    assert!(indirect[0]["path"][1]["reference_span"]["start_byte"].is_u64());
    let limitations = composition["limitations"].as_array().unwrap();
    assert!(
        limitations
            .iter()
            .any(|entry| entry["code"] == "cycle" && entry["declaration"]["name"] == "CycleA")
    );
    assert!(
        limitations
            .iter()
            .any(|entry| entry["code"] == "unresolved_direct_entries"
                && entry["declaration"]["name"] == "CycleB")
    );
    let direct = result["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|edge| edge["relation"] == "UsesHostDirective")
        .count();
    assert_eq!(direct, 3, "{result}");
    assert_eq!(result["coverage"]["source_complete"], false);

    std::fs::write(
        &app,
        source.replace("hostDirectives:[Leaf]", "hostDirectives:[]"),
    )
    .unwrap();
    publish();
    let changed = forward();
    assert!(
        changed["host_directive_composition"][0]["indirect_targets"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["target"]["name"] != "Leaf"),
        "{changed}"
    );
}
