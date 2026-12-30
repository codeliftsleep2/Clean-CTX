use super::{compile, resolved};
use super::super::{RoleDecisions, SemanticRelation, written_invocations};
#[cfg(feature = "angular")]
use super::super::{BaseRole, InstalledClrRolePlan};

#[test]
fn issue_192_written_mapping_operands_use_one_native_invocation_view() {
    let source = r#"using AutoMapper;
        class Mapping : Profile {
            public Mapping() {
                CreateMap<Source, Pair<Destination, int>>();
                this.CreateMap<Source, Destination>();
                CreateMap<Source>();
                var text = "CreateMap<False, Other>()";
                Unrelated<Source, Destination>();
            }
            class Nested { void M() { CreateMap<False, Nested>(); } } struct NestedStruct { void M() { CreateMap<False, Struct>(); } }
        }
        class Foreign { void M() { CreateMap<False, Foreign>(); } }"#;
    let compiler = compile(source);
    let classes = resolved(&compiler);
    let evidence = compiler.invocation_evidence.as_ref().unwrap();
    let view = evidence.view(evidence.source_id(), source).unwrap();
    let revisions = std::collections::HashMap::from([(evidence.source_id(), evidence.source_hash())]);
    let roles = RoleDecisions::new(&classes).with_source_revisions(Some(&revisions));
    crate::compression::capture_pipeline::reset_parse_count();
    crate::work_observations_af_perf_002::reset();
    let mut claims = Vec::new();
    written_invocations::visit_written_mapping_operands(&roles, &view, |operands| {
        assert_eq!(operands.owner, "Mapping");
        let dependencies = operands.dependencies(&roles, &view).unwrap();
        assert_eq!(dependencies.len(), 1);
        assert_eq!(dependencies[0].source_hash.as_deref(), Some(evidence.source_hash()));
        let stale = std::collections::HashMap::from([(evidence.source_id(), "stale-revision")]);
        let stale_roles = RoleDecisions::new(&classes).with_source_revisions(Some(&stale));
        assert!(operands.dependencies(&stale_roles, &view).is_none());
        let [(source_relation, source_span, source), (destination_relation, destination_span, destination)] = operands.operands.as_slice() else { panic!("two written mapping operands") };
        assert_eq!(*source_relation, SemanticRelation::MapsFrom);
        assert_eq!(*destination_relation, SemanticRelation::MapsTo);
        assert_eq!(view.slice(*source_span).unwrap(), *source);
        assert_eq!(view.slice(*destination_span).unwrap(), *destination);
        assert_eq!(operands.origins.len(), 1);
        claims.push(((*source).to_owned(), (*destination).to_owned()));
    });
    assert_eq!(claims, [
        ("Source".to_owned(), "Pair<Destination, int>".to_owned()),
        ("Source".to_owned(), "Destination".to_owned()),
    ]);
    let ordinary = super::super::project_resolved_automapper_edges(&roles, evidence.source_id());
    let has_destination = |name: &str| {
        ordinary.iter().any(|edge| {
            edge.relation == SemanticRelation::MapsTo && edge.object.name == name
        })
    };
    assert!(has_destination("Destination"), "simple operands must agree");
    assert!(has_destination("Pair<Destination, int"), "the written compatibility scanner stops at the first closing angle bracket");
    assert!(!has_destination("Pair<Destination, int>"));
    assert_eq!(crate::compression::capture_pipeline::parse_count(), 0);
    assert_eq!(crate::work_observations_af_perf_002::snapshot().clr_written_invocation_owner_indexes, 1);
    let work = crate::work_observations_af_perf_002::snapshot();
    assert_eq!((work.clr_written_invocation_dispatches, work.clr_written_invocation_recognitions, work.clr_written_operand_validations), (2, 2, 2));
    let mut package: crate::semantic_intelligence::catalog::Package = serde_json::from_str(include_str!("../../dotnet_meta/semantic/native-type-reference.json")).unwrap();
    let mut invalid = package.clone();
    invalid.rules.iter_mut().find(|rule| rule.descriptor == crate::semantic_intelligence::catalog::CLR_WRITTEN_INVOCATION_SLOT).unwrap().recognition[0][0].atom = crate::semantic_intelligence::catalog::Atom::PackageExport;
    assert!(crate::semantic_intelligence::catalog::Plan::compile([invalid], std::num::NonZeroUsize::MIN, std::num::NonZeroUsize::new(4).unwrap(), |claim| Some(claim.to_owned())).is_err());
    let mut short_arity = package.clone();
    short_arity.rules.iter_mut()
        .find(|rule| rule.descriptor == crate::semantic_intelligence::catalog::CLR_WRITTEN_INVOCATION_SLOT)
        .unwrap().recognition.push(vec![crate::semantic_intelligence::catalog::Condition {
            atom: crate::semantic_intelligence::catalog::Atom::WrittenGenericArity(1),
            negated: false,
        }]);
    assert!(matches!(crate::semantic_intelligence::catalog::Plan::compile(
        [short_arity], std::num::NonZeroUsize::MIN, std::num::NonZeroUsize::new(6).unwrap(),
        |claim| Some(claim.to_owned()),
    ), Err(crate::semantic_intelligence::catalog::Error::InvalidRule)));
    let rule = package.rules.iter_mut().find(|rule| rule.descriptor == crate::semantic_intelligence::catalog::CLR_WRITTEN_INVOCATION_SLOT).unwrap();
    rule.export = "AbsentFromSource".into();
    let irrelevant = crate::semantic_intelligence::catalog::Plan::compile([package.clone()], std::num::NonZeroUsize::MIN, std::num::NonZeroUsize::new(4).unwrap(), |claim| Some(claim.to_owned())).unwrap();
    written_invocations::visit_written_mapping_operands(&RoleDecisions::with_plan(&classes, &irrelevant), &view, |_| panic!("irrelevant rule projected an operand"));
    assert_eq!(crate::work_observations_af_perf_002::snapshot().clr_written_invocation_owner_indexes, 1);
    assert_eq!(crate::work_observations_af_perf_002::snapshot().clr_written_operand_validations, 2);
    let rule = package.rules.iter_mut().find(|rule| rule.descriptor == crate::semantic_intelligence::catalog::CLR_WRITTEN_INVOCATION_SLOT).unwrap();
    rule.export = "Unrelated".into();
    rule.claim = r#"{"owner":"mapping_profile","outputs":[{"argument":1,"relation":"MapsFrom"}]}"#.into();
    let compile_plan = |package| crate::semantic_intelligence::catalog::Plan::compile(
        [package], std::num::NonZeroUsize::MIN, std::num::NonZeroUsize::new(4).unwrap(),
        |claim| Some(claim.to_owned()),
    ).unwrap();
    let plan = std::sync::Arc::new(compile_plan(package.clone()));
    let roles = RoleDecisions::with_plan(&classes, &plan);
    let mut changed = Vec::new();
    written_invocations::visit_written_mapping_operands(&roles, &view, |observation| {
        changed.extend(observation.operands.into_iter().map(|(relation, _, value)| (relation, value.to_owned())));
    });
    assert_eq!(changed, [(SemanticRelation::MapsFrom, "Destination".to_owned())]);
    #[cfg(feature = "angular")]
    {
        let root = tempfile::tempdir().unwrap();
        let mut installed = InstalledClrRolePlan {
            scope: crate::workspace::scope::WorkspaceScope::new(root.path().to_str().unwrap(), &[]).unwrap(),
            base_enrolled: false, attribute_enrolled: false, entity_property_enrolled: false,
            written_invocation_enrolled: true, plan: Some(plan.clone()), dependencies: Vec::new(),
        };
        let (roles, digest) = installed.decisions(&classes);
        let mut count = 0;
        written_invocations::visit_written_mapping_operands(&roles, &view, |_| count += 1);
        assert_eq!(count, 1);
        package.rules.retain(|rule| rule.descriptor != crate::semantic_intelligence::catalog::CLR_WRITTEN_INVOCATION_SLOT);
        installed.plan = Some(std::sync::Arc::new(compile_plan(package)));
        let (roles, removed_digest) = installed.decisions(&classes);
        assert_ne!(digest, removed_digest);
        assert!(roles.written_invocation_plan.is_some());
        crate::work_observations_af_perf_002::reset();
        written_invocations::visit_written_mapping_operands(&roles, &view, |_| panic!("removed rule projected an operand"));
        assert_eq!(crate::work_observations_af_perf_002::snapshot().clr_written_invocation_dispatches, 0);
        installed.plan = None;
        let (roles, refused_digest) = installed.decisions(&classes);
        assert_ne!(removed_digest, refused_digest);
        assert!(roles.iter().any(|role| role.base() == Some(BaseRole::MappingProfile)));
        written_invocations::visit_written_mapping_operands(&roles, &view, |_| count += 1);
        assert_eq!(count, 1);
    }
}

#[test]
fn issue_192_ordinary_automapper_shares_written_mapping_selection() {
    let source = "using AutoMapper;
class Mapping : Profile { public Mapping() { CreateMap<Source, Destination>(); } }";
    crate::work_observations_af_perf_002::reset();
    let compiler = compile(source);
    let mappings: Vec<_> = compiler.semantic_edges.iter()
        .filter(|edge| matches!(edge.relation, SemanticRelation::MapsFrom | SemanticRelation::MapsTo))
        .map(|edge| (edge.relation, edge.object.name.as_str()))
        .collect();
    assert_eq!(mappings, [
        (SemanticRelation::MapsFrom, "Source"),
        (SemanticRelation::MapsTo, "Destination"),
    ]);
    assert!(compiler.instructions.iter().any(|instruction| {
        matches!(instruction, crate::ir::opcodes::CoreOp::TypeAlias(kind, marker)
            if kind == "@mapfrom" && marker.starts_with("Source") && marker.ends_with("Destination"))
    }));
    assert_eq!(crate::work_observations_af_perf_002::snapshot().clr_written_mapping_scans, 1);
}
