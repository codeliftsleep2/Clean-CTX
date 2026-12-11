use super::{Demand, Field, Name, Plan, Profile, Projection, Rule, angular};
use crate::ir::typescript_resolution::{TypeScriptAuthority, e1_metrics};
use rusqlite::{Connection, params};
use std::{collections::BTreeSet, fs, hint::black_box, path::Path, time::Instant};

const PROFILES: &str = include_str!("profiles.json");
const PACKAGE: &str = "@angular/core";

fn embedded() -> Vec<Profile> {
    let rule = |api: &str, form: &str, min, max, projections| Rule {
        target: format!("{PACKAGE}#{api}"), form: form.into(), owner: format!("{PACKAGE}#Component"),
        min, max, projections,
    };
    let binding = |api: &str, form, index, relations: &[(&str, &str)]| rule(
        api, form, 0, index + 1, relations.iter().map(|(relation, suffix)| Projection {
            relation: (*relation).into(), fields: Vec::new(),
            name: Some(Name { argument: index, property: "alias".into(), suffix: (*suffix).into() }),
        }).collect(),
    );
    let query = |api, form, relation: &str, options: &[(&str, &str)]| {
        let mut fields = vec![Field { label: "locator".into(), argument: 0, property: None }];
        fields.extend(options.iter().map(|(label, key)| Field {
            label: (*label).into(), argument: 1, property: Some((*key).into()),
        }));
        rule(api, form, 1, 2, vec![Projection { relation: relation.into(), name: None, fields }])
    };
    let profile = |id: &str, rules| Profile {
        id: id.into(), revision: 1, package: PACKAGE.into(), demands: BTreeSet::new(), rules,
    };
    vec![
        profile("bindings", vec![
            binding("input", "direct", 1, &[("HasInput", "")]),
            binding("input", "required", 0, &[("HasInput", "")]),
            binding("output", "direct", 0, &[("HasOutput", "")]),
            binding("model", "direct", 1, &[("HasInput", ""), ("HasOutput", "Change")]),
            binding("model", "required", 0, &[("HasInput", ""), ("HasOutput", "Change")]),
        ]),
        profile("queries", vec![
            query("viewChild", "required", "HasViewQuery", &[("read_token", "read")]),
            query("contentChild", "direct", "HasContentQuery", &[("read_token", "read"), ("descendants", "descendants")]),
        ]),
    ]
}

fn sqlite(path: &Path) -> Plan {
    {
        let database = Connection::open(path).unwrap();
        database.execute_batch("CREATE TABLE catalog(profile TEXT NOT NULL) STRICT;").unwrap();
        database.execute("INSERT INTO catalog VALUES (?1)", params![PROFILES]).unwrap();
    }
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let profile: String = db.query_row("SELECT profile FROM catalog", [], |row| row.get(0)).unwrap();
    assert_eq!(profile, PROFILES, "untrusted profile bytes");
    Plan::compile(serde_json::from_str(&profile).unwrap()).unwrap()
}

fn acquire(file: &Path, source: &str, root: &Path, demands: &BTreeSet<Demand>)
    -> (TypeScriptAuthority, serde_json::Value, u128)
{
    let fields: Vec<_> = demands.iter().map(|demand| match demand { Demand::MetadataImports => "imports" }).collect();
    e1_metrics::reset();
    crate::issue_192_counts::reset();
    let start = Instant::now();
    let authority = TypeScriptAuthority::capture_with_declaration_fields(file, source, &[root.into()], None, &fields);
    let elapsed = start.elapsed().as_micros();
    assert!(authority.capture_current && authority.disposition.is_none());
    let work = serde_json::json!({
        "native": e1_metrics::finish(), "resolution": crate::issue_192_counts::snapshot()
    });
    (authority, work, elapsed)
}

fn median(mut values: [u128; 5]) -> u128 {
    values.sort_unstable();
    values[2]
}

pub(super) fn run() {
    let fixture = tempfile::tempdir().unwrap();
    let program = fixture.path().join("program");
    fs::create_dir(&program).unwrap();
    crate::tests::angular_authority_fixture::install(&program);
    let declarations = program.join("node_modules/@angular/core/index.d.ts");
    let original = fs::read_to_string(&declarations).unwrap();
    fs::write(&declarations, format!("{original}
        export declare const input: any, output: any, model: any, viewChild: any, contentChild: any;
    ")).unwrap();
    let file = program.join("closure.ts");
    let source = r#"
import {Component, input as inSignal, output, model, viewChild, contentChild} from '@angular/core';
export class Child {}
@Component({imports: [Child]})
export class Panel {
  plain = inSignal(0, {alias: 'plainAlias'});
  req = inSignal.required({alias: 'requiredAlias'});
  event = output({alias: 'eventAlias'});
  current = model(0, {alias: 'currentAlias'});
  selected = model.required({alias: 'selectedAlias'});
  child = viewChild.required(Child, {read: Child});
  slot = contentChild(Missing, {read: Child, descendants: false});
}
"#;
    fs::write(&file, source).unwrap();
    let retained = BTreeSet::new();
    let start = Instant::now();
    let (table, table_retained) = super::allocation::retained(|| Plan::compile(embedded()).unwrap());
    let embedded_init = start.elapsed().as_micros();
    let start = Instant::now();
    let (database, sqlite_retained) = super::allocation::retained(|| sqlite(&fixture.path().join("profiles.sqlite")));
    let sqlite_init = start.elapsed().as_micros();
    let ((authority, work, native_us), native_retained) = super::allocation::retained(|| acquire(&file, source, &program, &retained));
    let packages = angular::packages(&authority);
    assert_eq!(packages, BTreeSet::from([PACKAGE.to_owned()]));
    let tree_start = Instant::now();
    let tree = angular::parse(source);
    let tree_us = tree_start.elapsed().as_micros();
    let root = tree.root_node();
    let start = Instant::now();
    let sites = angular::adapt(&authority, source, root);
    let adapter_us = start.elapsed().as_micros();
    let mut times = [[0; 5]; 5];
    let mut stable_rows = None;
    for sample in 0..5 {
        let mut reference = None;
        let mut outputs = [None, None];
        for turn in 0..3 {
            match (sample + turn) % 3 {
                0 => {
                    let start = Instant::now();
                    reference = Some(black_box(angular::oracle(&authority, source, root)));
                    times[0][sample] = start.elapsed().as_micros();
                }
                index => {
                    let plan = if index == 1 { &table } else { &database };
                    let start = Instant::now();
                    let rows = black_box(plan.evaluate(&sites, &packages, &retained).unwrap());
                    times[index][sample] = start.elapsed().as_micros();
                    let start = Instant::now();
                    outputs[index - 1] = Some(black_box(angular::candidate(&rows)));
                    times[index + 2][sample] = start.elapsed().as_micros();
                }
            }
        }
        let reference = reference.unwrap();
        assert_eq!(reference.len(), 9, "specialized oracle must prove all representative rows: {reference:?}");
        assert_eq!(outputs[0].as_ref(), Some(&reference), "embedded mismatch");
        assert_eq!(outputs[1].as_ref(), Some(&reference), "SQLite mismatch");
        stable_rows = Some(reference);
    }
    let rows = stable_rows.unwrap();

    let mut definitions = embedded();
    definitions.push(Profile {
        id: "other-package".into(), revision: 1, package: "@other/ui".into(),
        demands: BTreeSet::from([Demand::MetadataImports]), rules: Vec::new(),
    });
    let extra = Plan::compile(definitions.clone()).unwrap();
    assert_eq!(extra.demands(&packages), retained);
    let (same, same_work, _) = acquire(&file, source, &program, &extra.demands(&packages));
    assert_eq!(work, same_work, "irrelevant demand changed native work");
    let extra_sites = angular::adapt(&same, source, root);
    assert_eq!(angular::candidate(&extra.evaluate(&extra_sites, &packages, &retained).unwrap()), rows);

    definitions[0].revision = 2;
    definitions[0].rules.pop();
    let replacement = Plan::compile(definitions.clone()).unwrap();
    let during = database.evaluate(&sites, &packages, &retained).unwrap();
    let after = replacement.evaluate(&sites, &packages, &retained).unwrap();
    assert_eq!(during.len(), after.len() + 2);
    assert!(after.iter().all(|receipt| receipt.row.member.name != "selected"));
    assert!(after.iter().filter(|receipt| receipt.profile == "bindings").all(|receipt| receipt.revision == 2));
    assert_eq!(during.iter().filter(|receipt| receipt.profile == "queries").collect::<Vec<_>>(),
        after.iter().filter(|receipt| receipt.profile == "queries").collect::<Vec<_>>());
    assert_eq!(database.evaluate(&sites, &packages, &retained).unwrap(), during);

    definitions[0].demands.insert(Demand::MetadataImports);
    definitions[0].revision = 3;
    definitions.push(Profile {
        id: "second-applicable-demand".into(), revision: 1, package: PACKAGE.into(),
        demands: BTreeSet::from([Demand::MetadataImports]), rules: Vec::new(),
    });
    let demanding = Plan::compile(definitions.clone()).unwrap();
    assert_eq!(demanding.evaluate(&sites, &packages, &retained).unwrap_err(), "insufficient retained evidence");
    let demand = demanding.demands(&packages);
    assert_eq!(demand, BTreeSet::from([Demand::MetadataImports]));
    let (expanded, expanded_work, expanded_us) = acquire(&file, source, &program, &demand);
    assert!(expanded.demanded_occurrences.len() > authority.demanded_occurrences.len());
    let expanded_sites = angular::adapt(&expanded, source, root);
    assert_eq!(angular::candidate(&demanding.evaluate(&expanded_sites, &packages, &demand).unwrap()),
        angular::candidate(&after));
    definitions[0].revision = 0;
    assert!(Plan::compile(definitions).is_err());
    assert!(serde_json::from_str::<Demand>("\"unknown\"").is_err());

    let native_bytes = serde_json::to_vec(&authority).unwrap().len();
    let plan_headers = |plan: &Plan| plan.profiles.capacity() * std::mem::size_of::<Profile>()
        + plan.index.capacity() * std::mem::size_of::<((String, String), (usize, usize))>();
    println!("initialization_us embedded={embedded_init} sqlite={sqlite_init} native_us={native_us} adapter_us={adapter_us}");
    println!("matched_us iterations=5 oracle={} embedded_eval={} sqlite_eval={} embedded_projection={} sqlite_projection={}",
        median(times[0]), median(times[1]), median(times[2]), median(times[3]), median(times[4]));
    println!("retained_thread_net_bytes native_and_counter_receipt={native_retained} embedded={table_retained} sqlite={sqlite_retained}");
    println!("common_parse_us={tree_us}");
    println!("retention_proxies native_serialized_bytes={native_bytes} embedded_plan_header_bytes={} sqlite_plan_header_bytes={}",
        plan_headers(&table), plan_headers(&database));
    println!("native_work={work} activated_native_work={expanded_work} activated_native_us={expanded_us}");
}
