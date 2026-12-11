use super::{Descriptor, NativeAttachment, Plan, Profile, Rule, Site};
use super::super::{CSharp, CsProof, TsProof, TypeScript};
use super::super::super::Authority;
use crate::ir::typescript_resolution::{TypeScriptAuthority, e1_metrics};
use rusqlite::{Connection, params};
use std::{fs, time::Instant};

impl NativeAttachment for TsProof {
    fn owned_site(&self) -> Option<Site<'_>> {
        if self.package_witness.is_none() || self.package_version.is_none()
            || !matches!(self.owner.kind.as_str(), "class_declaration" | "abstract_class_declaration")
            || self.decorator.end > self.owner.end
        {
            return None;
        }
        Some(Site {
            source: self.owner.source.to_str()?, revision: &self.owner.source_hash,
            start: self.decorator.start, end: self.decorator.end,
            subject_kind: "type_declaration", object_kind: "metadata_target",
        })
    }
}

impl NativeAttachment for CsProof {
    fn owned_site(&self) -> Option<Site<'_>> {
        (self.attribute.file == self.owner.file
            && self.owner.span.start_byte <= self.attribute.span.start_byte
            && self.attribute.span.end_byte <= self.owner.span.end_byte).then_some(Site {
                source: &self.owner.file, revision: &self.revision,
                start: self.attribute.span.start_byte, end: self.attribute.span.end_byte,
                subject_kind: "type_declaration", object_kind: "metadata_target",
            })
    }
}

fn measured_ts(
    plan: &Plan, input: &mut TypeScript<'_>,
) -> (Vec<(String, String, String, usize, usize)>, usize, serde_json::Value, u128, u128) {
    e1_metrics::reset();
    crate::issue_192_counts::reset();
    let start = Instant::now();
    let observations = input.acquire().unwrap();
    let native_us = start.elapsed().as_micros();
    let counters = serde_json::json!({
        "native": e1_metrics::finish(),
        "resolution": crate::issue_192_counts::snapshot(),
    });
    let start = Instant::now();
    let output = plan.project(input.scope(), observations);
    let projection_us = start.elapsed().as_micros();
    let projected = output.receipts.iter().map(|receipt| {
        let site = receipt.proof.owned_site().unwrap();
        (receipt.proof.owner.name.clone(), receipt.role.to_string(), site.revision.to_string(), site.start, site.end)
    }).collect();
    (projected, output.dispatches, counters, native_us, projection_us)
}

fn install(db: &Connection, id: &str, definition: &str) {
    db.execute("INSERT INTO profile VALUES (?1, ?2)", params![id, definition]).unwrap();
}

// The compiled table is authored independently of the SQLite profile input.
fn embedded() -> Plan {
    use super::{Endpoint, EvidenceContract, Lifecycle};
    let mut descriptors = Vec::new();
    let mut rules = Vec::new();
    for (suffix, selector, role) in [
        ("component", "@angular/core#Component", "Component"),
        ("service", "@angular/core#Injectable", "Service"),
    ] {
        let descriptor = format!("research:angular-{suffix}-attachment");
        descriptors.push(Descriptor {
            id: descriptor.clone(), revision: 1,
            subject: Endpoint { domain: "angular".into(), kind: "type_declaration".into() },
            object: Endpoint { domain: "angular".into(), kind: "metadata_target".into() },
            evidence: EvidenceContract::CurrentOwnedAttachment,
            lifecycle: Lifecycle::ReplaceBySourceRevision,
        });
        rules.push(Rule {
            id: format!("classify.{suffix}"), scope: "typescript".into(), selector: selector.into(),
            role: role.into(), descriptor, descriptor_revision: 1,
        });
    }
    Plan::compile(descriptors, rules).unwrap()
}

pub(super) fn run() {
    const BASE: &str = include_str!("base.json");
    const EXTENSION: &str = include_str!("extension.json");
    let database = Connection::open_in_memory().unwrap();
    database.execute_batch("CREATE TABLE profile(id TEXT PRIMARY KEY, definition TEXT NOT NULL) STRICT;").unwrap();
    install(&database, "base", BASE);
    install(&database, "extension", EXTENSION);
    let start = Instant::now();
    let baseline = Plan::sqlite(&database, &[("base", BASE)]);
    let base_load_us = start.elapsed().as_micros();
    let start = Instant::now();
    let expanded = Plan::sqlite(&database, &[("base", BASE), ("extension", EXTENSION)]);
    let extended_load_us = start.elapsed().as_micros();
    let start = Instant::now();
    let table = embedded();
    let table_load_us = start.elapsed().as_micros();
    let profiles: Vec<_> = (0..512).map(|index| {
        let id = format!("unrelated-{index}");
        let bytes = serde_json::json!({"descriptors":[], "rules":[{
            "id": id, "scope":"typescript",
            "selector": format!("@irrelevant/framework-{index}#Metadata"),
            "role":"Ignored", "descriptor":"research:angular-component-attachment",
            "descriptor_revision":1
        }]}).to_string();
        install(&database, &id, &bytes);
        (id, bytes)
    }).collect();
    let mut admitted = vec![("base", BASE), ("extension", EXTENSION)];
    admitted.extend(profiles.iter().map(|(id, bytes)| (id.as_str(), bytes.as_str())));
    let start = Instant::now();
    let crowded = Plan::sqlite(&database, &admitted);
    let growth_load_us = start.elapsed().as_micros();

    let temp = tempfile::tempdir().unwrap();
    crate::tests::angular_authority_fixture::install(temp.path());
    let file = temp.path().join("composition.ts");
    let source = concat!(
        "import {Component as View, Injectable as Service} from '@angular/core';\n",
        "@View({}) export class Panel {}\n@Service() export class Worker {}"
    );
    fs::write(&file, source).unwrap();
    let mut ts = TypeScript { file: &file, root: temp.path(), source, acquisitions: 0 };
    let base = measured_ts(&baseline, &mut ts);
    let extended = measured_ts(&expanded, &mut ts);
    let growth = measured_ts(&crowded, &mut ts);
    let table = measured_ts(&table, &mut ts);
    assert_eq!(base.0.len(), 1);
    assert_eq!(extended.0.len(), 2);
    assert_eq!((&extended.0, extended.1, &extended.2), (&growth.0, growth.1, &growth.2));
    assert_eq!((&extended.0, extended.1, &extended.2), (&table.0, table.1, &table.2));
    assert_eq!(extended.1, 2);
    assert_eq!(ts.acquisitions, 4);
    assert!(extended.2["native"]["io"]["parses"].as_u64().unwrap() > 0);
    assert!(extended.2["resolution"][0].as_u64().unwrap() > 0);

    let start = Instant::now();
    let authority = TypeScriptAuthority::capture(&file, source, &[temp.path().into()]);
    let oracle_native_us = start.elapsed().as_micros();
    let start = Instant::now();
    let mut oracle: Vec<_> = authority.declaration_facets.iter()
        .filter(|facet| facet.declaration.source == authority.source)
        .filter_map(|facet| {
            use crate::angular_meta::{class_role_authority::declaration_role, decorators::ClassKind};
            let role = match declaration_role(&authority, &facet.declaration)? {
                ClassKind::Component => "Component",
                ClassKind::Service => "Service",
                _ => return None,
            };
            Some((facet.declaration.name.clone(), role.to_owned()))
        }).collect();
    oracle.sort();
    let oracle_us = start.elapsed().as_micros();
    let mut projected: Vec<_> = extended.0.iter().map(|row| (row.0.clone(), row.1.clone())).collect();
    projected.sort();
    assert_eq!(oracle, projected);

    let cs_source = concat!(
        "namespace Enterprise { public class StartupAttribute : System.Attribute {} ",
        "public class JobAttribute : System.Attribute {} }\n",
        "[Enterprise.StartupAttribute] public class Startup {}\n",
        "[Enterprise.JobAttribute] public class Worker {}\n",
        "[Missing] public class Unknown {}"
    );
    let mut cs = CSharp { file: "C:/issue-192/Composition.cs", source: cs_source, acquisitions: 0 };
    let start = Instant::now();
    let observations = cs.acquire().unwrap();
    let cs_native_us = start.elapsed().as_micros();
    let start = Instant::now();
    let cs_result = expanded.project(cs.scope(), observations);
    let cs_projection_us = start.elapsed().as_micros();
    assert_eq!(cs_result.receipts.len(), 2);
    assert_eq!(cs_result.unresolved, 1);
    assert!(cs_result.receipts.iter().any(|receipt|
        receipt.proof.owner.key.name == "Worker" && receipt.descriptor.id == "research:enterprise-job-attachment"
        && receipt.rule == "classify.job" && receipt.descriptor.revision == 1));
    let baseline_observations = cs.acquire().unwrap();
    assert_eq!(baseline.project(cs.scope(), baseline_observations).receipts.len(), 1);

    let mut malformed: Profile = serde_json::from_str(BASE).unwrap();
    malformed.rules[0].descriptor_revision += 1;
    assert!(Plan::compile(malformed.descriptors, malformed.rules).is_err());
    let mut mismatched: Profile = serde_json::from_str(BASE).unwrap();
    mismatched.descriptors[0].subject.kind = "inapplicable".into();
    let invalid = Plan::compile(mismatched.descriptors, mismatched.rules).unwrap();
    let refused_observations = ts.acquire().unwrap();
    let refused = invalid.project(ts.scope(), refused_observations);
    assert!(refused.receipts.is_empty() && refused.unresolved > 0);

    println!("initialization_us base_sqlite={base_load_us} extended_sqlite={extended_load_us} growth_sqlite={growth_load_us} embedded={table_load_us}");
    println!("angular_a_us oracle_native={oracle_native_us} oracle_evaluation={oracle_us} embedded_native={} embedded_projection={} sqlite_native={} sqlite_projection={} growth_native={} growth_projection={}", table.3, table.4, extended.3, extended.4, growth.3, growth.4);
    println!("csharp_us native={cs_native_us} projection={cs_projection_us}");
    println!("native_work={} successful_dispatches={}", extended.2, extended.1);
}
