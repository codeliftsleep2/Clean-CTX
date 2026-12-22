use super::{
    annotation::{metadata_relationships, resolve_role, unique_field_roles},
    *,
};
use crate::{
    layers::meta::{canonical_endpoint::CanonicalEndpoint, semantic::SemanticRelation},
    semantic_intelligence::{
        JvmAnnotationTarget,
        catalog::{Atom, Error, Output, Plan, builtin_roles, model::Condition},
    },
    spring_meta::annotations::{AnnotationKind, native_role_plan, native_role_slot},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::num::NonZeroUsize;
#[test]
fn issue_192_java_field_type_receipt_preserves_erased_identity() {
    use crate::semantic_intelligence::catalog::java_descriptor::field_display_matches;
    assert!(field_display_matches("[Lexample/Outer$Inner;", "Outer.Inner", 1));
    assert!(field_display_matches("[Lexample/Outer$Inner;", "Outer$Inner", 1));
    assert!(!field_display_matches("[Lexample/Outer$Inner;", "nner", 1));
    assert!(!field_display_matches("[Lexample/Outer$Inner;", "Outer.Inner", 0));
    assert!(!field_display_matches("[Lexample//Inner;", "Inner", 1));
    assert!(!field_display_matches("[Lexample/Inner;I", "Inner", 1));
    let root = tempfile::tempdir().unwrap();
    let source = STANDARD.encode(root.path().join("Example.java").to_str().unwrap());
    let archive = STANDARD.encode(root.path().join("api.jar").to_str().unwrap());
    let annotation = STANDARD.encode("api.Mapping");
    let owner = STANDARD.encode("Example");
    let name = STANDARD.encode("service");
    let hash = crate::cache::content_hash(b"fixture");
    let demand_hash = crate::cache::content_hash(b"api.Mapping\n");
    let header = format!(
        "schema\t7\t{}\t21\t{demand_hash}\nsource\t{source}\t{hash}\nclasspath\t{archive}\t{hash}\ndemand\t{annotation}\n",
        STANDARD.encode("21.0.1")
    );
    let first = format!(
        "annotation\t0\t8\t{annotation}\t{archive}\t{hash}\t{hash}\nfield\t0\t0\t24\t{owner}\t{name}"
    );
    let descriptor = STANDARD.encode("Lexample/Service;");
    let valid = format!("{header}{first}\t{descriptor}\n");
    let captured = Capture::decode(&valid).unwrap();
    assert_eq!(
        captured.occurrences[0]
            .field_owner()
            .unwrap()
            .descriptor
            .as_deref(),
        Some("Lexample/Service;")
    );
    assert!(Capture::decode(&format!("{header}{first}\n")).is_none());
    for invalid in ["V", "()V", "Lexample.Service;", "Lexample/Service;I"] {
        assert!(
            Capture::decode(&format!("{header}{first}\t{}\n", STANDARD.encode(invalid))).is_none()
        );
    }
    let second = format!(
        "annotation\t9\t17\t{annotation}\t{archive}\t{hash}\t{hash}\nfield\t9\t0\t24\t{owner}\t{name}"
    );
    let repeated = Capture::decode(&format!("{valid}{second}\t{descriptor}\n")).unwrap();
    assert!(Capture::decode(&format!("{valid}{second}\t{}\n", STANDARD.encode("I"))).is_none());
    // Schema 7 refuses a reused annotation start. Schema 8 qualifies the
    // compiler-attributed field owners separately while checking shared syntax.
    let other_name = STANDARD.encode("other");
    let shared = format!(
        "annotation\t0\t8\t{annotation}\t{archive}\t{hash}\t{hash}\nfield\t0\t0\t30\t{owner}\t{other_name}\t{descriptor}\n"
    );
    assert!(Capture::decode(&format!("{valid}{shared}")).is_none());
    let expanded = format!("{valid}{shared}").replacen("schema\t7", "schema\t8", 1);
    let expanded_capture = Capture::decode(&expanded).unwrap();
    assert_eq!(expanded_capture.occurrences.len(), 2);
    assert_eq!(expanded_capture.occurrences[0].span, expanded_capture.occurrences[1].span);
    assert_eq!(expanded_capture.occurrences[0].field_owner().unwrap().name, "service");
    assert_eq!(expanded_capture.occurrences[1].field_owner().unwrap().name, "other");
    assert!(Capture::decode(&format!("{expanded}{shared}")).is_none());
    let member = format!("member\t0\t{}\texplicit\tboolean\t{}\n", STANDARD.encode("required"), STANDARD.encode("true"));
    assert!(Capture::decode(&format!("{expanded}{member}")).is_none());

    let older =
        Capture::decode(&format!("{header}{first}\n").replacen("schema\t7", "schema\t6", 1))
            .unwrap();
    let field = JvmAnnotationTarget::Field;
    let dependency = ResolvedDependency {
        archive: captured.occurrences[0].archive.clone(),
        sha256: hash,
        artifact: "example:api".into(),
        version: "1.0.0".into(),
    };
    let mut package = builtin_roles(
        "spring",
        &dependency.artifact,
        native_role_slot(field),
        &[("api.Mapping", "\"autowired\"")],
    );
    package.descriptors[0].output = Output::JvmAnnotationClassification(field);
    package.rules[0].recognition = vec![vec![Condition {
        atom: Atom::JvmFieldDescriptor("Lexample/Service;".into()),
        negated: false,
    }]];
    let compile = |package| {
        Plan::compile(
            [package],
            NonZeroUsize::MIN,
            NonZeroUsize::new(2).unwrap(),
            |claim| Some(claim.to_owned()),
        )
    };
    let plan = compile(package.clone()).unwrap();
    let expanded_roles = expanded_capture.occurrences.iter().map(|occurrence| {
        resolve_role(&plan, AnnotationObservation { occurrence, dependency: &dependency }).unwrap()
    }).collect::<Vec<_>>();
    assert_eq!(unique_field_roles(&expanded_roles).count(), 2);
    let observations = repeated.occurrences.iter().map(|occurrence| {
        let observation = AnnotationObservation { occurrence, dependency: &dependency };
        resolve_role(&plan, observation).unwrap()
    }).collect::<Vec<_>>();
    assert_eq!(unique_field_roles(&observations[..1]).count(), 1);
    assert_eq!(observations[0].revision, plan.jvm_role_revision(field).unwrap());
    assert_eq!(unique_field_roles(&observations).count(), 0);
    assert_eq!(
        selected_role(&plan, &captured.occurrences[0], &dependency),
        Some(AnnotationKind::Autowired)
    );
    assert_eq!(
        selected_role(&plan, &older.occurrences[0], &dependency),
        None
    );
    package.rules[0].recognition[0][0].negated = true;
    let inverted = compile(package.clone()).unwrap();
    assert_eq!(
        selected_role(&inverted, &captured.occurrences[0], &dependency),
        None
    );
    assert_eq!(
        selected_role(&inverted, &older.occurrences[0], &dependency),
        None
    );
    package.rules[0].recognition[0][0].atom = Atom::JvmFieldDescriptor("V".into());
    assert!(matches!(compile(package), Err(Error::InvalidRule)));
}

fn selected_role(
    plan: &Plan<String>,
    occurrence: &Occurrence,
    dependency: &ResolvedDependency,
) -> Option<AnnotationKind> {
    resolve_role(
        plan,
        AnnotationObservation {
            occurrence,
            dependency,
        },
    )
    .map(|role| role.recipe.role)
}

#[test]
fn issue_192_java_autowired_projection_requires_independent_owner_and_field_type() {
    let source = "@Controller class Example { @Autowired Service service; }";
    let start = source.find("@Autowired").unwrap();
    let field_end = source.find(';').unwrap() + 1;
    let controller = Occurrence {
        span: (0, "@Controller".len()),
        name: "org.springframework.stereotype.Controller".into(),
        archive: "context.jar".into(),
        class_digest: "a".repeat(64),
        owner: Some(AnnotationOwner::Type(TypeOwner {
            start: 0,
            end: source.len(),
            binary_type: "example.Example".into(),
        })),
        members: HashMap::new(),
    };
    let mut field = Occurrence {
        span: (start, start + "@Autowired".len()),
        name: "org.springframework.beans.factory.annotation.Autowired".into(),
        archive: "beans.jar".into(),
        class_digest: "b".repeat(64),
        owner: Some(AnnotationOwner::Field(FieldOwner {
            start,
            end: field_end,
            binary_type: "example.Example".into(),
            name: "service".into(),
            descriptor: Some("Lexample/Service;".into()),
        })),
        members: HashMap::new(),
    };
    let context = ResolvedDependency {
        archive: controller.archive.clone(),
        artifact: "org.springframework:spring-context".into(),
        sha256: "c".repeat(64),
        version: "6.1.0".into(),
    };
    let beans = ResolvedDependency {
        archive: field.archive.clone(),
        artifact: "org.springframework:spring-beans".into(),
        sha256: "d".repeat(64),
        version: "6.1.0".into(),
    };
    let plan = native_role_plan();
    let (captures, tree) = crate::compression::capture_pipeline::run_core_capture_pipeline_with_tree(
        crate::compression::language::safe_java_language().unwrap(),
        crate::queries::JAVA_QUERY,
        source,
        crate::compression::Fidelity::High,
        |_, raw, _| Some(raw.to_owned()),
    ).unwrap();
    let fields = crate::ir::java_field_evidence::collect(&tree, &captures, true);
    let project = |plan: &Plan<String>, field: &Occurrence, include_owner: bool, competing: bool| {
        let mut roles = Vec::new();
        if include_owner {
            roles.push(resolve_role(plan, AnnotationObservation {
                occurrence: &controller, dependency: &context,
            }).unwrap());
        }
        let field_role = || resolve_role(plan, AnnotationObservation {
            occurrence: field, dependency: &beans,
        }).unwrap();
        roles.push(field_role());
        if competing {
            roles.push(field_role());
        }
        let mut edges = Vec::new();
        metadata_relationships(&roles, source, "Example.java", "revision", &fields, |edge, proof| {
            assert_eq!(proof.len(), 2);
            edges.push(edge);
        });
        edges
    };
    let edges = project(plan, &field, true, false);
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].relation, SemanticRelation::Autowired);
    assert_eq!(edges[0].subject.name, "Example");
    assert!(edges[0].subject.canonical.is_some());
    assert_eq!(edges[0].object.name, "Service");
    assert!(edges[0].object.canonical.is_none());
    let ordinary = crate::spring_meta::semantic::extract_spring_semantic_edges(
        source, crate::compression::Fidelity::High,
    );
    assert!(ordinary.iter().any(|edge| {
        edge.relation == edges[0].relation
            && edge.subject.name == edges[0].subject.name
            && edge.object.name == edges[0].object.name
    }));
    assert!(project(plan, &field, false, false).is_empty());
    assert!(project(plan, &field, true, true).is_empty());
    let mut revised = builtin_roles(
        "spring", &context.artifact, native_role_slot(JvmAnnotationTarget::Type),
        &[(&controller.name, "\"controller\"")],
    );
    revised.descriptors[0].output = Output::JvmAnnotationClassification(JvmAnnotationTarget::Type);
    let mut field_package = builtin_roles(
        "spring", &beans.artifact, native_role_slot(JvmAnnotationTarget::Field),
        &[(&field.name, r#"{"role":"autowired","projection":{"selector":"declared_field_type","relation":"Autowired","owner_role":"rest_controller"}}"#)],
    );
    field_package.descriptors[0].output = Output::JvmAnnotationClassification(JvmAnnotationTarget::Field);
    revised.descriptors.extend(field_package.descriptors);
    revised.rules.extend(field_package.rules);
    revised.revision = 2;
    let compile = |package| Plan::compile(
        [package], NonZeroUsize::MIN, NonZeroUsize::MIN, |claim| Some(claim.to_owned()),
    );
    let revised_plan = compile(revised.clone()).unwrap();
    assert!(project(&revised_plan, &field, true, false).is_empty());
    assert_eq!(project(plan, &field, true, false).len(), 1);
    let written_recipe = |plan: &Plan<String>| {
        *plan.written_jvm_recipe(&beans.artifact, &field.name, JvmAnnotationTarget::Field).unwrap()
    };
    assert!(written_recipe(plan).field_owner_matches(AnnotationKind::Controller));
    assert!(!written_recipe(&revised_plan).field_owner_matches(AnnotationKind::Controller));
    let field_rule = revised.rules.last_mut().unwrap();
    field_rule.claim = field_rule.claim.replace("rest_controller", "service");
    assert!(matches!(compile(revised), Err(Error::InvalidRule)));
    let Some(AnnotationOwner::Field(owner)) = field.owner.as_mut() else { unreachable!() };
    owner.descriptor = None;
    assert!(project(plan, &field, true, false).is_empty());
    let Some(AnnotationOwner::Field(owner)) = field.owner.as_mut() else { unreachable!() };
    owner.descriptor = Some("Lexample/Different;".into());
    assert!(project(plan, &field, true, false).is_empty());
    let Some(AnnotationOwner::Field(owner)) = field.owner.as_mut() else { unreachable!() };
    owner.descriptor = Some("Lexample/Service;".into());
    owner.binary_type = "example.Other".into();
    assert!(project(plan, &field, true, false).is_empty());
}

#[test]
fn issue_192_java_shared_field_annotation_projects_each_exact_declarator() {
    let source = "@Controller class Example { @Autowired List<Service>[] first, second[]; }";
    let annotation = source.find("@Autowired").unwrap();
    let (captures, tree) = crate::compression::capture_pipeline::run_core_capture_pipeline_with_tree(
        crate::compression::language::safe_java_language().unwrap(), crate::queries::JAVA_QUERY,
        source, crate::compression::Fidelity::High, |_, raw, _| Some(raw.to_owned()),
    ).unwrap();
    let fields = crate::ir::java_field_evidence::collect(&tree, &captures, true);
    let controller = Occurrence {
        span: (0, "@Controller".len()),
        name: "org.springframework.stereotype.Controller".into(),
        archive: "context.jar".into(),
        class_digest: "a".repeat(64),
        owner: Some(AnnotationOwner::Type(TypeOwner {
            start: 0, end: source.len(), binary_type: "Example".into(),
        })),
        members: HashMap::new(),
    };
    let dependency = |artifact: &str, archive: &str| ResolvedDependency {
        archive: archive.into(), sha256: "b".repeat(64), artifact: artifact.into(), version: "6.1.0".into(),
    };
    let context = dependency("org.springframework:spring-context", "context.jar");
    let beans = dependency("org.springframework:spring-beans", "beans.jar");
    let field = |name: &str, end: usize, descriptor: &str| Occurrence {
        span: (annotation, annotation + "@Autowired".len()),
        name: "org.springframework.beans.factory.annotation.Autowired".into(),
        archive: "beans.jar".into(),
        class_digest: "c".repeat(64),
        owner: Some(AnnotationOwner::Field(FieldOwner {
            start: annotation, end, binary_type: "Example".into(),
            name: name.into(), descriptor: Some(descriptor.into()),
        })),
        members: HashMap::new(),
    };
    let first = field("first", source.find("first,").unwrap() + "first,".len(), "[Ljava/util/List;");
    let second = field("second", source.find(';').unwrap() + 1, "[[Ljava/util/List;");
    let plan = native_role_plan();
    let roles: Vec<_> = [(&controller, &context), (&first, &beans), (&second, &beans)]
        .into_iter().map(|(occurrence, dependency)| {
            resolve_role(plan, AnnotationObservation { occurrence, dependency }).unwrap()
        }).collect();
    let mut names = Vec::new();
    let mut descriptors = Vec::new();
    crate::work_observations_af_perf_002::reset();
    metadata_relationships(&roles, source, "Example.java", "revision", &fields, |edge, proof| {
        assert_eq!(edge.relation, SemanticRelation::Autowired);
        assert_eq!(edge.object.name, "List<Service>[]");
        let field = proof[1].observation.occurrence.field_owner().unwrap();
        names.push(field.name.clone());
        descriptors.push(field.descriptor.clone().unwrap());
    });
    assert_eq!(names, ["first", "second"]);
    assert_eq!(descriptors, ["[Ljava/util/List;", "[[Ljava/util/List;"]);
    let work = crate::work_observations_af_perf_002::snapshot();
    assert_eq!((work.jvm_field_owner_selections, work.jvm_field_syntax_indexes), (1, 1));
    let wrong_rank = field("second", source.find(';').unwrap() + 1, "[Ljava/util/List;");
    let roles: Vec<_> = [(&controller, &context), (&first, &beans), (&wrong_rank, &beans)]
        .into_iter().map(|(occurrence, dependency)| {
            resolve_role(plan, AnnotationObservation { occurrence, dependency }).unwrap()
        }).collect();
    let mut names = Vec::new();
    crate::work_observations_af_perf_002::reset();
    metadata_relationships(&roles, source, "Example.java", "revision", &fields, |_, proof| {
        names.push(proof[1].observation.occurrence.field_owner().unwrap().name.clone());
    });
    assert_eq!(names, ["first"]);
    let work = crate::work_observations_af_perf_002::snapshot();
    assert_eq!((work.jvm_field_owner_selections, work.jvm_field_syntax_indexes), (1, 1));
}
#[test]
fn issue_192_java_annotation_roles_preserve_native_target_and_version() {
    let source = "@Configuration class Example { @Bean Object create() { return null; } }";
    let (captures, tree) = crate::compression::capture_pipeline::run_core_capture_pipeline_with_tree(
        crate::compression::language::safe_java_language().unwrap(), crate::queries::JAVA_QUERY,
        source, crate::compression::Fidelity::High, |_, raw, _| Some(raw.to_owned()),
    ).unwrap();
    let syntax = crate::ir::java_field_evidence::collect(&tree, &captures, true);
    let revision = "fixture-revision";
    let owner = "Example.java";
    let mut configuration = Occurrence {
        span: (0, "@Configuration".len()),
        name: "org.springframework.context.annotation.Configuration".into(),
        archive: "context.jar".into(),
        class_digest: "a".repeat(64),
        owner: Some(AnnotationOwner::Type(TypeOwner {
            start: 0,
            end: source.len(),
            binary_type: "Example".into(),
        })),
        members: HashMap::new(),
    };
    let method_start = source.find("@Bean").unwrap();
    let method_end = source.rfind('}').unwrap() - 1;
    let bean = Occurrence {
        span: (method_start, method_start + "@Bean".len()),
        name: "org.springframework.context.annotation.Bean".into(),
        owner: Some(AnnotationOwner::Method(MethodOwner {
            start: method_start,
            end: method_end,
            binary_type: "Example".into(),
            name: "create".into(),
            direct_type: false,
            parameters: Vec::new(),
            descriptor: None,
        })),
        archive: configuration.archive.clone(),
        class_digest: "b".repeat(64),
        members: HashMap::new(),
    };
    let mut dependency = ResolvedDependency {
        archive: configuration.archive.clone(),
        artifact: "org.springframework:spring-context".into(),
        sha256: "c".repeat(64),
        version: "6.1.0".into(),
    };
    let plan = native_role_plan();
    {
        let nested = Occurrence {
            span: bean.span,
            name: bean.name.clone(),
            owner: Some(AnnotationOwner::Method(MethodOwner {
                start: method_start,
                end: method_end,
                binary_type: "Example$Nested".into(),
                name: "create".into(),
                direct_type: false,
                parameters: Vec::new(),
                descriptor: None,
            })),
            archive: bean.archive.clone(),
            class_digest: bean.class_digest.clone(),
            members: HashMap::new(),
        };
        let qualify = |occurrence| {
            let observation = AnnotationObservation {
                occurrence,
                dependency: &dependency,
            };
            resolve_role(plan, observation).unwrap()
        };
        let qualified = [qualify(&configuration), qualify(&bean)];
        assert_eq!(qualified.each_ref().map(|role| role.recipe.role), [AnnotationKind::Configuration, AnnotationKind::Bean]);
        crate::work_observations_af_perf_002::reset();
        let mut edges = Vec::new();
        metadata_relationships(&qualified, source, owner, revision, &syntax, |edge, roles| {
            assert_eq!(roles.len(), 2);
            assert!(
                roles
                    .iter()
                    .all(|role| role.resolved.primary.origin.namespace == "spring")
            );
            edges.push(edge);
        });
        assert_eq!(edges.len(), 1);
        assert_eq!(crate::work_observations_af_perf_002::snapshot().jvm_field_syntax_indexes, 0);
        let edge = &edges[0];
        assert_eq!(edge.relation, SemanticRelation::BeanProduces);
        assert_eq!(edge.subject.name, "Example");
        assert_eq!(edge.object.name, "create");
        let Some(CanonicalEndpoint::Declaration { declaration, .. }) = &edge.object.canonical
        else {
            panic!("the compiler-owned method must retain its declaration");
        };
        assert_eq!(declaration.source, std::path::Path::new(owner));
        assert_eq!(declaration.source_hash, revision);
        assert_eq!(
            (declaration.start, declaration.end),
            (method_start, method_end)
        );
        let duplicates = [qualify(&configuration), qualify(&bean), qualify(&bean)];
        metadata_relationships(&duplicates, source, owner, revision, &syntax, |_, _| {
            panic!("multiple written bean observations cannot establish a unique method role");
        });
        let unmatched = Occurrence {
            span: (1, configuration.span.1), name: configuration.name.clone(),
            archive: configuration.archive.clone(), class_digest: configuration.class_digest.clone(),
            owner: Some(AnnotationOwner::Type(TypeOwner { start: 0, end: source.len(), binary_type: "Example".into() })),
            members: HashMap::new(),
        };
        let duplicates = [qualify(&configuration), qualify(&unmatched), qualify(&bean)];
        metadata_relationships(&duplicates, source, owner, revision, &syntax, |_, _| {
            panic!("a competing configuration observation without parser evidence still prevents uniqueness");
        });
        let nested = [qualify(&configuration), qualify(&nested)];
        metadata_relationships(&nested, source, owner, revision, &syntax, |_, _| {
            panic!("lexical containment alone cannot establish the declaring configuration");
        });
        let wrong_method = Occurrence {
            span: bean.span,
            name: bean.name.clone(),
            owner: Some(AnnotationOwner::Method(MethodOwner {
                start: method_start,
                end: method_end,
                binary_type: "Example".into(),
                name: "different".into(),
                direct_type: false,
                parameters: Vec::new(),
                descriptor: None,
            })),
            archive: bean.archive.clone(),
            class_digest: bean.class_digest.clone(),
            members: HashMap::new(),
        };
        let wrong = [qualify(&configuration), qualify(&wrong_method)];
        metadata_relationships(&wrong, source, owner, revision, &syntax, |_, _| {
            panic!("the attributed method name must agree with its exact parser-owned declaration");
        });
    }
    let target = JvmAnnotationTarget::Type;
    let mut package = builtin_roles(
        "spring",
        &dependency.artifact,
        native_role_slot(target),
        &[(&configuration.name, "\"configuration\"")],
    );
    package.descriptors[0].output = Output::JvmAnnotationClassification(target);
    package.rules[0].recognition = vec![vec![Condition {
        atom: Atom::ExactVersion("6.1.0".into()),
        negated: false,
    }]];
    let compile = |package| {
        Plan::compile(
            [package],
            NonZeroUsize::MIN,
            NonZeroUsize::new(3).unwrap(),
            |claim| Some(claim.to_owned()),
        )
    };
    let mut invalid_operand = package.clone();
    invalid_operand.rules[0].recognition[0].push(Condition {
        atom: Atom::JvmAnnotationBoolean {
            member: " enabled".into(),
            value: true,
            allow_default: false,
        },
        negated: false,
    });
    assert!(matches!(compile(invalid_operand), Err(Error::InvalidRule)));
    let mut contradictory = package.clone();
    contradictory.rules[0].recognition = vec![vec![
        Condition {
            atom: Atom::JvmAnnotationBoolean {
                member: "enabled".into(),
                value: true,
                allow_default: false,
            },
            negated: false,
        },
        Condition {
            atom: Atom::JvmAnnotationString {
                member: "enabled".into(),
                value: "true".into(),
                allow_default: false,
            },
            negated: false,
        },
    ]];
    assert!(matches!(compile(contradictory), Err(Error::InvalidRule)));
    let versioned = compile(package.clone()).unwrap();
    assert!(versioned.written_jvm_recipe(
        &dependency.artifact, &configuration.name, JvmAnnotationTarget::Type,
    ).is_none());
    assert_eq!(
        selected_role(&versioned, &configuration, &dependency),
        Some(AnnotationKind::Configuration)
    );
    let target = JvmAnnotationTarget::Method;
    let mut method_package = builtin_roles(
        "spring",
        &dependency.artifact,
        native_role_slot(target),
        &[(&bean.name, "\"bean\"")],
    );
    method_package.descriptors[0].output = Output::JvmAnnotationClassification(target);
    let compile_pair = |method: crate::semantic_intelligence::catalog::Package| {
        let mut combined = package.clone();
        combined.descriptors.extend(method.descriptors);
        combined.rules.extend(method.rules);
        Plan::compile(
            [combined],
            NonZeroUsize::MIN,
            NonZeroUsize::new(2).unwrap(),
            |claim| Some(claim.to_owned()),
        )
    };
    let edge_count = |plan: &Plan<String>| {
        let qualified: Vec<_> = [&configuration, &bean]
            .into_iter()
            .map(|occurrence| {
                let observation = AnnotationObservation {
                    occurrence,
                    dependency: &dependency,
                };
                resolve_role(plan, observation).unwrap()
            })
            .collect();
        let mut count = 0;
        metadata_relationships(&qualified, source, owner, revision, &syntax, |_, _| count += 1);
        count
    };
    assert_eq!(
        edge_count(&compile_pair(method_package.clone()).unwrap()),
        0
    );
    method_package.rules[0].claim = r#"{"role":"bean","projection":{"selector":"enclosing_type","relationship":"BeanProduces","owner_role":"configuration"}}"#.into();
    assert!(matches!(
        compile_pair(method_package.clone()),
        Err(Error::InvalidRule)
    ));
    method_package.rules[0].claim = r#"{"role":"bean","projection":{"selector":"enclosing_type","relation":"BeanProduces","owner_role":"configuration"}}"#.into();
    assert_eq!(
        edge_count(&compile_pair(method_package.clone()).unwrap()),
        1
    );
    method_package.rules[0].claim = r#"{"role":"bean","projection":{"selector":"same_declaration","relation":"ConfigurationProperties"}}"#.into();
    assert!(matches!(
        compile_pair(method_package),
        Err(Error::InvalidRule)
    ));
    package.rules[0].claim = "\"bean\"".into();
    assert!(matches!(compile(package), Err(Error::InvalidRule)));
    dependency.version = "6.2.0".into();
    assert_eq!(selected_role(&versioned, &configuration, &dependency), None);
    dependency.version = "6.1.0".into();
    dependency.artifact = "example:foreign".into();
    assert_eq!(selected_role(&versioned, &configuration, &dependency), None);
    dependency.artifact = "org.springframework:spring-context".into();
    configuration.owner = None;
    assert_eq!(selected_role(&versioned, &configuration, &dependency), None);
}
