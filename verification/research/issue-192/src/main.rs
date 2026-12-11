mod catalog;
mod engine;

use catalog::{Form, Plan, Relation, Result, Role, digest, package};
use engine::{Api, Call, Declaration, Evidence, Owner, Property, Site, Snapshot, Span, Value, Written, evaluate};
use std::{collections::HashMap, hint::black_box, path::Path, time::Instant};

const ANGULAR: &[u8] = include_bytes!("../angular.json");
const CORE: &str = "@angular/core";
const FILE: &str = "src/fixture.ts";
const REVISION: &str = "fixture-v1";

fn declaration(name: &str, start: usize, end: usize) -> Declaration<'_> {
    Declaration { file: FILE, revision: REVISION, span: Span(start, end), name }
}

fn api<'a>(package: &'a str, name: &'a str, form: Form, byte: usize) -> Api<'a> {
    let export = Declaration {
        file: "package/index.d.ts", revision: "provider-v1", span: Span(0, name.len()), name,
    };
    Api {
        package, version: "19.0.0", resolved: export, public_export: export,
        manifest_witness: "manifest-v1", current_manifest_witness: "manifest-v1",
        form, written: Span(byte, byte + 1),
    }
}

fn member_call<'a>(
    owner: Declaration<'a>, name: &'a str, start: usize, export: &'a str, form: Form,
    arguments: &'a [Written<'a>],
) -> Call<'a> {
    let span = Span(start + 8, start + 45);
    Call {
        api: api(CORE, export, form, start + 8), span, arguments, unsupported_form: false,
        site: Site::Member {
            owner, member: declaration(name, start, start + 48), initializer: span,
            competing: false, instance: true, conflicting_decorator: false,
        },
    }
}

fn catalog(path: &Path, profiles: &[(&str, &[u8])]) -> Result<Plan> {
    let definitions: Vec<_> = profiles.iter().map(|(_, bytes)| *bytes).collect();
    package(path, &definitions)?;
    let trusted = profiles.iter().map(|(id, bytes)| (id.to_string(), digest(bytes))).collect();
    Plan::load(path, &trusted)
}

fn angular(plan: &Plan, growth: &Plan) {
    let decorators = [
        [api(CORE, "Component", Form::Decorator, 1)],
        [api(CORE, "Directive", Form::Decorator, 601)],
        [api(CORE, "Injectable", Form::Decorator, 621)],
        [api(CORE, "NgModule", Form::Decorator, 641)],
        [api(CORE, "Pipe", Form::Decorator, 661)],
    ];
    let owner = declaration("Panel", 0, 600);
    let owners = [
        Owner { declaration: owner, decorators: &decorators[0] },
        Owner { declaration: declaration("Behavior", 600, 620), decorators: &decorators[1] },
        Owner { declaration: declaration("Service", 620, 640), decorators: &decorators[2] },
        Owner { declaration: declaration("Module", 640, 660), decorators: &decorators[3] },
        Owner { declaration: declaration("Pipe", 660, 680), decorators: &decorators[4] },
    ];
    let alias = [Property::Pair("alias", Written(Span(240, 247), Value::String("selected")))];
    let aliased_model = [Written(Span(235, 250), Value::Object(&alias))];
    let target = declaration("Target", 805, 819);
    let content_options = [
        Property::Pair("read", Written(Span(350, 355), Value::Reference(target))),
        Property::Pair("read", Written(Span(356, 360), Value::Unknown)),
        Property::Pair("descendants", Written(Span(363, 368), Value::Boolean(false))),
    ];
    let content_args = [
        Written(Span(333, 340), Value::Unknown),
        Written(Span(345, 370), Value::Object(&content_options)),
    ];
    let view_args = [Written(Span(280, 287), Value::String("panel"))];
    let mut shadow = member_call(owner, "shadow", 380, "input", Form::Call, &[]);
    shadow.api.resolved = declaration("input", 820, 830);
    let mut foreign = member_call(owner, "foreign", 430, "input", Form::Call, &[]);
    foreign.api.package = "foreign";
    let unsupported = member_call(owner, "unsupported", 480, "output", Form::Required, &[]);
    let mut competing = member_call(owner, "competing", 530, "output", Form::Call, &[]);
    if let Site::Member { competing, .. } = &mut competing.site {
        *competing = true;
    }
    let mut version = member_call(owners[1].declaration, "unsupported_version", 690, "input", Form::Call, &[]);
    version.api.version = "20.0.0";
    let mut stale_manifest = member_call(owner, "stale_manifest", 40, "input", Form::Call, &[]);
    stale_manifest.api.current_manifest_witness = "changed";
    let calls = [
        member_call(owner, "plain", 90, "input", Form::Call, &[]),
        member_call(owner, "required", 130, "input", Form::Required, &[]),
        member_call(owner, "event", 170, "output", Form::Call, &[]),
        member_call(owner, "model", 5, "model", Form::Call, &[]),
        member_call(owner, "choice", 220, "model", Form::Required, &aliased_model),
        member_call(owner, "panel", 265, "viewChild", Form::Required, &view_args),
        member_call(owner, "content", 325, "contentChild", Form::Call, &content_args),
        shadow, foreign, unsupported, competing, version, stale_manifest,
    ];
    let snapshot = Snapshot {
        file: FILE, revision: REVISION, current_revision: REVISION, length: 900,
        witnesses_current: true, owners: &owners, calls: &calls,
    };
    let result = evaluate(plan, &snapshot);
    assert_eq!(result.roles.iter().map(|(_, role, _)| *role).collect::<Vec<_>>(),
        [Role::Component, Role::Directive, Role::Service, Role::Module, Role::Pipe]);
    let expected = [
        (Relation::HasInput, "plain", Some("plain"), 0),
        (Relation::HasInput, "required", Some("required"), 1),
        (Relation::HasOutput, "event", Some("event"), 2),
        (Relation::HasInput, "model", Some("model"), 3),
        (Relation::HasOutput, "model", Some("modelChange"), 3),
        (Relation::HasInput, "choice", Some("selected"), 4),
        (Relation::HasOutput, "choice", Some("selectedChange"), 4),
        (Relation::HasViewQuery, "panel", None, 5),
        (Relation::HasContentQuery, "content", None, 6),
    ];
    assert_eq!(result.facts.len(), expected.len());
    for (fact, (relation, name, public, index)) in result.facts.iter().zip(expected) {
        let call = &calls[index];
        let Site::Member { member, .. } = &call.site else { unreachable!() };
        assert_eq!((fact.relation, fact.member.name, fact.public_name.as_deref()), (relation, name, public));
        assert_eq!((fact.owner, fact.member, fact.site), (Some(owner), *member, call.span));
        assert_eq!((fact.provenance.api, fact.provenance.written_api, fact.form),
            (call.api.resolved, call.api.written, call.api.form));
        assert_eq!(fact.provenance.digest, digest(ANGULAR));
    }
    assert_eq!(result.facts[7].locator, Some(Evidence::String("panel", Span(280, 287))));
    assert_eq!(result.facts[8].locator, Some(Evidence::Unresolved("unsupported_or_unproved_value", Span(333, 340))));
    assert_eq!(result.facts[8].options, [
        ("read", Evidence::Unresolved("duplicate_property", Span(345, 370))),
        ("descendants", Evidence::Boolean(false, Span(363, 368))),
    ]);
    let expanded = evaluate(growth, &snapshot);
    assert_eq!(result.facts, expanded.facts);
    assert_eq!(result.dispatches, expanded.dispatches);

    let stale = Snapshot { current_revision: "changed", ..snapshot };
    assert!(evaluate(plan, &stale).facts.is_empty());
    let retired = Snapshot { owners: &[], ..snapshot };
    assert!(evaluate(plan, &retired).facts.is_empty());
    let refreshed = Snapshot { ..snapshot };
    assert_eq!(evaluate(plan, &refreshed).facts, result.facts);

    let repeats = 10_000;
    for (label, candidate) in [("base", plan), ("growth", growth), ("base-repeat", plan)] {
        let start = Instant::now();
        for _ in 0..repeats {
            black_box(evaluate(black_box(candidate), black_box(&snapshot)));
        }
        println!("{label}: demands={} dispatches={} evaluation_ns_per_snapshot={}",
            candidate.demands.len(), result.dispatches, start.elapsed().as_nanos() / repeats);
    }
}

fn profile_only(base: &Plan, extended: &Plan) {
    let target = declaration("EnterpriseAdapter", 100, 120);
    let property = declaration("adapter", 31, 50);
    let written = Written(Span(41, 49), Value::Reference(target));
    let properties = [Property::Pair("adapter", written)];
    let arguments = [Written(Span(30, 51), Value::Object(&properties))];
    let calls = [Call {
        api: api("@example/enterprise", "configure", Form::Call, 22),
        span: Span(22, 52), arguments: &arguments, unsupported_form: false,
        site: Site::ObjectMember { member: property, argument: 0, value: written.0, competing: false },
    }];
    let snapshot = Snapshot {
        file: FILE, revision: REVISION, current_revision: REVISION, length: 130,
        witnesses_current: true, owners: &[], calls: &calls,
    };
    assert!(evaluate(base, &snapshot).facts.is_empty());
    let result = evaluate(extended, &snapshot);
    let [fact] = result.facts.as_slice() else { panic!("expected exactly one neutral reference") };
    assert_eq!(fact.relation, Relation::ReferencesValue);
    assert_eq!(fact.member, property);
    assert_eq!(fact.locator, Some(Evidence::Reference(target, written.0)));
    assert_eq!(fact.provenance.profile, "enterprise-fixture");
}

fn main() -> Result<()> {
    let directory = std::env::args_os().nth(1).ok_or("pass a new output directory")?;
    let directory = Path::new(&directory);
    std::fs::create_dir(directory)?;
    let start = Instant::now();
    let base = catalog(&directory.join("base.sqlite"), &[("angular-fixture", ANGULAR)])?;
    println!("base packaging_and_admission_us={}", start.elapsed().as_micros());
    let enterprise = std::fs::read(
        std::env::args_os().nth(2).ok_or("pass the enterprise profile path")?
    )?;
    let extended = catalog(&directory.join("extended.sqlite"), &[
        ("angular-fixture", ANGULAR), ("enterprise-fixture", &enterprise),
    ])?;

    let mut growth = serde_json::json!({"engine": 1, "id": "irrelevant", "revision": 1, "package": "unrelated", "version": "1.0.0", "authority": "research:fixture", "rules": []});
    let rules = growth["rules"].as_array_mut().ok_or("rules")?;
    for index in 0..1000 {
        let name = format!("Irrelevant{index}");
        rules.push(serde_json::json!({
            "id": name, "export": name, "form": "decorator",
            "operation": {"operator": "role", "role": "Pipe"}
        }));
    }
    let growth_path = directory.join("growth.sqlite");
    let growth_bytes = serde_json::to_vec(&growth)?;
    let start = Instant::now();
    let growth_plan = catalog(&growth_path, &[("angular-fixture", ANGULAR), ("irrelevant", &growth_bytes)])?;
    println!("growth packaging_and_admission_us={}", start.elapsed().as_micros());

    let stale_trust = HashMap::from([("angular-fixture".to_owned(), digest(ANGULAR))]);
    assert!(Plan::load(&growth_path, &stale_trust).is_err());
    let start = Instant::now();
    black_box(Plan::load(&directory.join("base.sqlite"), &stale_trust)?);
    println!("base load_and_compile_us={}", start.elapsed().as_micros());
    let growth_trust = HashMap::from([("angular-fixture".to_owned(), digest(ANGULAR)), ("irrelevant".to_owned(), digest(&growth_bytes))]);
    let start = Instant::now();
    black_box(Plan::load(&growth_path, &growth_trust)?);
    println!("growth load_and_compile_us={}", start.elapsed().as_micros());

    let mut invalid: serde_json::Value = serde_json::from_slice(ANGULAR)?;
    invalid["rules"][0]["operation"]["operator"] = "unknown".into();
    let invalid_bytes = serde_json::to_vec(&invalid)?;
    let invalid_path = directory.join("unknown.sqlite");
    package(&invalid_path, &[&invalid_bytes])?;
    let invalid_trust = HashMap::from([("angular-fixture".to_owned(), digest(&invalid_bytes))]);
    assert!(Plan::load(&invalid_path, &invalid_trust).is_err());
    let mut replacement: serde_json::Value = serde_json::from_slice(ANGULAR)?;
    replacement["revision"] = 2.into();
    let replacement_path = directory.join("replacement.sqlite");
    let revision = catalog(&replacement_path, &[("angular-fixture", &serde_json::to_vec(&replacement)?)])?;
    assert_eq!(revision.demands, base.demands);
    assert_eq!(base.find(CORE, "19.0.0", "Component", Form::Decorator).unwrap().revision, 1);
    assert_eq!(revision.find(CORE, "19.0.0", "Component", Form::Decorator).unwrap().revision, 2);
    assert!(Plan::load(&replacement_path, &stale_trust).is_err());

    angular(&base, &growth_plan);
    profile_only(&base, &extended);
    println!("A-D fixture assertions passed; evaluator performs no native capture or source I/O");
    Ok(())
}

