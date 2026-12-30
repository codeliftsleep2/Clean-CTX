use super::*;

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
        metadata_relationships(&qualified, source, owner, revision, &syntax, crate::compression::Fidelity::High, |edge, roles| {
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
        metadata_relationships(&duplicates, source, owner, revision, &syntax, crate::compression::Fidelity::High, |_, _| {
            panic!("multiple written bean observations cannot establish a unique method role");
        });
        let unmatched = Occurrence {
            span: (1, configuration.span.1), name: configuration.name.clone(),
            archive: configuration.archive.clone(), class_digest: configuration.class_digest.clone(),
            owner: Some(AnnotationOwner::Type(TypeOwner { start: 0, end: source.len(), binary_type: "Example".into() })),
            members: HashMap::new(),
        };
        let duplicates = [qualify(&configuration), qualify(&unmatched), qualify(&bean)];
        metadata_relationships(&duplicates, source, owner, revision, &syntax, crate::compression::Fidelity::High, |_, _| {
            panic!("a competing configuration observation without parser evidence still prevents uniqueness");
        });
        let nested = [qualify(&configuration), qualify(&nested)];
        metadata_relationships(&nested, source, owner, revision, &syntax, crate::compression::Fidelity::High, |_, _| {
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
        metadata_relationships(&wrong, source, owner, revision, &syntax, crate::compression::Fidelity::High, |_, _| {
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
        metadata_relationships(&qualified, source, owner, revision, &syntax, crate::compression::Fidelity::High, |_, _| count += 1);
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
