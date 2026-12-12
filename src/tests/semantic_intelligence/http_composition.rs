//! Bounded protocol fitness controls over fixture and native artifact facts.
//! Deployment and knowledge bindings are controlled inputs. The tests own no
//! production graph or trust state.
use super::{Refusal, candidates::BoundedBuckets};
use crate::{
    layers::meta::{
        canonical_endpoint::{CanonicalDeclaration, InvocationOccurrence},
        http::{Method, RouteShape, Segment},
        semantic::SemanticDependency,
    },
    workspace::scope::WorkspaceScope,
};
use std::{num::NonZeroUsize, path::PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Origin<'a> {
    native: &'static str,
    framework_version: Option<&'a str>,
    profile_revision: u64,
    domain_revision: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Consumer<'a> {
    written: InvocationOccurrence,
    origin: Origin<'a>,
    method: Method,
    path: Option<Vec<&'a str>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Endpoint<'a> {
    action: CanonicalDeclaration,
    origin: Origin<'a>,
    deployment: Deployment,
    method: Method,
    template: RouteShape<'a>,
}

type Deployment = (&'static str, &'static str);
type Key = (Deployment, u64, Method, Option<usize>);

struct Binding<'a> {
    consumer: &'a InvocationOccurrence,
    configuration: &'a CanonicalDeclaration,
    configuration_snapshot: &'a SemanticDependency,
    deployment: Deployment,
    operation: Option<(&'a CanonicalDeclaration, Origin<'a>)>,
}

#[derive(Debug, Eq, PartialEq)]
enum Decision<'a> {
    Incomplete,
    UnqualifiedPath,
    UnqualifiedRoute,
    OutsideScope,
    Potential {
        endpoint: &'a Endpoint<'a>,
        configuration: &'a CanonicalDeclaration,
    },
    Ambiguous,
    Established {
        consumer: &'a Consumer<'a>,
        endpoint: &'a Endpoint<'a>,
        configuration: &'a CanonicalDeclaration,
    },
}

fn index<'a>(
    scope: &WorkspaceScope,
    endpoints: impl IntoIterator<Item = &'a Endpoint<'a>>,
    bound: NonZeroUsize,
) -> Result<BoundedBuckets<Key, &'a Endpoint<'a>>, Refusal> {
    BoundedBuckets::compile(
        endpoints
            .into_iter()
            .filter(|fact| admits(scope, &fact.action.source))
            .map(|fact| {
                (
                    (
                        fact.deployment,
                        fact.origin.domain_revision,
                        fact.method,
                        fact.template.arity(),
                    ),
                    fact,
                )
            }),
        bound,
    )
}

fn admits(scope: &WorkspaceScope, path: &std::path::Path) -> bool {
    path.to_str().is_some_and(|path| scope.admits(path))
}

fn compose<'a>(
    index: &BoundedBuckets<Key, &'a Endpoint<'a>>,
    scope: &WorkspaceScope,
    consumer: &'a Consumer<'a>,
    binding: Option<&Binding<'a>>,
) -> (Decision<'a>, usize) {
    compose_recorded(index, scope, consumer, binding, |_| {})
}

fn compose_recorded<'a>(
    index: &BoundedBuckets<Key, &'a Endpoint<'a>>,
    scope: &WorkspaceScope,
    consumer: &'a Consumer<'a>,
    binding: Option<&Binding<'a>>,
    mut record_partition: impl FnMut(Key),
) -> (Decision<'a>, usize) {
    if !admits(scope, &consumer.written.source) {
        return (Decision::OutsideScope, 0);
    }
    let Some(path) = consumer.path.as_deref() else {
        return (Decision::UnqualifiedPath, 0);
    };
    let Some(binding) = binding.filter(|binding| binding.consumer == &consumer.written) else {
        return (Decision::Incomplete, 0);
    };
    if !admits(scope, &binding.configuration.source) {
        return (Decision::OutsideScope, 0);
    }
    if binding.configuration.source.to_str()
        != Some(binding.configuration_snapshot.file_path.as_str())
        || binding.configuration_snapshot.source_hash.as_deref()
            != Some(binding.configuration.source_hash.as_str())
    {
        return (Decision::Incomplete, 0);
    }
    let unqualified = (
        binding.deployment,
        consumer.origin.domain_revision,
        consumer.method,
        None,
    );
    record_partition(unqualified);
    let key = (
        unqualified.0,
        unqualified.1,
        unqualified.2,
        Some(path.len()),
    );
    record_partition(key);
    if index.get(&unqualified).is_some() {
        return (Decision::UnqualifiedRoute, 0);
    }
    let candidates = index.get(&key).unwrap_or_default();
    let mut compatible = candidates.iter().copied().filter(|candidate| {
        admits(scope, &candidate.action.source) && candidate.template.matches_fixed_path(path)
    });
    let Some(endpoint) = compatible.next() else {
        return (Decision::Incomplete, candidates.len());
    };
    if compatible.next().is_some() {
        return (Decision::Ambiguous, candidates.len());
    }
    let decision = if endpoint.origin.framework_version.is_some()
        && consumer.origin.framework_version.is_some()
        && binding.operation == Some((&endpoint.action, endpoint.origin))
    {
        Decision::Established {
            consumer,
            endpoint,
            configuration: binding.configuration,
        }
    } else {
        Decision::Potential {
            endpoint,
            configuration: binding.configuration,
        }
    };
    (decision, candidates.len())
}

#[cfg(all(feature = "angular", feature = "csharp"))]
#[test]
fn semantic_http_composition_uses_native_artifacts_and_records_empty_partitions() {
    use crate::{
        angular_meta::rx::capture_http_orders_fixture,
        dotnet_meta::semantic::{aspnet_http::tests::compile_orders, known_csharp_type_identities},
        ir::csharp_resolution::resolve_compilation_units,
    };
    use std::collections::BTreeMap;

    let workspace = tempfile::tempdir().unwrap();
    let frontend = workspace.path().join("frontend");
    let backend = workspace.path().join("backend");
    for root in [&frontend, &backend] {
        std::fs::create_dir(root).unwrap();
    }
    let scope =
        WorkspaceScope::new(frontend.to_str(), &[backend.to_string_lossy().into_owned()]).unwrap();
    let (configuration, configuration_snapshot) = configuration_fixture(&frontend);
    let requests = capture_http_orders_fixture(&frontend);
    let backend_artifact = compile_orders(&backend);
    let classes = resolve_compilation_units(
        std::slice::from_ref(backend_artifact.csharp_resolution_unit().unwrap()),
        &known_csharp_type_identities(),
    );
    let actions = backend_artifact.csharp_http_endpoint_facts(&classes);
    assert_eq!((requests.len(), actions.len()), (9, 7));

    // The service, profile and domain bindings are the controlled inputs to
    // this test. Method, path, revision and occurrence come from the adapters.
    let deployment = ("api-project", "orders");
    let consumers: Vec<_> = requests
        .iter()
        .filter(|request| !request.conditional)
        .filter_map(|request| {
            Some(Consumer {
                written: request.invocation.clone(),
                origin: Origin {
                    native: "typescript",
                    framework_version: Some(&request.framework_version),
                    profile_revision: 3,
                    domain_revision: 1,
                },
                method: request.method?,
                path: request.path.as_ref()?.segments().map(Iterator::collect),
            })
        })
        .collect();
    let endpoints: Vec<_> = actions
        .iter()
        .filter(|action| matches!(action.action.name.as_str(), "Read" | "Write" | "Archive"))
        .map(|action| Endpoint {
            action: action.action.clone(),
            origin: Origin {
                native: "csharp",
                framework_version: None,
                profile_revision: 7,
                domain_revision: 1,
            },
            deployment,
            method: action.method,
            template: action.shape(),
        })
        .collect();
    let initially_visible = index(
        &scope,
        endpoints.iter().filter(|fact| fact.method != Method::Get),
        NonZeroUsize::MIN,
    )
    .unwrap();
    let mut dependencies = BTreeMap::<_, Vec<_>>::new();
    for consumer in &consumers {
        let binding = Binding {
            consumer: &consumer.written,
            configuration: &configuration,
            configuration_snapshot: &configuration_snapshot,
            deployment,
            operation: None,
        };
        let result = compose_recorded(
            &initially_visible,
            &scope,
            consumer,
            Some(&binding),
            |key| {
                dependencies.entry(key).or_default().push(&consumer.written);
            },
        );
        if consumer.path.is_none() {
            assert_eq!(result, (Decision::UnqualifiedPath, 0));
            continue;
        }
        match consumer.method {
            Method::Get => assert_eq!(result, (Decision::Incomplete, 0)),
            Method::Post => assert!(matches!(
                result, (Decision::Potential { endpoint, .. }, 1) if endpoint.action.name == "Write"
            )),
            _ => panic!("unexpected consumer method"),
        }
    }
    let changed_key = (deployment, 1, Method::Get, Some(2));
    let affected = dependencies.get(&changed_key).unwrap();
    assert_eq!(affected.len(), 3);
    let get = consumers
        .iter()
        .find(|consumer| &consumer.written == affected[0])
        .unwrap();
    assert_eq!(get.method, Method::Get);
    assert!(!dependencies.contains_key(&(deployment, 1, Method::Put, None)));
    assert_ne!(
        dependencies.get(&(deployment, 1, Method::Post, Some(1))),
        Some(affected)
    );

    let replacement_partition = index(
        &scope,
        endpoints.iter().filter(|fact| fact.method == Method::Get),
        NonZeroUsize::MIN,
    )
    .unwrap();
    let mut binding = Binding {
        consumer: &get.written,
        configuration: &configuration,
        configuration_snapshot: &configuration_snapshot,
        deployment,
        operation: None,
    };
    assert!(matches!(
        compose(&replacement_partition, &scope, get, Some(&binding)),
        (Decision::Potential { endpoint, configuration: proof }, 1)
            if endpoint.action.name == "Read" && proof == &configuration
    ));
    let get_endpoint = endpoints
        .iter()
        .find(|endpoint| endpoint.method == Method::Get)
        .unwrap();
    binding.operation = Some((&get_endpoint.action, get_endpoint.origin));
    assert_eq!(
        compose(&replacement_partition, &scope, get, Some(&binding)),
        (
            Decision::Potential {
                endpoint: get_endpoint,
                configuration: &configuration
            },
            1
        )
    );
}

#[test]
fn semantic_http_domain_preserves_bounds_on_path_and_template_evidence() {
    use crate::layers::meta::http::Path;

    assert_eq!(
        Path::from_written("/".into()).segments().unwrap().count(),
        0
    );
    assert_eq!(
        Path::from_written("/v1/orders-42".into())
            .segments()
            .unwrap()
            .collect::<Vec<_>>(),
        ["v1", "orders-42"],
    );
    for path in [
        "/v1/",
        "//host/path",
        "/a//b",
        "/a/../b",
        "/a%2Fb",
        "/a?b=c",
        "/a#b",
    ] {
        let written = Path::from_written(path.into());
        assert_eq!(written.as_str(), path);
        assert!(written.segments().is_none(), "{path}");
    }
    assert_eq!(RouteShape::from_written("/").arity(), Some(0));
    assert_eq!(
        RouteShape::from_written("/orders/{order_id}"),
        RouteShape::Fixed(vec![Segment::Literal("orders"), Segment::Parameter]),
    );
    for template in [
        "/orders/{id:int}",
        "/orders/{id?}",
        "/orders/{*rest}",
        "/[controller]/[action]",
        "/orders/{id}.json",
        "/orders/%7Bid%7D",
    ] {
        assert_eq!(
            RouteShape::from_written(template),
            RouteShape::Unqualified,
            "{template}"
        );
    }
}

fn declaration(source: PathBuf, revision: &str, offset: usize) -> CanonicalDeclaration {
    CanonicalDeclaration {
        source,
        source_hash: revision.into(),
        start: offset,
        end: offset + 1,
        name: "fixture".into(),
        kind: "declaration".into(),
    }
}

fn configuration_fixture(root: &std::path::Path) -> (CanonicalDeclaration, SemanticDependency) {
    let path = root.join("binding.json");
    std::fs::write(&path, r#"{"project":"api-project","service":"orders"}"#).unwrap();
    let snapshot = SemanticDependency::current(path.to_str().unwrap().into());
    let configuration = declaration(path, snapshot.source_hash.as_deref().unwrap(), 1);
    (configuration, snapshot)
}

#[test]
fn semantic_http_composition_requires_independent_binding_and_scopes_retirement() {
    assert_eq!(Method::from_token("GET"), Some(Method::Get));
    assert_eq!(Method::from_token("get"), None);
    let workspace = tempfile::tempdir().unwrap();
    let frontend = workspace.path().join("frontend");
    let backend = workspace.path().join("backend");
    let outside = workspace.path().join("outside");
    for root in [&frontend, &backend, &outside] {
        std::fs::create_dir(root).unwrap();
    }
    let scope =
        WorkspaceScope::new(frontend.to_str(), &[backend.to_string_lossy().into_owned()]).unwrap();
    let angular = Origin {
        native: "typescript",
        framework_version: Some("20.0.0"),
        profile_revision: 3,
        domain_revision: 1,
    };
    let aspnet = Origin {
        native: "csharp",
        framework_version: Some("8.0"),
        profile_revision: 7,
        domain_revision: 1,
    };
    let consumer = Consumer {
        written: InvocationOccurrence {
            source: frontend.join("app.ts"),
            source_hash: "ts-sha".into(),
            start: 10,
            end: 30,
        },
        origin: angular,
        method: Method::Get,
        path: Some(vec!["orders", "42"]),
    };
    let (configuration, configuration_snapshot) = configuration_fixture(&frontend);
    let endpoint = Endpoint {
        action: declaration(backend.join("Orders.cs"), "cs-sha", 18),
        origin: aspnet,
        deployment: ("api-project", "orders"),
        method: Method::Get,
        template: RouteShape::Fixed(vec![Segment::Literal("orders"), Segment::Parameter]),
    };
    let unrelated = Endpoint {
        deployment: ("billing-project", "orders"),
        ..endpoint.clone()
    };
    let post = Endpoint {
        method: Method::Post,
        ..endpoint.clone()
    };
    let other_revision = Endpoint {
        origin: Origin {
            domain_revision: 2,
            ..aspnet
        },
        ..endpoint.clone()
    };
    let outside_endpoint = Endpoint {
        action: declaration(outside.join("Orders.cs"), "other-sha", 18),
        ..endpoint.clone()
    };
    let bound = NonZeroUsize::new(2).unwrap();
    let graph_inputs = index(
        &scope,
        [
            &endpoint,
            &unrelated,
            &post,
            &other_revision,
            &outside_endpoint,
        ],
        bound,
    )
    .unwrap();
    let mut binding = Binding {
        consumer: &consumer.written,
        configuration: &configuration,
        configuration_snapshot: &configuration_snapshot,
        deployment: endpoint.deployment,
        operation: None,
    };
    assert_eq!(
        compose(&graph_inputs, &scope, &consumer, None),
        (Decision::Incomplete, 0)
    );
    assert_eq!(
        compose(&graph_inputs, &scope, &consumer, Some(&binding)),
        (
            Decision::Potential {
                endpoint: &endpoint,
                configuration: &configuration
            },
            1
        )
    );
    let incompatible_path = Consumer {
        path: Some(vec!["customers", "42"]),
        ..consumer.clone()
    };
    assert_eq!(
        compose(&graph_inputs, &scope, &incompatible_path, Some(&binding)),
        (Decision::Incomplete, 1)
    );
    binding.operation = Some((&endpoint.action, endpoint.origin));
    assert_eq!(
        compose(&graph_inputs, &scope, &consumer, Some(&binding)),
        (
            Decision::Established {
                consumer: &consumer,
                endpoint: &endpoint,
                configuration: &configuration
            },
            1
        ),
    );
    let replacement = Endpoint {
        origin: Origin {
            native: "java",
            framework_version: Some("7.0"),
            profile_revision: 2,
            ..aspnet
        },
        action: declaration(backend.join("Orders.java"), "java-sha", 22),
        ..endpoint.clone()
    };
    let ambiguous = index(&scope, [&endpoint, &replacement], bound).unwrap();
    assert_eq!(
        compose(&ambiguous, &scope, &consumer, Some(&binding)),
        (Decision::Ambiguous, 2)
    );
    let third = Endpoint {
        action: declaration(backend.join("Other.cs"), "third-sha", 18),
        ..endpoint.clone()
    };
    assert!(matches!(
        index(&scope, [&endpoint, &replacement, &third], bound),
        Err(Refusal::CandidateLimit)
    ));

    // Model replacing only the affected deployment partition. The existing
    // binding cannot survive retirement of its exact action and origin.
    let untouched = index(&scope, [&unrelated], bound).unwrap();
    let affected = index(&scope, [&replacement], bound).unwrap();
    assert_eq!(
        compose(&affected, &scope, &consumer, Some(&binding)),
        (
            Decision::Potential {
                endpoint: &replacement,
                configuration: &configuration
            },
            1
        )
    );
    binding.operation = Some((&replacement.action, replacement.origin));
    assert_eq!(
        compose(&affected, &scope, &consumer, Some(&binding)).0,
        Decision::Established {
            consumer: &consumer,
            endpoint: &replacement,
            configuration: &configuration
        }
    );
    assert_eq!(
        untouched.get(&(unrelated.deployment, 1, Method::Get, Some(2))),
        Some([&unrelated].as_slice())
    );

    let unqualified = Endpoint {
        template: RouteShape::Unqualified,
        ..endpoint.clone()
    };
    let dynamic = index(&scope, [&unqualified, &endpoint], bound).unwrap();
    let mut consulted = Vec::new();
    assert_eq!(
        compose_recorded(&dynamic, &scope, &consumer, Some(&binding), |key| consulted
            .push(key)),
        (Decision::UnqualifiedRoute, 0)
    );
    assert_eq!(
        consulted,
        [
            (endpoint.deployment, 1, Method::Get, None),
            (endpoint.deployment, 1, Method::Get, Some(2)),
        ]
    );
    let mut edited = consumer.clone();
    edited.written.source_hash.push_str("-edited");
    assert_eq!(
        compose(&affected, &scope, &edited, Some(&binding)),
        (Decision::Incomplete, 0)
    );
    let outside_configuration = declaration(outside.join("binding.json"), "config-sha", 2);
    let outside_binding = Binding {
        configuration: &outside_configuration,
        ..binding
    };
    assert_eq!(
        compose(&affected, &scope, &consumer, Some(&outside_binding)),
        (Decision::OutsideScope, 0)
    );
    std::fs::write(&configuration.source, r#"{"project":"other"}"#).unwrap();
    let changed = SemanticDependency::current(configuration_snapshot.file_path.clone());
    let stale = Binding {
        configuration_snapshot: &changed,
        ..binding
    };
    assert_eq!(
        compose(&affected, &scope, &consumer, Some(&stale)),
        (Decision::Incomplete, 0)
    );
}
