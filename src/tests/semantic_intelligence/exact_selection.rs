use super::{Refusal, select_exact, typescript};
use crate::ir::typescript_resolution::TypeScriptAuthority;

#[test]
fn semantic_intelligence_grouped_callee_preserves_exact_reference_and_invocation() {
    use crate::ir::typescript_resolution::declaration_facets::ExpressionValue;

    let root = tempfile::tempdir().unwrap();
    crate::tests::angular_authority_fixture::install(root.path());
    let file = root.path().join("app.ts");
    let source = r#"
        import { Component } from '@angular/core';
        import * as core from '@angular/core';
        Component({});
        (( /* preserved span */ Component))({});
        core.Component({});
        (core.Component)({});
        (0, core.Component)({});
        (core?.Component)({});
    "#;
    std::fs::write(&file, source).unwrap();
    let authority = TypeScriptAuthority::capture_with_demands(
        &file,
        source,
        &[root.path().into()],
        None,
        &[],
        &[("@angular/core", "Component")],
    );
    let calls = &authority.invocation_facets;
    let expected = [
        ("Component({})", "Component"),
        ("(( /* preserved span */ Component))({})", "Component"),
        ("core.Component({})", "core.Component"),
        ("(core.Component)({})", "core.Component"),
    ];
    assert_eq!(calls.len(), expected.len());
    for (call, (written, target)) in calls.iter().zip(expected) {
        assert_eq!(&source[call.expression.start..call.expression.end], written);
        let ExpressionValue::Call(callee, arguments) = &call.expression.value else {
            panic!("expected a native call facet");
        };
        assert_eq!(&source[callee.start..callee.end], target);
        assert_eq!(arguments.len(), 1);
        assert!(authority.admits_demanded_structure(
            &call.source,
            &call.source_hash,
            &call.expression
        ));
    }
}

#[test]
fn semantic_intelligence_tagged_template_does_not_supply_ordinary_call_proof() {
    let root = tempfile::tempdir().unwrap();
    crate::tests::angular_authority_fixture::install(root.path());
    let file = root.path().join("app.ts");
    let source = "import { Component } from '@angular/core'; Component({}); Component`a ${1}`;";
    std::fs::write(&file, source).unwrap();
    let authority = TypeScriptAuthority::capture_with_demands(
        &file,
        source,
        &[root.path().into()],
        None,
        &[],
        &[("@angular/core", "Component")],
    );
    let [call] = authority.invocation_facets.as_slice() else {
        panic!("expected one ordinary invocation");
    };
    assert_eq!(
        &source[call.expression.start..call.expression.end],
        "Component({})"
    );
}

#[test]
fn semantic_intelligence_optional_calls_do_not_supply_unqualified_native_call_proof() {
    let root = tempfile::tempdir().unwrap();
    crate::tests::angular_authority_fixture::install(root.path());
    let file = root.path().join("app.ts");
    let source = r#"
        import { Component } from '@angular/core';
        import * as core from '@angular/core';
        Component({});
        Component?.({});
        core.Component({});
        core?.Component({});
        core.Component?.({});
    "#;
    std::fs::write(&file, source).unwrap();
    let authority = TypeScriptAuthority::capture_with_demands(
        &file,
        source,
        &[root.path().into()],
        None,
        &[],
        &[("@angular/core", "Component")],
    );
    let calls: Vec<_> = authority
        .invocation_facets
        .iter()
        .map(|call| &source[call.expression.start..call.expression.end])
        .collect();
    assert_eq!(calls, ["Component({})", "core.Component({})"]);
}

#[test]
fn semantic_intelligence_written_boolean_requires_unique_native_occurrence() {
    use crate::semantic_intelligence::recognition::Evidence;

    let root = tempfile::tempdir().unwrap();
    crate::tests::angular_authority_fixture::install(root.path());
    let file = root.path().join("app.ts");
    let source = r#"
        import { Component } from '@angular/core';
        const options = {standalone: false};
        @Component({standalone: true}) export class Enabled {}
        @Component({'standalone': true}) export class Quoted {}
        @Component({standalone: false}) export class Disabled {}
        @Component({}) export class Missing {}
        @Component({standalone: true, standalone: true}) export class Repeated {}
        @Component({standalone: true, ...options}) export class Dynamic {}
    "#;
    std::fs::write(&file, source).unwrap();
    let authority = TypeScriptAuthority::capture_with_demands(
        &file,
        source,
        &[root.path().into()],
        None,
        &["standalone"],
        &[("@angular/core", "Component")],
    );
    let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
    let operation = typescript::Operation::open(&authority, source, generation, None).unwrap();
    for (name, expected) in [
        ("Enabled", Evidence::Proved),
        ("Quoted", Evidence::Proved),
        ("Disabled", Evidence::Disproved),
        ("Missing", Evidence::Unknown),
        ("Repeated", Evidence::Unknown),
        ("Dynamic", Evidence::Unknown),
    ] {
        let facet = authority
            .declaration_facets
            .iter()
            .find(|facet| facet.declaration.name == name)
            .unwrap();
        assert_eq!(
            operation.written_boolean(&facet.declaration, &facet.decorators[0], "standalone", true),
            Ok(expected),
            "{name}"
        );
    }
    let facet = authority
        .declaration_facets
        .iter()
        .find(|facet| facet.declaration.name == "Enabled")
        .unwrap();
    assert_eq!(
        operation.written_boolean(
            &facet.declaration,
            &facet.decorators[0],
            "unrequested",
            true
        ),
        Err(Refusal::MissingProof),
    );
}

#[test]
fn exact_selection_retains_native_proof_and_refuses_unproved_or_different_identity() {
    let root = tempfile::tempdir().unwrap();
    crate::tests::angular_authority_fixture::install(root.path());
    let file = root.path().join("app.ts");
    let source = "import {Component as Mark} from '@angular/core'; @Mark({}) export class Panel {}";
    std::fs::write(&file, source).unwrap();
    let authority = TypeScriptAuthority::capture(&file, source, &[root.path().into()]);
    let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
    let operation = typescript::Operation::open(&authority, source, generation, None).unwrap();
    assert!(std::ptr::eq(operation.authority(), &authority));
    assert_eq!(
        typescript::Operation::open(&authority, "", generation, None).err(),
        Some(Refusal::Stale),
    );
    assert_eq!(
        typescript::Operation::open(&authority, source, generation ^ 1, None).err(),
        Some(Refusal::IncompatibleAuthority),
    );
    let endpoint = &authority
        .package_exports
        .iter()
        .find(|proof| proof.declaration.name == "Component")
        .unwrap()
        .declaration;
    let receipt = || typescript::package_export(&authority, endpoint, "@angular/core");
    let witness = select_exact(receipt(), endpoint).unwrap();
    assert!(
        authority
            .witnesses
            .iter()
            .any(|proof| std::ptr::eq(proof, witness))
    );

    let mut different = endpoint.clone();
    different.start += 1;
    assert_eq!(
        select_exact(receipt(), &different),
        Err(Refusal::DifferentIdentity)
    );
    assert_eq!(
        select_exact(
            typescript::package_export(&authority, endpoint, "foreign"),
            endpoint
        ),
        Err(Refusal::MissingProof),
    );
}

#[test]
fn semantic_intelligence_argument_and_property_qualification_are_independent() {
    use super::{WrittenProperty, required_and_optional};

    assert_eq!(required_and_optional([1, 2].into_iter()), Ok((1, Some(2))));
    assert_eq!(required_and_optional([1].into_iter()), Ok((1, None)));
    assert_eq!(
        required_and_optional([1, 2, 3].into_iter()),
        Err(Refusal::CompetingProof),
    );
    let mut conflicting = WrittenProperty::default();
    conflicting.record(Some("same spelling"));
    conflicting.record(Some("same spelling"));
    let mut independent = WrittenProperty::default();
    independent.record(Some(false));
    assert_eq!(conflicting.qualify(), Some(Err(Refusal::CompetingProof)));
    assert_eq!(independent.qualify(), Some(Ok(false)));
    assert_eq!(WrittenProperty::<bool>::default().qualify(), None);
}

#[test]
fn semantic_intelligence_demand_coverage_is_exact_and_refuses_competing_occurrences() {
    let root = tempfile::tempdir().unwrap();
    crate::tests::angular_authority_fixture::install(root.path());
    let file = root.path().join("app.ts");
    let source = "import {Component} from '@angular/core'; @Component({}) export class Panel {}";
    std::fs::write(&file, source).unwrap();
    let mut authority = TypeScriptAuthority::capture(&file, source, &[root.path().into()]);
    let occurrence = authority.demanded_occurrences.iter().find(|site| {
        site.source == authority.source
            && matches!(&site.value,
                crate::ir::typescript_resolution::demanded_occurrences::DemandedValue::Structure { kind, .. }
                if kind == "decorator")
    }).unwrap().clone();
    let lookup = |authority: &TypeScriptAuthority| {
        authority
            .select_demanded_occurrence(
                &occurrence.source,
                &occurrence.source_hash,
                occurrence.start,
                occurrence.end,
            )
            .map(|result| result.value.clone())
    };
    assert_eq!(lookup(&authority), Ok(occurrence.value.clone()));
    assert_eq!(
        authority
            .select_demanded_occurrence(
                &occurrence.source,
                "incorrect revision",
                occurrence.start,
                occurrence.end,
            )
            .err(),
        Some(Refusal::DifferentIdentity),
    );
    let span = (occurrence.start, occurrence.end);
    let check_set = |authority: &TypeScriptAuthority, spans| {
        authority
            .select_demanded_set(&occurrence.source, &occurrence.source_hash, spans)
            .map(|[first, second]| std::ptr::eq(first, second))
    };
    assert_eq!(check_set(&authority, [span, span]), Ok(true));
    assert_eq!(
        check_set(&authority, [span, (0, 0)]),
        Err(Refusal::MissingProof)
    );
    authority.demanded_occurrences.push(occurrence.clone());
    assert_eq!(lookup(&authority), Err(Refusal::CompetingProof));
    assert_eq!(
        check_set(&authority, [span, span]),
        Err(Refusal::CompetingProof)
    );
}

#[test]
fn semantic_intelligence_capture_coverage_is_checked_per_projection() {
    let root = tempfile::tempdir().unwrap();
    crate::tests::angular_authority_fixture::install(root.path());
    let file = root.path().join("app.ts");
    let source = "import {Component} from '@angular/core'; @Component({}) export class Panel {}";
    std::fs::write(&file, source).unwrap();
    let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
    let authority = TypeScriptAuthority::capture_with_demands(
        &file,
        source,
        &[root.path().into()],
        None,
        &["selector", "imports", "selector"],
        &[("@angular/core", "Component")],
    );
    let operation = typescript::Operation::open(&authority, source, generation, None).unwrap();
    let projection = [("@angular/core", "Component")];
    assert_eq!(
        operation.require_acquisition(&["imports", "selector"], &projection),
        Ok(())
    );
    assert_eq!(
        operation.require_acquisition(&["imports", "providers"], &projection),
        Err(Refusal::MissingProof)
    );
    assert_eq!(
        operation.require_acquisition(&["selector"], &projection),
        Ok(())
    );
    assert_eq!(
        operation.require_acquisition(&["selector"], &[("@angular/core", "Directive")]),
        Err(Refusal::MissingProof),
    );

    let restored: TypeScriptAuthority =
        serde_json::from_slice(&serde_json::to_vec(&authority).unwrap()).unwrap();
    let operation = typescript::Operation::open(&restored, source, generation, None).unwrap();
    assert_eq!(
        operation.require_acquisition(&["selector"], &projection),
        Err(Refusal::MissingProof)
    );
}

#[test]
fn semantic_intelligence_package_proof_reconciles_equivalence_and_conflict() {
    let root = tempfile::tempdir().unwrap();
    crate::tests::angular_authority_fixture::install(root.path());
    let file = root.path().join("app.ts");
    let source = "import {Component} from '@angular/core'; @Component({}) export class Panel {}";
    std::fs::write(&file, source).unwrap();
    let mut authority = TypeScriptAuthority::capture(&file, source, &[root.path().into()]);
    let proof = authority
        .package_exports
        .iter()
        .find(|proof| proof.declaration.name == "Component")
        .unwrap()
        .clone();
    let identity = proof.declaration.clone();
    use super::recognition::Evidence;

    let observation =
        typescript::package_observation(&authority, &identity, "@angular/core").unwrap();
    assert_eq!(
        observation.applies(&identity, proof.version.as_deref()),
        Evidence::Proved
    );
    assert_eq!(
        observation.applies(&identity, Some("0.0.0-other")),
        Evidence::Disproved
    );
    let mut another_scope = identity.clone();
    another_scope.source = root.path().join("different-package/index.d.ts");
    assert_eq!(
        observation.applies(&another_scope, proof.version.as_deref()),
        Evidence::Unknown
    );
    assert_eq!(
        typescript::package_applicability(&authority, &identity, "foreign")(None),
        Evidence::Unknown,
    );
    let mut competing = proof.clone();
    authority.package_exports.push(proof);
    assert!(
        select_exact(
            typescript::package_export(&authority, &identity, "@angular/core"),
            &identity
        )
        .is_ok()
    );
    competing.version = Some("0.0.0-competing".into());
    authority.package_exports.push(competing);
    assert_eq!(
        typescript::package_applicability(&authority, &identity, "@angular/core")(None),
        Evidence::Unknown
    );
    assert_eq!(
        typescript::package_export(&authority, &identity, "@angular/core").err(),
        Some(Refusal::CompetingProof)
    );
}
