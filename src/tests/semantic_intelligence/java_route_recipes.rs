use super::*;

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
        type_owner: None,
        members: HashMap::new(),
    };
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    occurrence.members.insert(
        "value".into(),
        Member {
            explicit: false,
            values: vec!["/default".into()],
        },
    );
    occurrence.members.insert(
        "path".into(),
        Member {
            explicit: true,
            values: vec!["/orders".into()],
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
        .clone()
        .prefixed(RouteShape::from_written("/customers/{customer}"));
    assert!(prefixed.matches_fixed_path(&["customers", "17", "orders"]));
    assert!(!prefixed.matches_fixed_path(&["orders"]));
    assert_eq!(
        suffix.prefixed(RouteShape::from_written("/customers/**")),
        RouteShape::Unqualified
    );
    occurrence.members.insert(
        "condition".into(),
        Member {
            explicit: true,
            values: Vec::new(),
        },
    );
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    assert!(occurrence.members.remove("condition").is_some());
    occurrence
        .members
        .get_mut("path")
        .unwrap()
        .values
        .push("/archive".into());
    assert_eq!(
        select_written_route(&occurrence, &recipe).unwrap(),
        ["/orders", "/archive"],
    );
    occurrence.members.get_mut("value").unwrap().explicit = true;
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    let aliases = EndpointRecipe::decode(
        r#"{"method":"GET","path_members":["path","value"],"allow_equal_path_aliases":true}"#,
    )
    .unwrap();
    assert_eq!(select_written_route(&occurrence, &aliases), None);
    occurrence.members.get_mut("value").unwrap().values = vec!["/orders".into(), "/archive".into()];
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    assert_eq!(
        select_written_route(&occurrence, &aliases).unwrap(),
        ["/orders", "/archive"]
    );
    let empty_default = EndpointRecipe::decode(
        r#"{"method":"GET","path_members":["path","value"],"empty_default_path":true}"#,
    )
    .unwrap();
    occurrence.members.insert(
        "path".into(),
        Member {
            explicit: false,
            values: Vec::new(),
        },
    );
    occurrence.members.insert(
        "value".into(),
        Member {
            explicit: false,
            values: vec![String::new()],
        },
    );
    assert_eq!(select_written_route(&occurrence, &recipe), None);
    assert!(select_written_route(&occurrence, &empty_default).is_some_and(<[_]>::is_empty));
    assert!(occurrence.members.remove("value").is_some());
    assert_eq!(select_written_route(&occurrence, &empty_default), None);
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
