//! Bounded protocol fitness fixture. Inputs stand in for admitted facts and
//! deployment evidence. This fixture owns no production graph or trust state.
use super::{Refusal, candidates::BoundedBuckets};
use crate::{
    layers::meta::canonical_endpoint::{CanonicalDeclaration, InvocationOccurrence},
    workspace::scope::WorkspaceScope,
};
use std::{num::NonZeroUsize, path::PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Origin {
    native: &'static str,
    framework_version: &'static str,
    profile_revision: u64,
    domain_revision: u64,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Method {
    Get,
    Post,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Segment {
    Literal(&'static str),
    Parameter,
    Runtime,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Consumer {
    written: InvocationOccurrence,
    origin: Origin,
    method: Method,
    path: Option<&'static [&'static str]>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Endpoint {
    action: CanonicalDeclaration,
    origin: Origin,
    deployment: Deployment,
    method: Method,
    template: &'static [Segment],
}

type Deployment = (&'static str, &'static str);
type Key = (Deployment, u64, Method, usize);

struct Binding<'a> {
    consumer: &'a InvocationOccurrence,
    configuration: &'a CanonicalDeclaration,
    deployment: Deployment,
    operation: Option<(&'a CanonicalDeclaration, Origin)>,
}

#[derive(Debug, Eq, PartialEq)]
enum Decision<'a> {
    Incomplete,
    RuntimeDependent,
    OutsideScope,
    Potential,
    Ambiguous,
    Established {
        consumer: &'a Consumer,
        endpoint: &'a Endpoint,
        configuration: &'a CanonicalDeclaration,
    },
}

fn index<'a>(
    scope: &WorkspaceScope,
    endpoints: impl IntoIterator<Item = &'a Endpoint>,
    bound: NonZeroUsize,
) -> Result<BoundedBuckets<Key, &'a Endpoint>, Refusal> {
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
                        fact.template.len(),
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
    index: &BoundedBuckets<Key, &'a Endpoint>,
    scope: &WorkspaceScope,
    consumer: &'a Consumer,
    binding: Option<&Binding<'a>>,
) -> (Decision<'a>, usize) {
    if !admits(scope, &consumer.written.source) {
        return (Decision::OutsideScope, 0);
    }
    let Some(path) = consumer.path else {
        return (Decision::RuntimeDependent, 0);
    };
    let Some(binding) = binding.filter(|binding| binding.consumer == &consumer.written) else {
        return (Decision::Incomplete, 0);
    };
    if !admits(scope, &binding.configuration.source) {
        return (Decision::OutsideScope, 0);
    }
    let key = (
        binding.deployment,
        consumer.origin.domain_revision,
        consumer.method,
        path.len(),
    );
    let candidates = index.get(&key).unwrap_or_default();
    let mut compatible = candidates.iter().copied().filter(|candidate| {
        admits(scope, &candidate.action.source)
            && candidate
                .template
                .iter()
                .zip(path)
                .all(|(segment, value)| match segment {
                    Segment::Literal(expected) => expected == value,
                    Segment::Parameter | Segment::Runtime => !value.is_empty(),
                })
    });
    let Some(endpoint) = compatible.next() else {
        return (Decision::Incomplete, candidates.len());
    };
    if compatible.next().is_some() {
        return (Decision::Ambiguous, candidates.len());
    }
    let decision = if endpoint.template.contains(&Segment::Runtime) {
        Decision::RuntimeDependent
    } else if binding.operation == Some((&endpoint.action, endpoint.origin)) {
        Decision::Established {
            consumer,
            endpoint,
            configuration: binding.configuration,
        }
    } else {
        Decision::Potential
    };
    (decision, candidates.len())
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

#[test]
fn semantic_http_composition_requires_independent_binding_and_scopes_retirement() {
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
        framework_version: "20.0.0",
        profile_revision: 3,
        domain_revision: 1,
    };
    let aspnet = Origin {
        native: "csharp",
        framework_version: "8.0",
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
        path: Some(&["orders", "42"]),
    };
    let configuration = declaration(frontend.join("binding.json"), "config-sha", 2);
    let endpoint = Endpoint {
        action: declaration(backend.join("Orders.cs"), "cs-sha", 18),
        origin: aspnet,
        deployment: ("api-project", "orders"),
        method: Method::Get,
        template: &[Segment::Literal("orders"), Segment::Parameter],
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
        deployment: endpoint.deployment,
        operation: None,
    };
    assert_eq!(
        compose(&graph_inputs, &scope, &consumer, None),
        (Decision::Incomplete, 0)
    );
    assert_eq!(
        compose(&graph_inputs, &scope, &consumer, Some(&binding)),
        (Decision::Potential, 1)
    );
    let incompatible_path = Consumer {
        path: Some(&["customers", "42"]),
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
            framework_version: "7.0",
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
        (Decision::Potential, 1)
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
        untouched.get(&(unrelated.deployment, 1, Method::Get, 2)),
        Some([&unrelated].as_slice())
    );

    let runtime = Endpoint {
        template: &[Segment::Literal("orders"), Segment::Runtime],
        ..endpoint.clone()
    };
    let dynamic = index(&scope, [&runtime], bound).unwrap();
    assert_eq!(
        compose(&dynamic, &scope, &consumer, Some(&binding)),
        (Decision::RuntimeDependent, 1)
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
}
