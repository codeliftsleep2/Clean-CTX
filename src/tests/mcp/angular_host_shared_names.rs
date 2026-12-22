use super::*;

#[test]
fn angular_host_exposure_proves_complete_base_chains() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        format!("{APIS}\nexport declare const Directive: any, Input: any, Output: any;"),
    )
    .unwrap();
    let base = r#"
import {Directive, Input, Output, model} from '@angular/core';
@Directive({standalone: false, inputs:['metadataField: baseMetadata']}) export class Base {
  metadataField = '';
  @Input({alias:'baseLabel', required:true}) label = '';
  @Input('hiddenName') hidden = '';
  @Input('shared') competing = '';
  @Output('baseEvent') event = 0;
  signal = model('', {alias:'baseSignal'});
}
"#;
    std::fs::write(p.join("base.ts"), base).unwrap();
    std::fs::write(p.join("app.ts"), r#"
import {Component, Directive, input} from '@angular/core';
import {Base} from './base';
@Directive({standalone: true}) export class Derived extends Base {
  hidden = '';
  local = input('', {alias:'localName'});
  collision = input('', {alias:'shared'});
}
@Directive({standalone: true}) export class Deep extends Derived {}
@Directive({standalone: true}) export class Unresolved extends Missing {
  direct = input('');
}
@Directive({standalone: true}) export class CycleA extends CycleB {
  direct = input('');
}
@Directive({standalone: true}) export class CycleB extends CycleA {
  cyclic = input('');
}
@Component({selector:'test-host', template:'', hostDirectives:[
  {directive: Derived, inputs:['baseLabel: label', 'hiddenName', 'localName', 'shared', 'baseSignal'], outputs:['baseEvent: event', 'baseSignalChange']},
  {directive: Deep, inputs:['baseLabel: deepLabel', 'localName', 'hiddenName', 'shared', 'baseSignal', 'baseMetadata: inheritedMetadata'], outputs:['baseEvent', 'baseSignalChange: selected']},
  {directive: Unresolved, inputs:['direct', 'unknown']},
  {directive: CycleA, inputs:['direct', 'cyclic']}
]}) export class Host {}
"#).unwrap();
    for file in ["base.ts", "app.ts"] {
        query(
            &state,
            p,
            json!({"type":"entities_in_file","file_path":p.join(file),"fidelity":"high"}),
        );
    }
    let forward = || {
        query(
            &state,
            p,
            json!({
                "type":"forward_edges", "domain":"angular","entity_type":"Component","name":"Host"
            }),
        )
    };
    let result = forward();
    let edges = result["edges"].as_array().unwrap();
    let edge = |name| {
        edges
            .iter()
            .find(|edge| edge["relation"] == "UsesHostDirective" && edge["object"]["name"] == name)
            .unwrap_or_else(|| panic!("{result}"))
    };
    let direct = &edge("Derived")["evidence"];
    let inputs = &direct["inputs"]["entries"];
    assert_eq!(inputs[0]["member"]["name"], "label", "{result}");
    assert!(
        inputs[0]["member"]["file"]
            .as_str()
            .unwrap()
            .ends_with("base.ts")
    );
    assert_eq!(inputs[0]["exposed"], "label");
    assert_eq!(inputs[1]["reason"], "inherited_binding_shadowed");
    assert_eq!(inputs[2]["member"]["name"], "local");
    assert_eq!(inputs[3]["reason"], "ambiguous_target_binding");
    assert_eq!(inputs[4]["member"]["name"], "signal");
    assert_eq!(
        inputs[4]["inheritance"]["path"].as_array().unwrap().len(),
        1
    );
    assert_eq!(direct["outputs"]["entries"][0]["member"]["name"], "event");
    assert_eq!(
        direct["outputs"]["entries"][1]["member"],
        inputs[4]["member"]
    );
    let deep = &edge("Deep")["evidence"];
    let metadata = &deep["inputs"]["entries"][5];
    assert_eq!(metadata["member"]["name"], "metadataField");
    assert_eq!(metadata["exposed"], "inheritedMetadata");
    assert_eq!(metadata["inheritance"]["path"].as_array().unwrap().len(), 2);
    assert_eq!(
        metadata["metadata_binding"]["entries"][0]["declared_by"]["name"],
        "Base"
    );
    let inherited = &deep["inputs"]["entries"][0];
    assert_eq!(
        deep["outputs"]["entries"][1]["member"],
        deep["inputs"]["entries"][4]["member"]
    );
    assert_eq!(
        deep["outputs"]["entries"][1]["inheritance"]["path"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(inherited["member"], inputs[0]["member"]);
    assert_eq!(inherited["original"], "baseLabel");
    assert_eq!(inherited["exposed"], "deepLabel");
    let inheritance = &inherited["inheritance"];
    assert_eq!(inheritance["host_owner"]["name"], "Host");
    assert_eq!(inheritance["target"]["name"], "Deep");
    assert_eq!(inheritance["declared_by"]["name"], "Base");
    assert_eq!(inheritance["direction"], "inputs");
    assert_eq!(inheritance["path"].as_array().unwrap().len(), 2);
    assert_eq!(inheritance["path"][0]["base"]["name"], "Derived");
    assert_eq!(
        inheritance["path"][1]["owner"],
        inheritance["path"][0]["base"]
    );
    assert_eq!(inheritance["path"][1]["base"], inheritance["declared_by"]);
    assert!(inheritance["path"][1]["base_reference_span"]["start_byte"].is_u64());
    assert_eq!(
        deep["inputs"]["entries"][1]["inheritance"]["declared_by"]["name"],
        "Derived"
    );
    assert_eq!(
        deep["inputs"]["entries"][2]["reason"],
        "inherited_binding_shadowed"
    );
    assert_eq!(
        deep["inputs"]["entries"][3]["reason"],
        "ambiguous_target_binding"
    );
    assert_eq!(
        deep["outputs"]["entries"][0]["inheritance"]["direction"],
        "outputs"
    );
    for name in ["Unresolved", "CycleA"] {
        let entries = &edge(name)["evidence"]["inputs"]["entries"];
        assert_eq!(entries[0]["member"]["name"], "direct", "{result}");
        assert_eq!(entries[1]["state"], "unresolved", "{result}");
    }

    let scoped = query(
        &state,
        p,
        json!({
            "type":"forward_edges","domain":"angular","entity_type":"Component","name":"Host",
            "withinPath":p.join("app.ts")
        }),
    );
    let scoped = scoped["edges"]
        .as_array()
        .unwrap()
        .iter()
        .find(|edge| edge["relation"] == "UsesHostDirective" && edge["object"]["name"] == "Derived")
        .unwrap_or_else(|| panic!("{scoped}"));
    let scoped_inputs = &scoped["evidence"]["inputs"]["entries"];
    assert_eq!(scoped_inputs[0]["state"], "unresolved");
    assert_eq!(scoped_inputs[2]["member"]["name"], "local");

    let replacement = base
        .replace("'baseLabel'", "'newName'")
        .replace("  @Output('baseEvent') event = 0;\n", "");
    std::fs::write(p.join("base.ts"), &replacement).unwrap();
    let changed = forward();
    assert!(
        changed["edges"].as_array().unwrap().iter().all(|edge| {
            edge["relation"] != "UsesHostDirective"
                || edge["object"]["name"] != "Derived"
                || edge["evidence"]["inputs"]["entries"][0]["state"] != "established"
        }),
        "{changed}"
    );
    for file in ["base.ts", "app.ts"] {
        query(
            &state,
            p,
            json!({"type":"entities_in_file","file_path":p.join(file),"fidelity":"high"}),
        );
    }
    let refreshed = forward();
    let edge = refreshed["edges"]
        .as_array()
        .unwrap()
        .iter()
        .find(|edge| edge["relation"] == "UsesHostDirective" && edge["object"]["name"] == "Derived")
        .unwrap_or_else(|| panic!("{refreshed}"));
    assert_eq!(
        edge["evidence"]["inputs"]["entries"][0]["state"],
        "unresolved"
    );
    assert_eq!(
        edge["evidence"]["inputs"]["entries"][2]["member"]["name"],
        "local"
    );
    assert_eq!(
        edge["evidence"]["outputs"]["entries"][0]["state"],
        "unresolved"
    );
}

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

#[test]
fn angular_host_exposure_resolves_exact_directional_members_and_preserves_target() {
    let _serial = crate::protocol::handler_response_serial();
    let (root, state) = fixture();
    let p = root.path();
    std::fs::write(
        p.join("node_modules/@angular/core/index.d.ts"),
        format!("{APIS}\nexport declare function Directive(metadata: unknown): any;\nexport declare function Input(alias?: string): any;\nexport declare function Output(alias?: string): any;"),
    )
    .unwrap();
    std::fs::write(
        p.join("app.ts"),
        r#"
import {Component, Directive, Input, Output, input, output, model} from '@angular/core';
import {input as ForeignInput} from './foreign';
function ShadowInput(alias?: string): any {}
@Directive({
  standalone:true,
  inputs:['plainInput', 'label: publicLabel', 'expanded', 'expanded', 'missing: missingName', 'duplicateField: duplicateName', 'getOnly: accessorName'],
  outputs:['plainOutput', 'event: publicEvent']
}) export class Behavior {
  @Input() disabled = false;
  @Input({required:false}) undecoratedAlias = false;
  expanded = input(false);
  @Output('publicChanged') changed = 0;
  untouched = output();
  @ForeignInput() foreign = false;
  @ShadowInput() shadowed = false;
  plain = model(false);
  required = model.required({alias:'selected'});
  plainInput = '';
  label = '';
  plainOutput = 0;
  event = 0;
  duplicateField = 0;
  duplicateField = 1;
  get getOnly() { return 0; }
}
@Directive({standalone:true}) export class Uncertain {
  @Input('collision') first = false;
  second = input(false, {alias:'collision'});
  @Output(dynamicAlias) unsupported = 0;
}
@Directive({standalone:true}) export class Duplicate {
  @Input() same = false;
  same = false;
  @Output() independent = 0;
}
@Directive({standalone:true}) export class DuplicateExposure {
  @Input() field = false;
  @Output() independent = 0;
}
@Directive({standalone:true, outputs:['explicit: publicValueChange']}) export class ModelCollision {
  value = model(false, {alias:'publicValue'});
  explicit = 0;
}
@Directive({standalone:true}) export class UnsupportedModel {
  value = model(false, {alias: dynamicAlias});
}
@Directive({standalone:true, inputs:[unknownEntry, 'field'], outputs:['independent']})
export class DynamicMetadata { field = 0; independent = 0; }
@Directive({standalone:true, inputs:['field: broken: alias'], outputs:['independent']})
export class MalformedMetadata { field = 0; independent = 0; }
@Directive({standalone:true, inputs:['baseField']}) export class MetadataBase { baseField = 0; }
@Directive({standalone:true, inputs:['baseField: copied'], outputs:['independent']})
export class DerivedMetadata extends MetadataBase { independent = 0; }
@Directive({standalone:true, inputs:['field'], inputs:['field: competing'], outputs:['independent']})
export class CompetingMetadata { field = 0; independent = 0; }
@Component({selector:'test-panel', template:'', hostDirectives:[{
  directive: Behavior,
  inputs:['disabled: menuDisabled', 'expanded', 'publicChanged', 'disabled: dup', 'expanded: dup', 'foreign', 'shadowed', 'plain', 'selected',
    'plainInput', 'publicLabel: publicHostLabel', 'missingName', 'duplicateName', 'accessorName', 'undecoratedAlias'],
  outputs:['publicChanged: menuChanged', 'disabled', 'untouched', 'plainChange', 'selectedChange: stateChanged', 'requiredChange',
    'plainOutput', 'publicEvent: hostEvent']
}, {directive: Uncertain, inputs:['collision'], outputs:['unsupported']},
{directive: Duplicate, inputs:['same'], outputs:['independent']},
{directive: DuplicateExposure, inputs:['field'], inputs:['field: renamed'], outputs:['independent']},
{directive: ModelCollision, inputs:['publicValue'], outputs:['publicValueChange']},
{directive: UnsupportedModel, inputs:['value'], outputs:['valueChange']},
{directive: DynamicMetadata, inputs:['field'], outputs:['independent']},
{directive: MalformedMetadata, inputs:['field'], outputs:['independent']},
{directive: DerivedMetadata, inputs:['baseField', 'copied'], outputs:['independent']},
{directive: CompetingMetadata, inputs:['field', 'competing'], outputs:['independent']}]})
export class Panel {}
"#,
    )
    .unwrap();
    query(
        &state,
        p,
        json!({"type":"entities_in_file","file_path":p.join("app.ts"),"fidelity":"high"}),
    );
    let result = query(
        &state,
        p,
        json!({
            "type":"forward_edges","domain":"angular","entity_type":"Component","name":"Panel"
        }),
    );
    let edge = result["edges"]
        .as_array()
        .unwrap()
        .iter()
        .find(|edge| edge["relation"] == "UsesHostDirective")
        .unwrap_or_else(|| panic!("{result}"));
    assert_eq!(edge["object"]["name"], "Behavior");
    let evidence = &edge["evidence"];
    let inputs = &evidence["inputs"]["entries"];
    assert_eq!(inputs[0]["exposed"], "menuDisabled");
    assert_eq!(inputs[0]["member"]["name"], "disabled");
    assert!(inputs[0]["member"]["span"]["start_byte"].is_u64());
    assert_eq!(inputs[1]["state"], "established");
    assert_eq!(inputs[2]["reason"], "member_binding_unresolved");
    assert_eq!(inputs[3]["reason"], "duplicate_exposed_name");
    assert_eq!(inputs[4]["reason"], "duplicate_exposed_name");
    assert_eq!(inputs[5]["state"], "unresolved");
    assert_eq!(inputs[6]["state"], "unresolved");
    assert_eq!(evidence["inputs"]["state"], "unresolved");
    let outputs = &evidence["outputs"]["entries"];
    assert_eq!(outputs[0]["exposed"], "menuChanged");
    assert_eq!(outputs[0]["member"]["name"], "changed");
    assert_eq!(outputs[1]["state"], "unresolved");
    assert_eq!(outputs[2]["member"]["name"], "untouched");
    assert_eq!(inputs[7]["member"]["name"], "plain");
    assert_eq!(outputs[3]["member"], inputs[7]["member"]);
    assert_eq!(inputs[8]["member"]["name"], "required");
    assert_eq!(outputs[4]["member"], inputs[8]["member"]);
    assert_eq!(outputs[4]["exposed"], "stateChanged");
    assert_eq!(outputs[5]["state"], "unresolved");
    assert_eq!(inputs[1]["member"]["name"], "expanded");
    assert_eq!(
        inputs[1]["metadata_binding"]["entries"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(inputs[9]["member"]["name"], "plainInput");
    assert_eq!(outputs[6]["member"]["name"], "plainOutput");
    for (entry, direction, member, public, exposed) in [
        (
            &inputs[10],
            "inputs",
            "label",
            "publicLabel",
            "publicHostLabel",
        ),
        (&outputs[7], "outputs", "event", "publicEvent", "hostEvent"),
    ] {
        let metadata = &entry["metadata_binding"];
        let written = &metadata["entries"][0];
        assert_eq!(metadata["host_owner"]["name"], "Panel");
        assert_eq!(metadata["target"]["name"], "Behavior");
        assert_eq!(metadata["direction"], direction);
        assert_eq!(written["declared_by"], metadata["target"]);
        assert_eq!(
            written["declared_by"]["source_hash"],
            entry["member"]["source_hash"]
        );
        assert_eq!(written["decorator"]["name"], "Directive");
        assert_eq!(written["written_member"], member);
        assert_eq!(written["public_name"], public);
        assert_eq!(entry["exposed"], exposed);
        assert_eq!(entry["member"]["name"], member);
        assert!(
            written["property_span"]["start_byte"].as_u64()
                < written["entry_span"]["start_byte"].as_u64()
        );
    }
    for entry in &inputs.as_array().unwrap()[11..14] {
        assert_eq!(entry["state"], "unresolved");
    }
    assert_eq!(inputs[14]["member"]["name"], "undecoratedAlias");
    let model_target = |name: &str| {
        result["edges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|edge| edge["relation"] == "UsesHostDirective" && edge["object"]["name"] == name)
            .unwrap_or_else(|| panic!("{result}"))
    };
    let collision = &model_target("ModelCollision")["evidence"];
    assert_eq!(collision["inputs"]["entries"][0]["member"]["name"], "value");
    assert_eq!(
        collision["outputs"]["entries"][0]["reason"],
        "ambiguous_target_binding"
    );
    let unsupported = &model_target("UnsupportedModel")["evidence"];
    assert_eq!(unsupported["inputs"]["entries"][0]["state"], "unresolved");
    assert_eq!(unsupported["outputs"]["entries"][0]["state"], "unresolved");
    for target in ["DynamicMetadata", "MalformedMetadata", "CompetingMetadata"] {
        let evidence = &model_target(target)["evidence"];
        assert!(
            evidence["inputs"]["entries"]
                .as_array()
                .unwrap()
                .iter()
                .all(|entry| entry["state"] == "unresolved"),
            "{evidence}"
        );
        assert_eq!(
            evidence["outputs"]["entries"][0]["member"]["name"],
            "independent"
        );
    }
    let derived = &model_target("DerivedMetadata")["evidence"];
    let inherited = &derived["inputs"]["entries"][0];
    assert_eq!(inherited["member"]["name"], "baseField");
    assert_eq!(
        inherited["inheritance"]["declared_by"]["name"],
        "MetadataBase"
    );
    assert_eq!(
        inherited["metadata_binding"]["entries"][0]["declared_by"]["name"],
        "MetadataBase"
    );
    assert_eq!(derived["inputs"]["entries"][1]["state"], "unresolved");
    assert_eq!(
        derived["outputs"]["entries"][0]["member"]["name"],
        "independent"
    );
    let uncertain = result["edges"]
        .as_array()
        .unwrap()
        .iter()
        .find(|edge| {
            edge["relation"] == "UsesHostDirective" && edge["object"]["name"] == "Uncertain"
        })
        .unwrap_or_else(|| panic!("{result}"));
    assert_eq!(
        uncertain["evidence"]["inputs"]["entries"][0]["reason"],
        "ambiguous_target_binding"
    );
    assert_eq!(
        uncertain["evidence"]["outputs"]["entries"][0]["state"],
        "unresolved"
    );
    let duplicate_fields = &model_target("DuplicateExposure")["evidence"];
    assert_eq!(duplicate_fields["inputs"]["state"], "unresolved");
    assert_eq!(duplicate_fields["inputs"]["entries"], serde_json::json!([]));
    assert_eq!(duplicate_fields["outputs"]["entries"][0]["member"]["name"], "independent");
    let duplicate = result["edges"]
        .as_array()
        .unwrap()
        .iter()
        .find(|edge| {
            edge["relation"] == "UsesHostDirective" && edge["object"]["name"] == "Duplicate"
        })
        .unwrap_or_else(|| panic!("{result}"));
    assert_eq!(
        duplicate["evidence"]["inputs"]["entries"][0]["state"],
        "unresolved"
    );
    assert_eq!(
        duplicate["evidence"]["outputs"]["entries"][0]["member"]["name"],
        "independent"
    );
}
