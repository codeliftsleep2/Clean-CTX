use super::*;
use super::super::routes::select_written_route;

#[cfg(feature = "csharp")]
#[test]
fn issue_192_java_endpoint_annotation_boolean_preserves_unknown() {
    use crate::layers::meta::http::Method;
    use crate::semantic_intelligence::{
        Refusal,
        catalog::{Atom, Error, Output, Plan, builtin_roles, http_domain_fixture, model::Condition},
    };
    use std::num::NonZeroUsize;

    let mut package = builtin_roles("example", "example:api", "example:endpoint", &[("api.Mapping", "GET")]);
    package.descriptors[0].output = Output::HttpEndpoint { domain_revision: 4 };
    package.rules[0].recognition[0].push(Condition {
        atom: Atom::JvmAnnotationBoolean { member: "enabled".into(), value: true, allow_default: true },
        negated: true,
    });
    let compile = |package| Plan::compile(
        [package, http_domain_fixture(4)], NonZeroUsize::MIN, NonZeroUsize::new(3).unwrap(),
        |claim| Some(claim.to_owned()),
    );
    assert!(matches!(compile(package.clone()), Err(Error::InvalidRule)));
    let mut malformed_alias = package.clone();
    malformed_alias.rules[0].claim = r#"{"method":"GET","path_members":["value","bad alias"]}"#.into();
    assert!(matches!(compile(malformed_alias), Err(Error::InvalidRule)));
    package.rules[0].claim =
        r#"{"method":"GET","path_members":["enabled","value"]}"#.into();
    assert!(matches!(compile(package.clone()), Err(Error::InvalidRule)));
    package.rules[0].claim = r#"{"method":"GET","path_members":["value"],"empty_default_path":true}"#.into();
    let plan = compile(package.clone()).unwrap();
    let dependency = ResolvedDependency {
        archive: "api.jar".into(), sha256: "a".repeat(64), artifact: "example:api".into(), version: "1.0.0".into(),
    };
    let mut occurrence = Occurrence {
        span: (0, 8), name: "api.Mapping".into(), archive: dependency.archive.clone(), class_digest: "a".repeat(64),
        owner: Some(AnnotationOwner::Method(MethodOwner {
            start: 0, end: 24, binary_type: "Orders".into(), name: "read".into(), direct_type: true,
            parameters: Vec::new(), descriptor: None,
        })),
        members: HashMap::from([("value".into(), Member { explicit: false, value: MemberValue::Strings(Vec::new()) })]),
    };
    for (member, expected) in [
        (None, Err(Refusal::UndeterminedApplicability)),
        (Some(Member { explicit: false, value: MemberValue::Boolean(true) }), Err(Refusal::NoApplicableRule)),
        (Some(Member { explicit: false, value: MemberValue::Boolean(false) }), Ok((Method::Get, Some(0)))),
        (Some(Member { explicit: true, value: MemberValue::Boolean(false) }), Ok((Method::Get, None))),
    ] {
        if let Some(member) = member {
            occurrence.members.insert("enabled".into(), member);
        }
        let observation = AnnotationObservation { occurrence: &occurrence, dependency: &dependency };
        let mut actual = Vec::new();
        project_endpoint(&plan, observation, Some(4), true, |result, origins, claim| {
            assert_eq!(origins.len(), usize::from(expected.is_ok()));
            assert_eq!(claim.is_some(), expected.is_ok());
            actual.push(result.map(|(method, route)| (method, route.map(<[_]>::len))));
        });
        assert_eq!(actual, [expected]);
    }
    package.rules[0].recognition[0][0] = Condition {
        atom: Atom::JvmAnnotationString {
            member: "mode".into(),
            value: "enabled".into(),
            allow_default: false,
        },
        negated: true,
    };
    let mut method_only = package.clone();
    method_only.rules[0].claim = "GET".into();
    assert!(matches!(compile(method_only), Err(Error::InvalidRule)));
    let mut mixed = package.clone();
    mixed.rules[0].recognition[0].push(Condition {
        atom: Atom::JvmAnnotationBoolean {
            member: "mode".into(),
            value: true,
            allow_default: false,
        },
        negated: false,
    });
    assert!(matches!(compile(mixed), Err(Error::InvalidRule)));
    let string_plan = compile(package.clone()).unwrap();
    for (explicit, value, expected) in [
        (true, MemberValue::String("disabled".into()), Ok(())),
        (
            true,
            MemberValue::Strings(vec!["disabled".into()]),
            Err(Refusal::UndeterminedApplicability),
        ),
        (
            false,
            MemberValue::String("disabled".into()),
            Err(Refusal::UndeterminedApplicability),
        ),
    ] {
        occurrence.members.insert("mode".into(), Member { explicit, value });
        let observation = AnnotationObservation { occurrence: &occurrence, dependency: &dependency };
        let mut actual = Vec::new();
        project_endpoint(&string_plan, observation, Some(4), false, |result, _, _| {
            actual.push(result.map(|_| ()));
        });
        assert_eq!(actual, [expected]);
    }
    let mut second_slot = package.descriptors[0].clone();
    second_slot.name = "example:alternate".into();
    let mut second_rule = package.rules[0].clone();
    second_rule.id = "alternate".into();
    second_rule.descriptor = second_slot.name.clone();
    second_rule.claim =
        r#"{"method":"GET","path_members":["mode"],"empty_default_path":true}"#.into();
    second_rule.recognition[0][0] = Condition {
        atom: Atom::JvmAnnotationString {
            member: "mode".into(),
            value: "disabled".into(),
            allow_default: true,
        },
        negated: false,
    };
    package.descriptors.push(second_slot);
    package.rules.push(second_rule);
    package.rules[0].claim =
        r#"{"method":"GET","path_members":["path","value"],"empty_default_path":true}"#.into();
    let mut reordered_slot = package.descriptors[0].clone();
    reordered_slot.name = "example:reordered".into();
    let mut reordered_rule = package.rules[0].clone();
    reordered_rule.id = "reordered".into();
    reordered_rule.descriptor = reordered_slot.name.clone();
    reordered_rule.claim =
        r#"{"method":"GET","path_members":["value","path"],"empty_default_path":true}"#.into();
    package.descriptors.push(reordered_slot);
    package.rules.push(reordered_rule);
    let mut prefix_slot = package.descriptors[0].clone();
    prefix_slot.name = "example:prefix".into();
    let mut prefix_rule = package.rules[0].clone();
    prefix_rule.id = "prefix".into();
    prefix_rule.descriptor = prefix_slot.name.clone();
    prefix_rule.claim =
        r#"{"method":"GET","path_members":["mode"],"target":"type_prefix"}"#.into();
    package.descriptors.push(prefix_slot);
    package.rules.push(prefix_rule);
    let shared = Plan::compile(
        [package, http_domain_fixture(4)],
        NonZeroUsize::new(4).unwrap(),
        NonZeroUsize::new(2).unwrap(),
        |claim| Some(claim.to_owned()),
    ).unwrap();
    let prefix_slots = shared.http_endpoint_slots_in_domain(
        4, "example:api", "api.Mapping",
        crate::layers::meta::http::EndpointRecipeTarget::TypePrefix,
    );
    assert!(prefix_slots.map(|(slot, _)| slot).eq(["example:prefix"]));
    crate::work_observations_af_perf_002::reset();
    occurrence.members.insert("mode".into(), Member {
        explicit: true,
        value: MemberValue::String("disabled".into()),
    });
    let mut outputs = Vec::new();
    project_endpoint(
        &shared,
        AnnotationObservation { occurrence: &occurrence, dependency: &dependency },
        Some(4),
        false,
        |result, _, _| outputs.push(result.map(|_| ())),
    );
    assert_eq!(outputs, [Ok(()), Ok(()), Ok(())]);
    let work = crate::work_observations_af_perf_002::snapshot();
    assert_eq!(work.jvm_explicit_member_scans, 1);
    assert_eq!(work.jvm_annotation_member_reads, 3);
    assert_eq!(work.jvm_route_recipe_selections, 2);
    #[cfg(feature = "spring_boot")]
    {
        use super::super::{annotation, projection};
        use crate::semantic_intelligence::JvmAnnotationTarget;
        use crate::spring_meta::annotations::{AnnotationKind, native_role_slot};

        let target = JvmAnnotationTarget::Method;
        let mut metadata = builtin_roles(
            "spring", "example:api", native_role_slot(target), &[("api.Mapping", r#""bean""#)],
        );
        metadata.descriptors[0].output = Output::JvmAnnotationClassification(target);
        metadata.rules[0].recognition[0].push(Condition {
            atom: Atom::JvmAnnotationString {
                member: "mode".into(), value: "disabled".into(), allow_default: false,
            },
            negated: false,
        });
        let metadata = Plan::compile(
            [metadata], NonZeroUsize::MIN, NonZeroUsize::new(2).unwrap(),
            |claim| Some(claim.to_owned()),
        ).unwrap();
        let observation = AnnotationObservation { occurrence: &occurrence, dependency: &dependency };
        crate::work_observations_af_perf_002::reset();
        let mut read = annotation::member_reader(observation.occurrence);
        let role = annotation::resolve_role_with_members(&metadata, observation, &mut read).unwrap();
        assert_eq!(role.recipe.role, AnnotationKind::Bean);
        let mut projected = Vec::new();
        projection::project_endpoint_with_members(&shared, observation, Some(4), false, &mut read, |result, _, _| {
            projected.push(result.map(|_| ()));
        });
        assert_eq!(projected, [Ok(()), Ok(()), Ok(())]);
        assert_eq!(crate::work_observations_af_perf_002::snapshot().jvm_annotation_member_reads, 3);
    }
    occurrence.members.get_mut("mode").unwrap().explicit = false;
    outputs.clear();
    crate::work_observations_af_perf_002::reset();
    project_endpoint(
        &shared,
        AnnotationObservation { occurrence: &occurrence, dependency: &dependency },
        Some(4),
        false,
        |result, _, _| outputs.push(result.map(|_| ())),
    );
    assert_eq!(outputs.iter().filter(|result| result.is_ok()).count(), 1);
    assert!(outputs.contains(&Err(Refusal::UndeterminedApplicability)));
    assert_eq!(crate::work_observations_af_perf_002::snapshot().jvm_annotation_member_reads, 1);
}

#[test]
fn issue_192_java_route_recipe_preserves_missing_and_competing_members() {
    use crate::layers::meta::http::{EndpointRecipe, Method, RouteShape};
    let recipe =
        EndpointRecipe::decode(r#"{"method":"GET","path_members":["path","value"]}"#).unwrap();
    assert_eq!(recipe.method, Method::Get);
    let mut occurrence = Occurrence {
        span: (0, 8),
        name: "api.Mapping".into(),
        archive: "api.jar".into(),
        class_digest: "a".repeat(64),
        owner: None,
        members: HashMap::new(),
    };
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    assert_eq!(occurrence.explicit_member(&recipe.path_members, None), Ok(None));
    occurrence.members.insert(
        "value".into(),
        Member {
            explicit: false,
            value: MemberValue::Strings(vec!["/default".into()]),
        },
    );
    occurrence.members.insert(
        "path".into(),
        Member {
            explicit: true,
            value: MemberValue::Strings(vec!["/orders".into()]),
        },
    );
    let routes = select_written_route(&occurrence, &recipe).unwrap();
    assert_eq!(routes, ["/orders"]);
    let prefixes = [
        RouteShape::from_written("/current"),
        RouteShape::from_written("/legacy"),
    ];
    let routes_with_duplicate = vec!["/orders".into(), "/orders".into()];
    let mut projected = Vec::new();
    assert_eq!(
        project_route_alternatives(
            &routes_with_duplicate,
            Some(&prefixes),
            std::num::NonZeroUsize::MIN,
            |route| projected.push(route),
        ),
        Err(crate::semantic_intelligence::Refusal::CandidateLimit),
    );
    assert!(projected.is_empty());
    project_route_alternatives(
        &routes_with_duplicate,
        Some(&prefixes),
        std::num::NonZeroUsize::new(2).unwrap(),
        |route| projected.push(route),
    )
    .unwrap();
    assert_eq!(
        projected,
        [
            RouteShape::from_written("/current/orders"),
            RouteShape::from_written("/legacy/orders"),
        ]
    );
    let alternatives = vec!["/orders".into(), "/returns".into()];
    let mixed_prefixes = [
        RouteShape::from_written("/current"),
        RouteShape::Unqualified,
    ];
    let mut projected = Vec::new();
    project_route_alternatives(
        &alternatives,
        Some(&mixed_prefixes),
        std::num::NonZeroUsize::new(4).unwrap(),
        |route| projected.push(route),
    )
    .unwrap();
    assert_eq!(
        projected,
        [
            RouteShape::from_written("/current/orders"),
            RouteShape::Unqualified,
            RouteShape::from_written("/current/returns"),
            RouteShape::Unqualified,
        ]
    );
    let suffix = RouteShape::from_written(&routes[0]);
    let prefixed = suffix
        .prefixed(&RouteShape::from_written("/customers/{customer}"));
    assert!(prefixed.matches_fixed_path(&["customers", "17", "orders"]));
    assert!(!prefixed.matches_fixed_path(&["orders"]));
    assert_eq!(
        suffix.prefixed(&RouteShape::from_written("/customers/**")),
        RouteShape::Unqualified
    );
    occurrence.members.insert(
        "condition".into(),
        Member {
            explicit: true,
            value: MemberValue::Unprojected,
        },
    );
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    assert!(occurrence.members.remove("condition").is_some());
    occurrence.members.get_mut("path").unwrap().value = MemberValue::Strings(vec!["/orders".into(), "/archive".into()]);
    assert_eq!(
        select_written_route(&occurrence, &recipe).unwrap(),
        ["/orders", "/archive"],
    );
    occurrence.members.get_mut("value").unwrap().explicit = true;
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    assert_eq!(occurrence.explicit_member(&recipe.path_members, None), Err(crate::semantic_intelligence::Refusal::CompetingProof));
    let aliases = EndpointRecipe::decode(
        r#"{"method":"GET","path_members":["path","value"],"allow_equal_path_aliases":true}"#,
    )
    .unwrap();
    assert_eq!(select_written_route(&occurrence, &aliases), None);
    occurrence.members.get_mut("value").unwrap().value = MemberValue::Strings(vec!["/orders".into(), "/archive".into()]);
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    assert_eq!(
        select_written_route(&occurrence, &aliases).unwrap(),
        ["/orders", "/archive"]
    );
    occurrence.members.get_mut("path").unwrap().value = MemberValue::String("/orders".into());
    occurrence.members.get_mut("value").unwrap().value = MemberValue::Strings(vec!["/orders".into()]);
    assert_eq!(select_written_route(&occurrence, &aliases).unwrap(), ["/orders"]);
    let reversed = EndpointRecipe::decode(
        r#"{"method":"GET","path_members":["value","path"],"allow_equal_path_aliases":true}"#,
    )
    .unwrap();
    assert_eq!(aliases.path_members, reversed.path_members);
    assert_eq!(select_written_route(&occurrence, &reversed).unwrap(), ["/orders"]);
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    let empty_default = EndpointRecipe::decode(
        r#"{"method":"GET","path_members":["path","value"],"empty_default_path":true}"#,
    )
    .unwrap();
    occurrence.members.insert(
        "path".into(),
        Member {
            explicit: false,
            value: MemberValue::Strings(Vec::new()),
        },
    );
    occurrence.members.insert(
        "value".into(),
        Member {
            explicit: false,
            value: MemberValue::Strings(vec![String::new()]),
        },
    );
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    assert!(select_written_route(&occurrence, &empty_default).is_some_and(<[_]>::is_empty));
    assert!(occurrence.members.remove("value").is_some());
    assert_eq!(select_written_route(&occurrence, &empty_default), None);
    occurrence.members.insert(
        "value".into(),
        Member {
            explicit: false,
            value: MemberValue::Boolean(false),
        },
    );
    assert_eq!(select_written_route(&occurrence, &empty_default), None);
    occurrence.members.get_mut("value").unwrap().explicit = true;
    assert_eq!(occurrence.explicit_member(&empty_default.path_members, None), Ok(Some(&MemberValue::Boolean(false))));
    assert_eq!(select_written_route(&occurrence, &empty_default), None);
    occurrence.members.get_mut("value").unwrap().value = MemberValue::Unprojected;
    assert_eq!(occurrence.explicit_member(&empty_default.path_members, Some(MemberValue::eq)), Err(crate::semantic_intelligence::Refusal::MissingProof));
}

#[cfg(feature = "csharp")]
#[test]
fn issue_192_java_endpoint_projections_coalesce_only_agreeing_routes() {
    let orders = [String::from("/orders")];
    let fallback = [String::from("/fallback")];
    let mut route = Some(orders.as_slice());
    merge_written_route(&mut route, Some(&orders));
    assert_eq!(route, Some(orders.as_slice()));
    merge_written_route(&mut route, Some(&fallback));
    merge_written_route(&mut route, Some(&orders));
    assert_eq!(route, None);

    let mut route = Some(orders.as_slice());
    merge_written_route(&mut route, None);
    assert_eq!(route, None);
}
