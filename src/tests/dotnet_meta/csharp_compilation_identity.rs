//! Issues #153/#154: resolve declaration identity before rendering order.
use super::*;
use crate::compression::Fidelity;
use crate::ir::compiler::IRCompiler;
use crate::ir::csharp_resolution::{CSharpResolvedClass, resolve_compilation_units};
use std::collections::BTreeSet;

fn compile(source: &str) -> IRCompiler {
    compile_path(source, "C:/repo/Identity.cs")
}

fn compile_path(source: &str, file: &str) -> IRCompiler {
    let (language, query) =
        crate::compression::language::language_for_extension("cs").expect("C# language");
    let mut compiler = IRCompiler::new();
    compiler.add_language_layer(Box::new(crate::ir::layers::csharp::CSharpLayer::new()));
    compiler
        .compile_focused(
            source,
            "compilation-identity",
            Some(file),
            language,
            query,
            Fidelity::High,
            None,
            None,
        )
        .expect("C# compilation");
    compiler
}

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
    let revisions = std::collections::HashMap::from([(evidence.source_id(), "mapping-source")]);
    let roles = RoleDecisions::new(&classes).with_source_revisions(Some(&revisions));
    crate::compression::capture_pipeline::reset_parse_count();
    crate::work_observations_af_perf_002::reset();
    let mut claims = Vec::new();
    super::written_invocations::visit_written_mapping_operands(&roles, &view, |operands| {
        assert_eq!(operands.owner, "Mapping");
        let dependencies = operands.dependencies(&roles, evidence.source_id()).unwrap();
        assert_eq!(dependencies.len(), 1);
        assert_eq!(dependencies[0].source_hash.as_deref(), Some("mapping-source"));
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
    assert_eq!(crate::compression::capture_pipeline::parse_count(), 0);
    assert_eq!(crate::work_observations_af_perf_002::snapshot().clr_written_invocation_owner_indexes, 1);
    let work = crate::work_observations_af_perf_002::snapshot();
    assert_eq!((work.clr_written_invocation_dispatches, work.clr_written_invocation_recognitions, work.clr_written_operand_validations), (2, 2, 2));
    let mut package: crate::semantic_intelligence::catalog::Package = serde_json::from_str(include_str!("../../dotnet_meta/semantic/native-type-reference.json")).unwrap();
    let mut invalid = package.clone();
    invalid.rules.iter_mut().find(|rule| rule.descriptor == crate::semantic_intelligence::catalog::CLR_WRITTEN_INVOCATION_SLOT).unwrap().recognition[0][0].atom = crate::semantic_intelligence::catalog::Atom::PackageExport;
    assert!(crate::semantic_intelligence::catalog::Plan::compile([invalid], std::num::NonZeroUsize::MIN, std::num::NonZeroUsize::new(4).unwrap(), |claim| Some(claim.to_owned())).is_err());
    let rule = package.rules.iter_mut().find(|rule| rule.descriptor == crate::semantic_intelligence::catalog::CLR_WRITTEN_INVOCATION_SLOT).unwrap();
    rule.export = "AbsentFromSource".into();
    let irrelevant = crate::semantic_intelligence::catalog::Plan::compile([package.clone()], std::num::NonZeroUsize::MIN, std::num::NonZeroUsize::new(4).unwrap(), |claim| Some(claim.to_owned())).unwrap();
    super::written_invocations::visit_written_mapping_operands(&RoleDecisions::with_plan(&classes, &irrelevant), &view, |_| panic!("irrelevant rule projected an operand"));
    assert_eq!(crate::work_observations_af_perf_002::snapshot().clr_written_invocation_owner_indexes, 1);
    assert_eq!(crate::work_observations_af_perf_002::snapshot().clr_written_operand_validations, 2);
    let rule = package.rules.iter_mut().find(|rule| rule.descriptor == crate::semantic_intelligence::catalog::CLR_WRITTEN_INVOCATION_SLOT).unwrap();
    rule.export = "Unrelated".into();
    rule.claim = r#"{"owner":"mapping_profile","outputs":[{"argument":1,"relation":"MapsFrom"}]}"#.into();
    let plan = std::sync::Arc::new(crate::semantic_intelligence::catalog::Plan::compile([package], std::num::NonZeroUsize::MIN, std::num::NonZeroUsize::new(4).unwrap(), |claim| Some(claim.to_owned())).unwrap());
    let roles = RoleDecisions::with_plan(&classes, &plan);
    let mut changed = Vec::new();
    super::written_invocations::visit_written_mapping_operands(&roles, &view, |observation| {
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
        super::written_invocations::visit_written_mapping_operands(&roles, &view, |_| count += 1);
        assert_eq!(count, 1);
        installed.plan = None;
        let (roles, refused_digest) = installed.decisions(&classes);
        assert_ne!(digest, refused_digest);
        assert!(roles.iter().any(|role| role.base() == Some(BaseRole::MappingProfile)));
        super::written_invocations::visit_written_mapping_operands(&roles, &view, |_| count += 1);
        assert_eq!(count, 1);
    }
}

#[test]
fn issue_192_native_property_operand_retains_exact_cross_source_declaration_parts() {
    let context = compile_path("using Microsoft.EntityFrameworkCore; using Unrelated = Other.Unknown; class Context : BaseContext { public DbSet<global::Model.Entity> Entities { get; set; } }", "C:/repo/Context.cs");
    let base = compile_path(
        "using Microsoft.EntityFrameworkCore; class BaseContext : DbContext {}",
        "C:/repo/BaseContext.cs",
    );
    let first = compile_path("namespace Model { partial class Entity {} }", "C:/repo/Entity1.cs");
    let second = compile_path("namespace Model { partial class Entity {} }", "C:/repo/Entity2.cs");
    let units = [&context, &base, &first, &second].map(|compiler| compiler.csharp_compilation_unit.clone().unwrap());
    let plan = super::known_types::plan();
    let owner_file = units[0].declaration_parts().next().unwrap().file.as_str();
    let resolved = crate::ir::csharp_resolution::resolve_units_and_owner_obligations(
        &units, owner_file, known_csharp_type_identities(), |_| crate::ir::csharp_resolution::PropertyDemand::Selected(plan.property_demands()),
    );
    let classes = resolved.classes;
    let obligations = resolved.property_dependencies;
    let entity = classes.iter().find(|class| class.owner == "Entity").unwrap();
    assert_eq!(entity.raw_parts.len(), 2);
    assert_eq!(obligations.requirements.len(), 2);
    assert_eq!(obligations.owners.len(), 3);
    assert!(obligations.discovery_terms.contains("Entity"));
    assert!(obligations.discovery_terms.contains("DbSet"));
    assert!(!obligations.discovery_terms.contains("Unknown"));
    assert!(obligations.reasons.is_empty());
    for part in &entity.raw_parts {
        assert!(obligations.owners.contains(&part.file));
    }
    let missing = crate::ir::csharp_resolution::resolve_units_and_owner_obligations(
        &units[..2], owner_file, known_csharp_type_identities(), |_| crate::ir::csharp_resolution::PropertyDemand::Selected(plan.property_demands()),
    ).property_dependencies;
    assert_eq!(missing.requirements.len(), 2);
    assert!(missing.discovery_terms.contains("Entity"));
    assert!(missing.reasons.contains("dependency_unresolved"));
    crate::work_observations_af_perf_002::reset();
    let (ancestry, candidates) = crate::ir::csharp_resolution::dependency_obligations(
        &units[..2], owner_file, known_csharp_type_identities(), crate::ir::csharp_resolution::PropertyDemand::Selected(plan.property_demands()),
    );
    assert!(ancestry.reasons.is_empty());
    assert_eq!(candidates.discovery_terms, missing.discovery_terms);
    assert_eq!(candidates.reasons, missing.reasons);
    assert_eq!(candidates.requirements.iter().map(|requirement| requirement.identity_material()).collect::<Vec<_>>(),
        missing.requirements.iter().map(|requirement| requirement.identity_material()).collect::<Vec<_>>());
    assert_eq!(crate::work_observations_af_perf_002::snapshot().a4.symbol_builds[0], 1);
    let context = classes.iter().find(|class| class.owner == "Context").unwrap();
    let [property] = context.properties.as_slice() else { panic!("direct property") };
    let [argument] = property.arguments.as_slice() else { panic!("generic operand") };
    let crate::ir::csharp_resolution::CSharpResolution::Resolved { evidence, .. } = &argument.resolution else { panic!("exact entity operand") };
    assert!(evidence.iter().any(|proof| proof.file == property.file && proof.span == argument.span));
    for part in &entity.raw_parts {
        assert!(evidence.iter().any(|proof| proof.file == part.file && proof.span == part.span));
    }
    assert_eq!(evidence.len(), 3);
    assert_eq!(crate::semantic_intelligence::csharp::property_generic_argument(property, 0).map(|operand| (operand.identity.qualified_name.as_str(), operand.written, operand.evidence)), Some(("Model.Entity", "global::Model.Entity", evidence.as_slice())));
    let base_file = units[1].declaration_parts().next().unwrap().file.as_str();
    let revisions = std::collections::HashMap::from([
        (property.file.as_str(), "context-revision"),
        (base_file, "base-revision"),
        (entity.raw_parts[0].file.as_str(), "first-revision"),
        (entity.raw_parts[1].file.as_str(), "second-revision"),
        ("C:/repo/Unrelated.cs", "unrelated-revision"),
    ]);
    let roles = RoleDecisions::with_plan(&classes, plan).with_source_revisions(Some(&revisions));
    let role = roles.iter().find(|role| role.native.owner == "Context").unwrap();
    let projection = role.property_relationships(&property.file).next().unwrap();
    let dependencies = roles.property_dependencies(projection).unwrap();
    assert_eq!(dependencies.len(), 4);
    assert!(dependencies.iter().any(|dependency| dependency.file_path == base_file));
    assert!(dependencies.iter().all(|dependency| {
        revisions.get(dependency.file_path.as_str()).copied() == dependency.source_hash.as_deref()
            && dependency.file_path != "C:/repo/Unrelated.cs"
    }));
    let mut incomplete_revisions = revisions.clone();
    incomplete_revisions.remove(base_file);
    let incomplete_roles = RoleDecisions::with_plan(&classes, plan).with_source_revisions(Some(&incomplete_revisions));
    assert!(incomplete_roles.property_dependencies(projection).is_none());
    let mut incomplete = property.clone();
    if let crate::ir::csharp_resolution::CSharpResolution::Resolved { evidence, .. } = &mut incomplete.arguments[0].resolution {
        evidence.retain(|proof| proof.file == property.file);
    }
    assert!(crate::semantic_intelligence::csharp::property_generic_argument(&incomplete, 0).is_none());
}

fn resolved(compiler: &IRCompiler) -> Vec<CSharpResolvedClass> {
    resolve_compilation_units(
        &[compiler
            .csharp_compilation_unit
            .clone()
            .expect("retained unit")],
        known_csharp_type_identities(),
    )
}

#[test]
fn issue_192_clr_entity_property_recipe_requires_exact_native_type_and_operand() {
    use crate::semantic_intelligence::catalog::{CLR_ENTITY_PROPERTY_SLOT, Endpoint, Output, Package, Plan};
    use std::num::NonZeroUsize;
    let compiler = compile("using Microsoft.EntityFrameworkCore;
        class Entity {} class Context : DbContext {
            public DbSet<Entity> Entities { get; set; }
            public DbSet<Missing> Unknown { get; set; }
            public Other<Missing> Irrelevant { get; set; }
        }
        namespace Foreign { class DbSet<T> {} class Context {
            public DbSet<Entity> ForeignEntities { get; set; }
        }}");
    let classes = resolved(&compiler);
    let claims = |plan: &Plan<String>| {
        let roles = RoleDecisions::with_plan(&classes, plan);
        roles.iter().flat_map(|class| {
            let file = class.native.raw_parts[0].file.as_str();
            class.property_relationships(file).map(|projection| {
                assert_eq!(projection.edge.relation, SemanticRelation::HasEntity);
                assert_eq!(projection.edge.subject.name, "Context");
                assert!(!projection.origins.is_empty());
                (projection.property.name.clone(), projection.entity.qualified_name.clone())
            })
        }).collect::<Vec<_>>()
    };
    let embedded = super::known_types::plan();
    assert_eq!(claims(embedded), [("Entities".to_owned(), "Entity".to_owned())]);
    use crate::ir::csharp_resolution::{PropertyDemand, resolve_compilation_units_for_properties};
    let units = [compiler.csharp_compilation_unit.clone().unwrap()];
    let resolve_demand = |demand| resolve_compilation_units_for_properties(
        &units, known_csharp_type_identities(), |_| demand,
    );
    crate::work_observations_af_perf_002::reset();
    let unrequested = resolve_demand(PropertyDemand::None);
    assert!(unrequested.iter().all(|class| class.properties.is_empty()));
    assert_eq!(crate::work_observations_af_perf_002::snapshot().csharp_property_type_resolutions, 0);
    let selected = resolve_demand(PropertyDemand::Selected(embedded.property_demands()));
    let selected_properties = selected.iter().flat_map(|class| &class.properties).collect::<Vec<_>>();
    let foreign = selected_properties.iter().find(|property| property.name == "ForeignEntities").unwrap();
    assert!(selected_properties.iter().all(|property| property.name != "Irrelevant"));
    assert!(!foreign.arguments[0].requested);
    assert!(matches!(foreign.arguments[0].resolution, crate::ir::csharp_resolution::CSharpResolution::Unresolved(_)));
    assert_eq!(crate::work_observations_af_perf_002::snapshot().csharp_property_type_resolutions, 5);
    let selected_roles = RoleDecisions::with_plan(&selected, embedded);
    assert!(selected_roles.iter().any(|class| {
        class.property_relationships(&class.native.raw_parts[0].file)
            .any(|projection| projection.property.name == "Entities" && projection.entity.qualified_name == "Entity")
    }));
    let mut package: Package = serde_json::from_str(include_str!(
        "../../dotnet_meta/semantic/native-type-reference.json"
    )).unwrap();
    let compile_plan = |package| Plan::compile(
        [package], NonZeroUsize::new(2).unwrap(), NonZeroUsize::new(4).unwrap(),
        |claim| Some(claim.to_owned()),
    );
    let mut incompatible = package.clone();
    incompatible.descriptors.iter_mut().find(|descriptor| descriptor.name == CLR_ENTITY_PROPERTY_SLOT).unwrap().subject = Endpoint::Declaration;
    assert!(compile_plan(incompatible).is_err());
    let mut incompatible = package.clone();
    let descriptor = incompatible.descriptors.iter_mut().find(|descriptor| descriptor.name == CLR_ENTITY_PROPERTY_SLOT).unwrap();
    descriptor.output = Output::NativeTypeClassification;
    descriptor.subject = Endpoint::Declaration;
    assert!(compile_plan(incompatible).is_err());
    let mut incompatible = package.clone();
    incompatible.rules.iter_mut().find(|rule| rule.descriptor == CLR_ENTITY_PROPERTY_SLOT).unwrap().claim =
        r#"{"owner":"hub","argument":0,"relation":"HasEntity"}"#.into();
    assert!(compile_plan(incompatible).is_err());
    let mut out_of_bounds = package.clone();
    let rule = out_of_bounds.rules.iter_mut()
        .find(|rule| rule.descriptor == CLR_ENTITY_PROPERTY_SLOT).unwrap();
    rule.recognition.push(vec![crate::semantic_intelligence::catalog::Condition {
        atom: crate::semantic_intelligence::catalog::Atom::NativeArity(0),
        negated: false,
    }]);
    assert!(compile_plan(out_of_bounds).is_err());
    let mut equivalent = package.clone();
    let mut duplicate = equivalent.rules.iter().find(|rule| rule.descriptor == CLR_ENTITY_PROPERTY_SLOT).unwrap().clone();
    duplicate.id = "equivalent-property-rule".into();
    duplicate.claim = r#"{"relation":"HasEntity","argument":0,"owner":"db_context"}"#.into();
    equivalent.rules.push(duplicate);
    let equivalent = compile_plan(equivalent).unwrap();
    let roles = RoleDecisions::with_plan(&classes, &equivalent);
    crate::work_observations_af_perf_002::reset();
    let projections = roles.iter().flat_map(|class| {
        class.property_relationships(&class.native.raw_parts[0].file)
    }).collect::<Vec<_>>();
    assert_eq!(projections.len(), 1);
    assert_eq!(projections[0].origins.len(), 2);
    assert_eq!(crate::work_observations_af_perf_002::snapshot().csharp_property_rule_evaluations, 3);
    for class in roles.iter() {
        assert_eq!(class.property_relationships("C:/repo/Irrelevant.cs").count(), 0);
        for projection in class.property_relationships(&class.native.raw_parts[0].file) {
            assert!(std::ptr::eq(projection, projections[0]));
        }
    }
    assert_eq!(crate::work_observations_af_perf_002::snapshot().csharp_property_rule_evaluations, 3);
    let rule = package.rules.iter_mut().find(|rule| rule.descriptor == CLR_ENTITY_PROPERTY_SLOT).unwrap();
    rule.claim = r#"{"owner":"db_context","argument":1,"relation":"HasEntity"}"#.into();
    assert!(compile_plan(package.clone()).is_err());
    package.rules.retain(|rule| rule.descriptor != CLR_ENTITY_PROPERTY_SLOT);
    let removed = compile_plan(package).unwrap();
    assert!(claims(&removed).is_empty());
    assert!(removed.property_demands().is_empty());
    #[cfg(feature = "angular")]
    {
        let root = tempfile::tempdir().unwrap();
        let scope = crate::workspace::scope::WorkspaceScope::new(root.path().to_str().unwrap(), &[]).unwrap();
        let witness = root.path().join("activation");
        std::fs::write(&witness, "current").unwrap();
        let dependency = crate::layers::meta::semantic::SemanticDependency::current(witness.to_str().unwrap().into());
        let mut installed = InstalledClrRolePlan {
            scope,
            base_enrolled: false,
            attribute_enrolled: false,
            entity_property_enrolled: true,
            written_invocation_enrolled: false,
            plan: Some(std::sync::Arc::new(removed)),
            dependencies: vec![dependency],
        };
        let (roles, _) = installed.decisions(&classes);
        assert!(claims(roles.entity_property_plan.unwrap()).is_empty());
        assert!(roles.iter().any(|class| class.base() == Some(BaseRole::DbContext)));
        installed.plan = None;
        let (roles, _) = installed.decisions(&classes);
        assert!(roles.entity_property_plan.is_none());
        installed.plan = Some(std::sync::Arc::new(compile_plan(serde_json::from_str(include_str!(
            "../../dotnet_meta/semantic/native-type-reference.json"
        )).unwrap()).unwrap()));
        let (roles, current_digest) = installed.decisions(&classes);
        assert_eq!(claims(roles.entity_property_plan.unwrap()), claims(embedded));
        std::fs::write(witness, "retired").unwrap();
        let (roles, stale_digest) = installed.decisions(&classes);
        assert!(roles.entity_property_plan.is_none());
        assert_ne!(current_digest, stale_digest);
    }
}

#[test]
fn issue_192_native_property_demand_preserves_qualified_alias_receivers() {
    use crate::ir::csharp_resolution::{PropertyDemand, resolve_compilation_units_for_properties};
    let compiler = compile("using Ef = Microsoft.EntityFrameworkCore;
        class Entity {}
        class Context : Ef.DbContext {
            public Ef . DbSet<Entity> AliasSet { get; set; }
            public global::Microsoft . EntityFrameworkCore . DbSet<Entity> QualifiedSet { get; set; }
            public global::Foreign.DbSet<Entity> ForeignSet { get; set; }
        }");
    let units = [compiler.csharp_compilation_unit.clone().unwrap()];
    let plan = super::known_types::plan();
    let classes = resolve_compilation_units_for_properties(&units, known_csharp_type_identities(), |_| {
        PropertyDemand::Selected(plan.property_demands())
    });
    let roles = RoleDecisions::with_plan(&classes, plan);
    let context = roles.iter().find(|role| role.native.owner == "Context").unwrap();
    let claimed: Vec<_> = context.property_relationships(&context.native.raw_parts[0].file)
        .map(|projection| (projection.property.name.as_str(), projection.entity.qualified_name.as_str())).collect();
    assert_eq!(claimed, [("AliasSet", "Entity"), ("QualifiedSet", "Entity")]);
    assert_eq!(context.native.properties.len(), 2);
}

#[test]
fn issue_192_native_property_operands_preserve_direct_owner_and_generic_arguments() {
    let source = "class Entity {} class Box<T> {} class Owner {
        [property: Label /* trivia */ (\"value\"), Member(Name = \"wire\", Number = 7, Duplicate = 0, Duplicate = 1, other: 2)] public Box<Entity> Value { get; set; }
        [field: Label(\"backing\")] public Box<Entity> Again { get; set; }
        class Nested { public Box<Entity> Other { get; set; } }
    }";
    let compiler = compile(source);
    crate::work_observations_af_perf_002::reset();
    let classes = resolved(&compiler);
    assert_eq!(crate::work_observations_af_perf_002::snapshot().csharp_property_type_resolutions, 4);
    let owner = classes.iter().find(|class| class.owner == "Owner").unwrap();
    let [property, repeated] = owner.properties.as_slice() else {
        panic!("only direct properties belong to Owner");
    };
    assert_eq!(property.name, "Value");
    assert_eq!(property.owner_span, owner.raw_parts[0].span);
    let [argument] = property.arguments.as_slice() else {
        panic!("one written generic argument");
    };
    assert_eq!(argument.written, "Entity");
    assert_eq!(&source[argument.span.start_byte..argument.span.end_byte], "Entity");
    assert!(matches!(
        argument.resolution,
        crate::ir::csharp_resolution::CSharpResolution::Resolved { ref identity, .. }
            if identity.qualified_name == "Entity"
    ));
    assert!(matches!(
        property.type_resolution,
        crate::ir::csharp_resolution::CSharpResolution::Resolved { ref identity, .. }
            if identity.qualified_name == "Box" && identity.generic_arity == 1
    ));
    let select = crate::semantic_intelligence::csharp::property_generic_argument;
    assert_eq!(select(property, 0).unwrap().qualified_name, "Entity");
    assert_eq!(select(repeated, 0).unwrap().qualified_name, "Entity");
    assert_ne!(property.type_span, repeated.type_span);
    assert_ne!(property.arguments[0].span, repeated.arguments[0].span);
    assert!(select(property, 1).is_none());
    let mut mismatched = property.clone();
    mismatched.type_span = mismatched.span;
    assert!(select(&mismatched, 0).is_none());
    let mut mismatched = property.clone();
    mismatched.arguments[0].span = mismatched.span;
    assert!(select(&mismatched, 0).is_none());
    let attributes: Vec<_> = property.written_attributes().filter(|(name, ..)| *name == "Label").collect();
    let [(name, span, Some((start, end)), false)] = attributes.as_slice()
    else { panic!("direct positional property attribute") };
    assert_eq!(&source[span.start_byte..span.end_byte], "Label /* trivia */ (\"value\")");
    let (member_start, member_end) = property.written_attribute_member("Member", "Name").unwrap().string.unwrap();
    assert_eq!((*name, &source[*start..*end], &source[member_start..member_end]), ("Label", "value", "wire"));
    assert_eq!(([property.written_attribute_member("Member", "Duplicate"), property.written_attribute_member("Member", "other")], property.written_attribute_member("Member", "Number").unwrap().string), ([None; 2], None));
    assert!(matches!(repeated.written_attributes().next(), Some(("Label", _, _, true))));
    use crate::ir::csharp_resolution::{PropertyDemand, resolve_compilation_units_for_properties};
    crate::work_observations_af_perf_002::reset();
    let selected = resolve_compilation_units_for_properties(
        std::slice::from_ref(compiler.csharp_compilation_unit.as_ref().unwrap()),
        known_csharp_type_identities(), |_| PropertyDemand::WrittenAttributes { names: &["Label"], external: &[] });
    assert!(selected.iter().flat_map(|class| &class.properties).map(|p| p.name.as_str()).eq(["Value"]));
    assert_eq!(crate::work_observations_af_perf_002::snapshot().csharp_property_type_resolutions, 0);
}
#[test]
fn issue_192_native_property_type_parameter_refuses_unrelated_source_identity() {
    let compiler = compile("class Entity {} class Box<T> {} class Owner<Entity> {
        public Box<Entity> Value { get; set; }
        class Nested { public Box<Entity> Other { get; set; } }
    }
    class Escaped<@Entity> { public Box<Entity> EscapedValue { get; set; } }
    struct Container<Entity> { class Inner { public Box<Entity> StructValue { get; set; } } }
    class Following { public global::Box<Entity> FollowingValue { get; set; } }");
    let classes = resolved(&compiler);
    let properties = classes.iter().flat_map(|class| class.properties.iter()).collect::<Vec<_>>();
    for name in ["Value", "Other", "EscapedValue", "StructValue"] {
        let property = properties.iter().find(|property| property.name == name).unwrap();
        let [argument] = property.arguments.as_slice() else {
            panic!("one generic argument");
        };
        assert!(!matches!(
            argument.resolution,
            crate::ir::csharp_resolution::CSharpResolution::Resolved { .. }
        ));
    }
    let following = properties.iter().find(|property| property.name == "FollowingValue").unwrap();
    let [argument] = following.arguments.as_slice() else {
        panic!("one alias-qualified generic argument");
    };
    assert!(matches!(following.type_resolution, crate::ir::csharp_resolution::CSharpResolution::Resolved { ref identity, .. } if identity.qualified_name == "Box" && identity.generic_arity == 1));
    assert!(matches!(
        argument.resolution,
        crate::ir::csharp_resolution::CSharpResolution::Resolved { ref identity, .. }
            if identity.qualified_name == "Entity"
    ));
}

#[test]
fn compilation_identity_constructor_cannot_shift_controller_actions() {
    let methods = [
        "[HttpGet] public void ActionA() {}",
        "[HttpPost] public void ActionB() {}",
        "[HttpPut] public void ActionC() {}",
        "[HttpDelete] public void ActionD() {}",
        "[HttpPatch] public void ActionE() {}",
    ];
    let expected = BTreeSet::from([
        "ActionA".to_string(),
        "ActionB".to_string(),
        "ActionC".to_string(),
        "ActionD".to_string(),
        "ActionE".to_string(),
    ]);
    for reverse in [false, true] {
        for constructor_position in [0, 2, 5] {
            for constructor in [
                "public Endpoint() {}",
                "public Endpoint(int value) { var local = value; }",
            ] {
                let mut members = methods.to_vec();
                if reverse {
                    members.reverse();
                }
                members.insert(constructor_position, constructor);
                let source = format!(
                    "using Microsoft.AspNetCore.Mvc; public class Endpoint : ControllerBase {{ {} }}",
                    members.join("\n")
                );
                let compiler = compile(&source);
                let actions = compiler
                    .semantic_edges
                    .iter()
                    .filter(|edge| edge.relation == SemanticRelation::ControllerAction)
                    .map(|edge| edge.object.name.clone())
                    .collect::<BTreeSet<_>>();
                assert_eq!(actions, expected, "source: {source}");
            }
        }
    }
}

#[test]
fn compilation_identity_overloads_keep_their_own_attributes() {
    let compiler = compile(
        r#"
using Microsoft.AspNetCore.Mvc;
public class Endpoint : ControllerBase {
    public Endpoint() {}
    [HttpGet] public void Read() {}
    [HttpPost] public void Read(int value) {}
    [HttpDelete] public void Last() {}
}
"#,
    );
    let classes = resolved(&compiler);
    let class = classes
        .iter()
        .find(|class| class.owner == "Endpoint")
        .unwrap();
    let actual = class
        .methods
        .iter()
        .map(|method| {
            (
                method.name.as_str(),
                method
                    .attributes
                    .iter()
                    .map(|attr| attr.written.as_str())
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        actual,
        vec![
            ("Read", vec!["HttpGet"]),
            ("Read", vec!["HttpPost"]),
            ("Last", vec!["HttpDelete"])
        ]
    );
}

#[test]
fn compilation_identity_method_generics_cannot_change_framework_ancestry() {
    let cases = [
        ("Microsoft.AspNetCore.Mvc.ControllerBase", "controller"),
        ("Microsoft.AspNetCore.SignalR.Hub", "hub"),
        ("AutoMapper.Profile", "profile"),
        ("Microsoft.EntityFrameworkCore.DbContext", "context"),
    ];
    let generic_methods = "protected void Nf<T>() {} protected void Nf<T, U>(int value) {} protected void Other<A, B, C>() {}";
    for (framework, role) in cases {
        for partial in [false, true] {
            for methods_in_base_part in [false, true] {
                let modifier = if partial { "partial " } else { "" };
                let base_methods = if !partial || methods_in_base_part {
                    generic_methods
                } else {
                    ""
                };
                let other_part = if partial {
                    format!(
                        "public partial class Root {{ {} }}",
                        if methods_in_base_part {
                            ""
                        } else {
                            generic_methods
                        }
                    )
                } else {
                    String::new()
                };
                let source = format!(
                    "namespace Bases {{ public {modifier}class Root : global::{framework} {{ {base_methods} }} {other_part} }}
                     namespace Descendants {{ public class Middle : global::Bases.Root {{ }} public class Leaf : Middle {{ }} }}"
                );
                let compiler = compile(&source);
                let classes = resolved(&compiler);
                for name in ["Root", "Middle", "Leaf"] {
                    let class = classes.iter().find(|class| class.owner == name).unwrap();
                    let admitted = match role {
                        "controller" => is_resolved_aspnet_controller(class),
                        "hub" => is_resolved_signalr_hub(class),
                        "profile" => is_resolved_automapper_profile(class),
                        "context" => is_resolved_dbcontext(class),
                        _ => unreachable!(),
                    };
                    assert!(admitted, "{role}/{name}: {source}; {:?}", class.ancestry);
                }
            }
        }
    }
}

#[test]
fn compilation_identity_real_class_arity_survives_method_generics() {
    for parameters in ["T", "T, U", "T, U, V"] {
        let source = format!(
            "public class Root<{parameters}> : global::Microsoft.AspNetCore.Mvc.ControllerBase {{ public void M<A, B, C, D>() {{}} }}
             public class Leaf<{parameters}> : Root<{parameters}> {{}}"
        );
        let classes = resolved(&compile(&source));
        for name in ["Root", "Leaf"] {
            let class = classes.iter().find(|class| class.owner == name).unwrap();
            assert!(is_resolved_aspnet_controller(class), "{name}: {source}");
        }
    }
}
