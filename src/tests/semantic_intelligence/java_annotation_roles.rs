use super::{
    annotation::{NativeRole, metadata_relationships, resolve_role},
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
    assert!(Capture::decode(&format!("{valid}{second}\t{descriptor}\n")).is_some());
    assert!(Capture::decode(&format!("{valid}{second}\t{}\n", STANDARD.encode("I"))).is_none());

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
        "example",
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
    .map(|(recipe, _)| recipe.role)
}

#[test]
fn issue_192_java_annotation_roles_preserve_native_target_and_version() {
    let source = "@Configuration class Example { @Bean Object create() { return null; } }";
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
        let qualified: Vec<_> = [&configuration, &bean]
            .into_iter()
            .map(|occurrence| {
                let observation = AnnotationObservation {
                    occurrence,
                    dependency: &dependency,
                };
                let (recipe, resolved) = resolve_role(plan, observation).unwrap();
                NativeRole {
                    observation,
                    recipe,
                    resolved,
                }
            })
            .collect();
        assert_eq!(qualified[0].recipe.role, AnnotationKind::Configuration);
        assert_eq!(qualified[1].recipe.role, AnnotationKind::Bean);
        let mut edges = Vec::new();
        metadata_relationships(&qualified, source, owner, revision, |edge, roles| {
            assert_eq!(roles.len(), 2);
            assert!(
                roles
                    .iter()
                    .all(|role| role.resolved.equivalent_origins.len() == 1)
            );
            edges.push(edge);
        });
        assert_eq!(edges.len(), 1);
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
            NonZeroUsize::new(2).unwrap(),
            |claim| Some(claim.to_owned()),
        )
    };
    let versioned = compile(package.clone()).unwrap();
    assert_eq!(
        selected_role(&versioned, &configuration, &dependency),
        Some(AnnotationKind::Configuration)
    );
    let target = JvmAnnotationTarget::Method;
    let mut method_package = builtin_roles(
        "method",
        &dependency.artifact,
        native_role_slot(target),
        &[(&bean.name, "\"bean\"")],
    );
    method_package.descriptors[0].output = Output::JvmAnnotationClassification(target);
    let compile_pair = |method| {
        Plan::compile(
            [package.clone(), method],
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
                let (recipe, resolved) = resolve_role(plan, observation).unwrap();
                NativeRole {
                    observation,
                    recipe,
                    resolved,
                }
            })
            .collect();
        let mut count = 0;
        metadata_relationships(&qualified, source, owner, revision, |_, _| count += 1);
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
