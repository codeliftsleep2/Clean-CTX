use super::*;
use crate::angular_meta::class_role_authority::resolve_role_claim;
use crate::semantic_intelligence::catalog::{Atom, builtin_roles};
use crate::semantic_intelligence::recognition::Evidence;

#[test]
fn semantic_catalog_shadow_compares_the_angular_class_role_family_at_artifact_boundary() {
    use crate::{
        angular_meta::decorators::ClassKind,
        compression::Fidelity,
        mcp::semantic_compilation::compile::{CompilationRequest, compile_source_artifact},
    };

    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    crate::tests::angular_authority_fixture::install(root);
    let package_type = root.join("node_modules/@angular/core/index.d.ts");
    let mut exports = std::fs::read_to_string(&package_type).unwrap();
    exports.push_str(
        "\nexport declare function Directive(metadata?: unknown): any;
         export declare function NgModule(metadata?: unknown): any;
         export declare function Pipe(metadata?: unknown): any;\n",
    );
    std::fs::write(package_type, exports).unwrap();
    std::fs::write(
        root.join("foreign.ts"),
        "export function Component(_: unknown) {}",
    )
    .unwrap();
    let file = root.join("app.ts");
    let source = "
import {Component as Mark, Directive, Injectable, NgModule, Pipe} from '@angular/core';
import {Component as Foreign} from './foreign';
@Mark({standalone: true, uncapturedProfileField: true}) export class Panel {}
@Mark({standalone: false, uncapturedProfileField: false}) export class AnotherPanel {}
@Directive({}) export class Behavior {}
@Injectable() export class Service {}
@NgModule({declarations: [Panel, AnotherPanel, Behavior], exports: [Panel]}) export class Module {}
@Pipe({name: 'label'}) export class Label {}
@Mark({standalone: true, uncapturedProfileField: true}) @Directive({}) export class Contested {}
@Foreign({}) export class Lookalike {}
";
    std::fs::write(&file, source).unwrap();
    let scopes = [root.to_path_buf()];
    let canonical = file.to_str().unwrap();
    let config = crate::tests::test_config();
    crate::work_observations_af_perf_002::reset();
    let artifact = compile_source_artifact(CompilationRequest {
        file_path: canonical,
        source,
        fidelity: Fidelity::High,
        config: &config,
        authorized_roots: &scopes,
        typescript_project: None,
        focus: None,
        skip_set: None,
        path_alias: canonical,
        previous_version: 0,
        canonical_owner: canonical,
        #[cfg(feature = "csharp")]
        csharp_authority: None,
    })
    .unwrap();
    let work = crate::work_observations_af_perf_002::snapshot();
    assert_eq!(
        work.angular_composition_target_roles,
        3,
        "three exact targets supply four relationships",
    );
    assert_eq!(
        work.angular_embedded_dispatches, 6,
        "composition and local class projection share the five native exports and the foreign refusal",
    );

    let role_for = |head: &str, tail: &str| {
        let start = source.find(head).unwrap();
        let class = source[start..].split_once(tail).unwrap().0;
        crate::angular_meta::class_role_authority::class_role(
            source,
            &source[start..start + class.len() + tail.len()],
            start,
            artifact.typescript_authority(),
        )
        .map(|role| role.kind)
    };
    for (head, tail, expected) in [
        (
            "@Mark({standalone: true",
            "class Panel {}",
            ClassKind::Component,
        ),
        (
            "@Directive({}) export",
            "class Behavior {}",
            ClassKind::Directive,
        ),
        ("@Injectable()", "class Service {}", ClassKind::Service),
        ("@NgModule(", "class Module {}", ClassKind::Module),
        ("@Pipe(", "class Label {}", ClassKind::Pipe),
    ] {
        assert_eq!(role_for(head, tail), Some(expected), "{tail}");
    }
    assert!(role_for("@Foreign({})", "class Lookalike {}").is_none());
    let mut stale = artifact.typescript_authority().clone();
    stale
        .declaration_facets
        .iter_mut()
        .find(|facet| facet.declaration.name == "Panel")
        .unwrap()
        .declaration
        .source_hash
        .push_str("-stale");
    let start = source.find("@Mark({standalone: true").unwrap();
    let end = start + source[start..].find("class Panel {}").unwrap() + "class Panel {}".len();
    assert!(
        crate::angular_meta::class_role_authority::class_role(
            source,
            &source[start..end],
            start,
            &stale,
        )
        .is_none()
    );
    let contested = "@Mark({standalone: true, uncapturedProfileField: true}) @Directive";
    assert!(role_for(contested, "class Contested {}").is_none());

    let package = builtin_roles(
        "angular",
        "@angular/core",
        "angular:class-role",
        &[
            ("Component", "Component"),
            ("Directive", "Directive"),
            ("Injectable", "Service"),
            ("NgModule", "Module"),
            ("Pipe", "Pipe"),
        ],
    );
    let compile = |package| {
        // One recognition clause plus its optional written-boolean term.
        let expression_bound = NonZeroUsize::new(2).unwrap();
        let candidate_bound = NonZeroUsize::new(2).unwrap();
        super::super::super::Plan::compile([package], candidate_bound, expression_bound, |claim| {
            Some(claim.to_owned())
        })
        .unwrap()
    };
    let mut shadow = Shadow {
        approval_dependencies: Vec::new(),
        #[cfg(feature = "csharp")]
        mvc_actions: None,
        #[cfg(feature = "java")]
        java_captures: Default::default(),
        http_bindings: Default::default(),
        #[cfg(feature = "csharp")]
        evaluated_references: None,
        #[cfg(feature = "csharp")]
        http_candidates: std::num::NonZeroUsize::MIN,
        workspace: root.to_path_buf(),
        database: root.join("unused-in-memory-plan.sqlite"),
        scope: WorkspaceScope::new(root.to_str(), &[]).unwrap(),
        active: Snapshot {
            epoch: 1,
            revisions: Vec::new(),
            plan: Arc::new(compile(package.clone())),
        },
    };
    let mut successor = package.clone();
    successor.rules.retain(|rule| rule.export != "Component");
    // Keep the activation file outside the captured TypeScript directory inventory.
    let catalog_state = tempfile::tempdir().unwrap();
    let role_witness = catalog_state.path().join("catalog-activation");
    std::fs::write(&role_witness, "admitted").unwrap();
    let dependency = crate::layers::meta::semantic::SemanticDependency::current(
        role_witness.to_str().unwrap().into(),
    );
    let mut compiler = crate::ir::compiler::IRCompiler::new();
    compiler.set_config(config.clone());
    let installed = crate::angular_meta::class_role_authority::InstalledRolePlan {
        plan: Some(Arc::new(compile(successor))),
        scope: shadow.scope.clone(),
        dependencies: vec![dependency.clone()],
    };
    compiler.add_language_layer(Box::new(crate::ir::layers::typescript::TypeScriptLayer::new()));
    let compile_installed = |compiler: &mut crate::ir::compiler::IRCompiler| {
        compiler.typescript_authority = Some(artifact.typescript_authority().clone());
        compiler.installed_angular_roles = Some(installed.clone());
        let (language, query) = crate::compression::language::language_for_extension("ts").unwrap();
        compiler.compile_focused(source, canonical, Some(canonical), language, query, Fidelity::High, None, None).unwrap();
    };
    compile_installed(&mut compiler);
    assert!(!compiler.semantic_edges.iter().any(|edge| {
        edge.layer == "angular" && edge.subject.entity_type == "Component" && edge.subject.name == "Panel"
    }));
    assert!(compiler.semantic_edges.iter().any(|edge| {
        edge.layer == "angular" && edge.subject.entity_type == "Directive" && edge.subject.name == "Behavior"
    }));
    assert!(compiler.semantic_dependencies.contains(&dependency));
    std::fs::write(&role_witness, "superseded").unwrap();
    compile_installed(&mut compiler);
    assert!(!compiler.semantic_edges.iter().any(|edge| {
        edge.layer == "angular" && matches!(edge.subject.entity_type, "Component" | "Directive")
    }));
    assert!(compiler.semantic_edges.iter().any(|edge| edge.subject.domain == "builtin"));
    let results = shadow
        .compare(
            artifact.typescript_authority(),
            source,
            artifact.semantic_edges(),
        )
        .unwrap();
    assert_eq!(results.agreed, 6);
    assert_eq!(results.different, 0);
    assert_eq!(results.competing, 1);
    assert_eq!(results.unresolved, 1);
    assert_eq!(results.package_observations, 6);
    let mut ambiguous = artifact.typescript_authority().clone();
    let contested = ambiguous
        .declaration_facets
        .iter_mut()
        .find(|facet| facet.declaration.name == "Contested")
        .unwrap();
    let candidates = contested
        .decorators
        .iter()
        .map(|site| match &site.callee.value {
            ExpressionValue::Reference(Resolution::Resolved(endpoint)) => endpoint.clone(),
            _ => panic!("expected a resolved decorator"),
        })
        .collect();
    contested.decorators[1].callee.value =
        ExpressionValue::Reference(Resolution::Ambiguous(candidates));
    let owner = contested.declaration.clone();
    assert!(
        crate::angular_meta::class_role_authority::declaration_role(&ambiguous, &owner).is_none()
    );
    assert!(
        crate::angular_meta::class_role_authority::unique_decorator_role(
            &ambiguous,
            ambiguous.declaration_facet(&owner).unwrap(),
        )
        .is_none()
    );
    let observed = shadow
        .compare(&ambiguous, source, artifact.semantic_edges())
        .unwrap();
    assert_eq!(observed.competing, results.competing);
    assert_eq!(observed.agreed, results.agreed);
    let mut removed_ambiguous = ambiguous.clone();
    let contested = removed_ambiguous.declaration_facets.iter_mut()
        .find(|facet| facet.declaration == owner).unwrap();
    let ExpressionValue::Reference(Resolution::Ambiguous(candidates)) =
        &mut contested.decorators[1].callee.value
    else {
        panic!("expected competing decorator evidence");
    };
    candidates.retain(|candidate| candidate.name == "Directive");
    let mut competing = candidates[0].clone();
    competing.start += 1;
    candidates.push(competing);
    let mut without_directive = package.clone();
    without_directive.rules.retain(|rule| rule.export != "Directive");
    shadow.active.plan = Arc::new(compile(without_directive));
    let observed = shadow.compare(&removed_ambiguous, source, artifact.semantic_edges()).unwrap();
    assert_eq!(observed.competing, 1, "a retired dispatch cannot settle a competing native identity");
    shadow.active.plan = Arc::new(compile(package.clone()));
    let mut duplicate = artifact.typescript_authority().clone();
    let panel = duplicate
        .declaration_facets
        .iter_mut()
        .find(|facet| facet.declaration.name == "Panel")
        .unwrap();
    let mut repeated = panel.decorators[0].clone();
    repeated.start += 1;
    panel.decorators.push(repeated);
    let observed = shadow
        .compare(&duplicate, source, artifact.semantic_edges())
        .unwrap();
    assert_eq!(observed.agreed + 1, results.agreed);
    assert_eq!(observed.competing, results.competing + 1);
    assert_eq!(observed.non_unique_role_owners, 1);
    let marker = "@Mark({standalone: true, uncapturedProfileField: true}) @Directive";
    let start = source.find(marker).unwrap();
    let tail = "class Contested {}";
    let end = start + source[start..].find(tail).unwrap() + tail.len();
    assert!(
        crate::angular_meta::class_role_authority::class_role(
            source,
            &source[start..end],
            start,
            &ambiguous,
        )
        .is_none()
    );
    assert_eq!(
        (
            results.relationships.agreed,
            results.relationships.missing,
            results.relationships.extra
        ),
        (4, 0, 0)
    );
    assert_eq!(
        (results.role_occurrence_proofs, results.role_rule_origins),
        (6, 6)
    );
    let mut enrolled_peer = artifact.semantic_edges().to_vec();
    let mut peer_edge = enrolled_peer
        .iter()
        .find(|edge| edge.relation == crate::layers::meta::semantic::SemanticRelation::DeclaresInModule)
        .unwrap()
        .clone();
    let Some(CanonicalEndpoint::Declaration { declaration, .. }) = &mut peer_edge.object.canonical else {
        panic!("expected a source-owned Angular declaration");
    };
    declaration.source = root.join("foreign.ts");
    enrolled_peer.push(peer_edge);
    let compared = shadow.compare(artifact.typescript_authority(), source, &enrolled_peer).unwrap();
    assert_eq!(compared.relationships.unresolved, results.relationships.unresolved + 1);
    assert_eq!(compared.relationships.missing, results.relationships.missing);
    let mut shifted = artifact.semantic_edges().to_vec();
    let site = shifted
        .iter_mut()
        .filter(|edge| {
            edge.relation == crate::layers::meta::semantic::SemanticRelation::ExportsFromModule
        })
        .find_map(|edge| match &mut edge.subject.canonical {
            Some(CanonicalEndpoint::Declaration { site, .. }) => site.as_mut(),
            _ => None,
        })
        .unwrap();
    site.0 += 1;
    let shifted = shadow
        .compare(artifact.typescript_authority(), source, &shifted)
        .unwrap();
    assert_eq!(
        (
            shifted.relationships.agreed,
            shifted.relationships.missing,
            shifted.relationships.extra
        ),
        (3, 1, 1)
    );

    let mut without_pipe = package.clone();
    let mut unrelated = without_pipe.descriptors[0].clone();
    unrelated.name = "angular:unrelated".into();
    without_pipe.descriptors.push(unrelated);
    let unrelated_rule = without_pipe
        .rules
        .iter_mut()
        .find(|rule| rule.export == "Pipe")
        .unwrap();
    unrelated_rule.descriptor = "angular:unrelated".into();
    unrelated_rule.recognition[0] = vec![super::super::super::model::Condition {
        atom: Atom::WrittenBoolean {
            property: "unrelatedProfileField".into(),
            value: true,
        },
        negated: false,
    }];
    shadow.active.plan = Arc::new(compile(without_pipe));
    let pipe = artifact
        .typescript_authority()
        .package_exports
        .iter()
        .find(|export| export.name == "@angular/core" && export.declaration.name == "Pipe")
        .unwrap();
    for (proof, expected) in [
        (Evidence::Proved, Refusal::NoApplicableRule),
        (Evidence::Disproved, Refusal::DifferentIdentity),
        (Evidence::Unknown, Refusal::MissingProof),
    ] {
        assert_eq!(
            resolve_role_claim(&shadow.active.plan, &pipe.declaration, |_| proof).err(),
            Some(expected),
        );
    }
    let removed = shadow
        .compare(
            artifact.typescript_authority(),
            source,
            artifact.semantic_edges(),
        )
        .unwrap();
    assert_eq!(removed.agreed, results.agreed - 1);
    assert_eq!(removed.unresolved, results.unresolved);
    assert_eq!(removed.different, results.different + 1);
    assert_eq!(removed.proved_dispatch_absences, 1);
    assert_eq!(removed.package_observations, results.package_observations);
    assert_eq!(removed.boolean_observations, results.boolean_observations);
    assert_eq!(removed.relationships.agreed, results.relationships.agreed);
    assert_eq!(removed.relationships.missing, 0);
    assert!(removed.uncovered_fields.is_empty());
    let mut incomplete = artifact.typescript_authority().clone();
    let label = incomplete.declaration_facets.iter_mut()
        .find(|facet| facet.declaration.name == "Label").unwrap();
    let mut unresolved = label.decorators[0].clone();
    unresolved.callee.value =
        ExpressionValue::Reference(Resolution::Unresolved("missing runtime binding".into()));
    label.decorators.push(unresolved);
    let unresolved = shadow
        .compare(&incomplete, source, artifact.semantic_edges())
        .unwrap();
    assert_eq!(unresolved.unresolved, removed.unresolved + 1);
    assert_eq!(unresolved.different + 1, removed.different);

    let mut without_module = package.clone();
    without_module.rules.retain(|rule| rule.export != "NgModule");
    shadow.active.plan = Arc::new(compile(without_module));
    let removed_module = shadow
        .compare(
            artifact.typescript_authority(),
            source,
            artifact.semantic_edges(),
        )
        .unwrap();
    assert_eq!(removed_module.proved_dispatch_absences, 1);
    assert_eq!(
        removed_module.relationships.missing,
        results.relationships.agreed
    );
    assert_eq!(
        removed_module.relationships.unresolved,
        results.relationships.unresolved
    );
    assert_eq!(removed_module.relationships.extra, 0);

    let mut versioned = package.clone();
    let pipe = versioned
        .rules
        .iter_mut()
        .find(|rule| rule.export == "Pipe")
        .unwrap();
    pipe.recognition = vec![vec![super::super::super::model::Condition {
        atom: Atom::ExactVersion("99.0.0".into()),
        negated: false,
    }]];
    shadow.active.plan = Arc::new(compile(versioned));
    let excluded = shadow
        .compare(
            artifact.typescript_authority(),
            source,
            artifact.semantic_edges(),
        )
        .unwrap();
    assert_eq!(excluded.proved_dispatch_absences, 0);
    assert_eq!(excluded.different, removed.different);
    assert_eq!(excluded.unresolved, removed.unresolved);
    assert_eq!(excluded.relationships.agreed, results.relationships.agreed);

    let mut qualified = package;
    let component = qualified
        .rules
        .iter_mut()
        .find(|rule| rule.export == "Component")
        .unwrap();
    for clause in &mut component.recognition {
        clause.push(super::super::super::model::Condition {
            atom: Atom::WrittenBoolean {
                property: "standalone".into(),
                value: true,
            },
            negated: false,
        });
    }
    let mut equivalent = component.clone();
    equivalent.id.push_str("-equivalent");
    equivalent.recognition = vec![vec![super::super::super::model::Condition {
        atom: Atom::WrittenBoolean {
            property: "standalone".into(),
            value: false,
        },
        negated: true,
    }]];
    qualified.rules.push(equivalent);
    shadow.active.plan = Arc::new(compile(qualified.clone()));
    let qualified_result = shadow
        .compare_with_acquisition(
            artifact.typescript_authority(),
            source,
            artifact.semantic_edges(),
            |_| panic!("covered evidence must be reused"),
        )
        .unwrap();
    assert_eq!(qualified_result.agreed, 5);
    assert_eq!(qualified_result.different, 1);
    assert_eq!(qualified_result.competing, 1);
    assert_eq!(qualified_result.unresolved, 1);
    assert_eq!(qualified_result.non_unique_role_owners, 0);
    assert_eq!(
        qualified_result.package_observations,
        results.package_observations
    );
    assert_eq!(results.boolean_observations, 0);
    assert_eq!(qualified_result.boolean_observations, 3);
    assert_eq!(qualified_result.uncovered_boolean_demands, 0);
    assert_eq!(
        (
            qualified_result.relationships.agreed,
            qualified_result.relationships.missing,
            qualified_result.relationships.extra
        ),
        (3, 1, 0)
    );
    assert_eq!(
        (
            qualified_result.role_occurrence_proofs,
            qualified_result.role_rule_origins
        ),
        (5, 6)
    );

    for condition in qualified
        .rules
        .iter_mut()
        .flat_map(|rule| rule.recognition.iter_mut().flatten())
    {
        if let Atom::WrittenBoolean { property, .. } = &mut condition.atom {
            *property = "uncapturedProfileField".into();
        }
    }
    let mut irrelevant = qualified.rules[0].clone();
    irrelevant.id = "unused-dispatch".into();
    irrelevant.export = "UnusedDecorator".into();
    irrelevant.recognition = vec![vec![super::super::super::model::Condition {
        atom: Atom::WrittenBoolean {
            property: "mustNotBeAcquired".into(),
            value: true,
        },
        negated: false,
    }]];
    qualified.rules.push(irrelevant);
    shadow.active.plan = Arc::new(compile(qualified));
    let uncovered = shadow
        .compare(
            artifact.typescript_authority(),
            source,
            artifact.semantic_edges(),
        )
        .unwrap();
    assert_eq!(uncovered.agreed, 4);
    assert_eq!(uncovered.unresolved, 4);
    assert_eq!(uncovered.boolean_observations, 3);
    assert_eq!(uncovered.uncovered_boolean_demands, 3);
    assert_eq!(uncovered.relationships.agreed, 1);
    assert_eq!(uncovered.relationships.unresolved, 3);
    assert_eq!(uncovered.relationships.missing, 0);
    let authority = artifact.typescript_authority();
    let recapture = |fields: &BTreeSet<String>| {
        assert_eq!(
            fields.iter().map(String::as_str).collect::<Vec<_>>(),
            ["uncapturedProfileField"]
        );
        authority.recapture_with_fields(source, &scopes, None, fields, None)
    };
    let work = || crate::work_observations_af_perf_002::snapshot().angular_catalog_graph_comparisons;
    let before = work();
    let admitted = shadow
        .compare_with_acquisition(authority, source, artifact.semantic_edges(), recapture)
        .unwrap();
    assert!(admitted.recapture_attempted && admitted.recapture_admitted);
    assert_eq!(work() - before, 1);
    assert_eq!(
        (admitted.agreed, admitted.competing, admitted.unresolved),
        (5, 1, 1)
    );
    assert_eq!(admitted.uncovered_boolean_demands, 0);
    assert!(!authority.covers_acquisition(
        crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION,
        &["uncapturedProfileField"],
        &[],
    ));

    let before = work();
    let refused = shadow
        .compare_with_acquisition(authority, source, artifact.semantic_edges(), |fields| {
            let mut extended = recapture(fields)?;
            extended.declaration_facets.clear();
            Some(extended)
        })
        .unwrap();
    assert!(refused.recapture_attempted && !refused.recapture_admitted);
    assert_eq!(work() - before, 1);
    assert_eq!(refused.uncovered_boolean_demands, 3);
}
