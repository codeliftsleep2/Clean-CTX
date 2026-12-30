use crate::{
    compression::Fidelity,
    ir::csharp_resolution::resolve_compilation_units,
    layers::meta::semantic::SemanticRelation,
    mcp::semantic_compilation::compile::{CompilationRequest, compile_source_artifact},
};

pub(crate) fn compile_orders(
    root: &std::path::Path,
) -> crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact {
    compile_orders_source(root, ORDERS_SOURCE)
}

fn compile_orders_source(
    root: &std::path::Path,
    source: &str,
) -> crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact {
    let path = root.join("Orders.cs");
    let file = path.to_str().unwrap();
    std::fs::write(&path, source).unwrap();
    compile_source_artifact(CompilationRequest {
        file_path: file,
        source,
        fidelity: Fidelity::High,
        config: &crate::tests::test_config(),
        authorized_roots: &[root.into()],
        typescript_project: None,
        focus: None,
        skip_set: None,
        path_alias: file,
        previous_version: 0,
        canonical_owner: file,
        csharp_authority: None,
    })
    .unwrap()
}

const ORDERS_SOURCE: &str = r#"
using Microsoft.AspNetCore.Mvc;
namespace Api {
    [Route("~/api")]
    public class Orders : ControllerBase {
        [HttpGet("/orders/{id}")]
        public string Read(int id) => "";
        [HttpPost("~/orders")]
        public string Write() => "";
        [HttpPut("/archive/{id:int}")]
        public string Archive(int id) => "";
        [HttpGet("relative/{id}")]
        public string Relative(int id) => "";
        [HttpGet(Name = "/named")]
        public string Named() => "";
        [HttpGet("/compound" + "/route")]
        public string Compound() => "";
        [HttpGet("/escaped\u002fpath")]
        public string Escaped() => "";
        [return: HttpGet("/wrong-target")]
        public string ReturnTarget() => "";
        [HttpExtended("/extended")]
        public string Extended() => "";
    }
}
namespace Decoy {
    class HttpGetAttribute : System.Attribute {
        public HttpGetAttribute(string value) {}
    }
    public class Other : ControllerBase {
        [HttpGet("/wrong-owner")]
        public string WrongOwner() => "";
    }
}
"#;

const ADDITIONAL_ACTIONS: &str = r#"
        [HttpDelete("/orders/{id}")]
        public string Delete(int id) => "";
        [HttpPatch("/orders/{id}")]
        public string Patch(int id) => "";
        [HttpHead("/orders/{id}")]
        public string Head(int id) => "";
        [HttpOptions("/orders/{id}")]
        public string Options(int id) => "";

        [Route("/nested-only")]
        private class NestedRoute {}

        public struct NestedHelper {
            [HttpGet("/not-an-action")]
            public string NestedMethod() => "";
        }
        [method: HttpGet("/explicit")]
        public string ExplicitMethod() => "";
        [System.Obsolete]
        public string UnrelatedAttribute() => "";
        [HttpGet]
        public string Omitted() => "";
        [HttpGet( )]
        public string Empty() => "";
        [HttpGet("")]
        public string EmptyTemplate() => "";
        [HttpGet(/* no template */)]
        public string CommentedEmpty() => "";
        [HttpGet(// no template
        )]
        public string LineCommentEmpty() => "";
        [HttpGet(/* explanation */ Name = "/not-a-template")]
        public string CommentedNamed() => "";
        [HttpGet]
        [Route("elsewhere")]
        [return: System.Diagnostics.CodeAnalysis.NotNull]
        public string SeparateRoute() => "";
        [HttpGet]
        [HttpPost]
        [Route("shared")]
        public string SharedRoute() => "";
        [HttpGet]
        [Route("first")]
        [Route("second")]
        public string CompetingRoutes() => "";
"#;

const ALTERNATIVE_CONTROLLER: &str = r#"
namespace Additional {
    [Route(Name = "/named-only")]
    public class NamedRouteController : ControllerBase {
        [HttpGet("/independent")]
        public string AbsoluteOnly() => "";
    }

    [Route("")]
    public class RootRouteController : ControllerBase {
        [HttpGet("")]
        public string Root() => "";
    }

    [Route("first")]
    [Route("second")]
    public class RouteAlternatives : ControllerBase {
        [HttpGet]
        public string MultiplePrefixes() => "";
        [HttpGet("/override")]
        public string AbsoluteWithMultiplePrefixes() => "";
    }
}
"#;

#[test]
fn semantic_http_aspnet_artifact_retains_exact_action_and_positional_template() {
    let workspace = tempfile::tempdir().unwrap();
    let expanded = ORDERS_SOURCE.replacen(
        "        [HttpGet(Name",
        &format!("{ADDITIONAL_ACTIONS}        [HttpGet(Name"),
        1,
    );
    let mut expanded = expanded.replacen("[Route(\"~/api\")]", "[type: Route(\"~/api\")]", 1);
    expanded.push_str(ALTERNATIVE_CONTROLLER);
    let source = expanded.as_str();
    let artifact = compile_orders_source(workspace.path(), source);
    let classes = resolve_compilation_units(
        std::slice::from_ref(artifact.csharp_resolution_unit().unwrap()),
        crate::dotnet_meta::semantic::known_csharp_type_identities(),
    );
    crate::work_observations_af_perf_002::reset();
    let facts = artifact.csharp_http_endpoint_facts(&classes);
    let work = crate::work_observations_af_perf_002::snapshot();
    assert_eq!(
        work.csharp_aspnet_route_fallback_scans,
        8,
        "scan sibling routes once per method and only for selected argumentless HTTP attributes"
    );
    assert_eq!(
        work.csharp_aspnet_class_prefix_checks,
        3,
        "qualify one prefix per class only when a selected relative endpoint needs it"
    );
    assert_eq!(facts.len(), 26);
    for (action, verb) in [
        ("Read", "Get"),
        ("Write", "Post"),
        ("Archive", "Put"),
        ("Delete", "Delete"),
        ("Patch", "Patch"),
        ("Head", "Head"),
        ("Options", "Options"),
    ] {
        let fact = facts
            .iter()
            .find(|fact| fact.action.name == action)
            .unwrap();
        assert_eq!(fact.method.as_str(), verb.to_ascii_uppercase());
        assert_eq!(
            fact.attribute_identity,
            format!("Microsoft.AspNetCore.Mvc.Http{verb}Attribute")
        );
    }
    for (name, without_arguments) in [
        ("Named", false),
        ("Omitted", true),
        ("Empty", true),
        ("Compound", false),
        ("CommentedEmpty", true),
        ("LineCommentEmpty", true),
        ("CommentedNamed", false),
    ] {
        let method = classes
            .iter()
            .flat_map(|class| &class.methods)
            .find(|method| method.name == name)
            .unwrap();
        assert_eq!(method.attributes[0].without_arguments, without_arguments);
    }
    assert!(facts.iter().all(|fact| fact.action.name != "Extended"));
    assert!(facts.iter().all(|fact| fact.action.name != "NestedMethod"));
    let action_edges = artifact
        .project_csharp_generation_semantics(artifact.csharp_declarations().unwrap(), &classes)
        .unwrap();
    assert!(action_edges.iter().any(|edge| {
        edge.relation == SemanticRelation::HasRoute && edge.object.name == "~/api"
    }));
    assert!(action_edges.iter().all(|edge| {
        edge.relation != SemanticRelation::HasRoute
            || !matches!(edge.object.name.as_str(), "/named-only" | "/nested-only")
    }));
    let actions: std::collections::BTreeSet<_> = action_edges
        .iter()
        .filter(|edge| edge.relation == SemanticRelation::ControllerAction)
        .map(|edge| {
            (
                edge.subject.name.as_str(),
                edge.object.file.as_deref(),
                edge.object.name.as_str(),
            )
        })
        .collect();
    let endpoint_actions: std::collections::BTreeSet<_> = facts
        .iter()
        .map(|fact| {
            let mut owners = classes.iter().filter(|class| {
                class.methods.iter().any(|method| {
                    Some(method.file.as_str()) == fact.action.source.to_str()
                        && method.span.start_byte == fact.action.start
                        && method.span.end_byte == fact.action.end
                })
            });
            let owner = owners
                .next()
                .expect("endpoint must have an exact native controller");
            assert!(
                owners.next().is_none(),
                "endpoint must have a unique controller"
            );
            (
                owner.owner.as_str(),
                fact.action.source.to_str(),
                fact.action.name.as_str(),
            )
        })
        .collect();
    assert_eq!(actions, endpoint_actions);

    let read = facts
        .iter()
        .find(|fact| fact.action.name == "Read")
        .unwrap();
    let selected_spans = std::collections::BTreeSet::from([(read.action.start, read.action.end)]);
    let project = |spans| {
        artifact
            .project_csharp_generation_with_actions(
                artifact.csharp_declarations().unwrap(),
                &classes,
                Fidelity::High,
                Some(spans),
            )
            .unwrap()
    };
    let selected_edges = project(&selected_spans);
    let selected_actions: Vec<_> = selected_edges
        .iter()
        .filter(|edge| edge.relation == SemanticRelation::ControllerAction)
        .collect();
    let [selected_action] = selected_actions.as_slice() else {
        panic!("expected one ordinary edge for the selected method occurrence");
    };
    assert_eq!(selected_action.object.name, "Read");
    assert!(actions.contains(&(
        selected_action.subject.name.as_str(),
        selected_action.object.file.as_deref(),
        selected_action.object.name.as_str(),
    )));
    assert!(selected_edges.iter().any(|edge| {
        edge.relation == SemanticRelation::HasRoute && edge.object.name == "~/api"
    }));
    assert!(
        project(&std::collections::BTreeSet::new())
            .iter()
            .all(|edge| edge.relation != SemanticRelation::ControllerAction)
    );

    let selected = super::project_with_verbs(
        &classes,
        artifact.canonical_owner(),
        artifact.source_hash(),
        source,
        |_, _, attribute| (attribute.span == read.attribute).then_some(super::Method::Post),
    );
    let [selected] = selected.as_slice() else {
        panic!("expected only the selected native occurrence");
    };
    assert_eq!(selected.action, read.action);
    assert_eq!(selected.attribute_identity, read.attribute_identity);
    assert_eq!(selected.template, read.template);
    assert_eq!(selected.method, super::Method::Post);

    // Exercise the native identity input boundary with an identity the
    // embedded verb table does not supply.
    let extended = "Microsoft.AspNetCore.Mvc.HttpExtendedAttribute";
    let mut external = crate::dotnet_meta::semantic::known_csharp_type_identities().to_vec();
    external.push(crate::ir::csharp_resolution::CSharpTypeIdentity::known_external(extended));
    let extended_classes = resolve_compilation_units(
        std::slice::from_ref(artifact.csharp_resolution_unit().unwrap()),
        &external,
    );
    let extended_facts = super::project_with_verbs(
        &extended_classes,
        artifact.canonical_owner(),
        artifact.source_hash(),
        source,
        |_, identity, _| (identity == extended).then_some(super::Method::Patch),
    );
    let [extended_fact] = extended_facts.as_slice() else {
        panic!("expected the newly supplied identity to reach endpoint projection");
    };
    assert_eq!(extended_fact.action.name, "Extended");
    assert_eq!(extended_fact.attribute_identity, extended);
    assert_eq!(extended_fact.method, super::Method::Patch);
    assert_eq!(extended_fact.template.as_deref(), Some("/extended"));

    for (name, method, template, written, prefix, arity) in [
        (
            "Read",
            "GET",
            Some("/orders/{id}"),
            Some("/orders/{id}"),
            None,
            Some(2),
        ),
        (
            "Write",
            "POST",
            Some("/orders"),
            Some("~/orders"),
            None,
            Some(1),
        ),
        (
            "Archive",
            "PUT",
            Some("/archive/{id:int}"),
            Some("/archive/{id:int}"),
            None,
            None,
        ),
        (
            "Relative",
            "GET",
            Some("/api/relative/{id}"),
            Some("relative/{id}"),
            Some("~/api"),
            Some(3),
        ),
        ("Named", "GET", None, None, None, None),
        (
            "ExplicitMethod",
            "GET",
            Some("/explicit"),
            Some("/explicit"),
            None,
            Some(1),
        ),
        ("Omitted", "GET", Some("/api"), None, Some("~/api"), Some(1)),
        ("Empty", "GET", Some("/api"), None, Some("~/api"), Some(1)),
        (
            "EmptyTemplate",
            "GET",
            Some("/api"),
            Some(""),
            Some("~/api"),
            Some(1),
        ),
        (
            "CommentedEmpty",
            "GET",
            Some("/api"),
            None,
            Some("~/api"),
            Some(1),
        ),
        (
            "LineCommentEmpty",
            "GET",
            Some("/api"),
            None,
            Some("~/api"),
            Some(1),
        ),
        ("CommentedNamed", "GET", None, None, None, None),
        (
            "SeparateRoute",
            "GET",
            Some("/api/elsewhere"),
            Some("elsewhere"),
            Some("~/api"),
            Some(2),
        ),
        ("CompetingRoutes", "GET", None, None, None, None),
        (
            "SharedRoute",
            "GET",
            Some("/api/shared"),
            Some("shared"),
            Some("~/api"),
            Some(2),
        ),
        (
            "SharedRoute",
            "POST",
            Some("/api/shared"),
            Some("shared"),
            Some("~/api"),
            Some(2),
        ),
        ("Compound", "GET", None, None, None, None),
        ("Escaped", "GET", None, None, None, None),
        ("Root", "GET", Some("/"), Some(""), Some(""), Some(0)),
        ("MultiplePrefixes", "GET", None, None, None, None),
        (
            "AbsoluteOnly",
            "GET",
            Some("/independent"),
            Some("/independent"),
            None,
            Some(1),
        ),
        (
            "AbsoluteWithMultiplePrefixes",
            "GET",
            Some("/override"),
            Some("/override"),
            None,
            Some(1),
        ),
    ] {
        let fact = facts
            .iter()
            .find(|fact| fact.action.name == name && fact.method.as_str() == method)
            .unwrap();
        assert_eq!(fact.action.source_hash, artifact.source_hash());
        assert_eq!(fact.method.as_str(), method);
        assert_eq!(fact.template.as_deref(), template);
        assert_eq!(fact.shape().arity(), arity);
        assert_eq!(
            fact.literal.map(|(start, end)| &source[start..end]),
            written
        );
        assert_eq!(
            fact.prefix_literal.map(|(start, end)| &source[start..end]),
            prefix
        );
        assert!(source[fact.action.start..fact.action.end].contains(name));
    }

    #[cfg(feature = "angular")]
    {
        let retained = super::retain_occurrences(
            &crate::dotnet_meta::semantic::RoleDecisions::new(&classes),
            artifact.canonical_owner(),
            artifact.source_hash(),
            source,
        );
        let embedded: Vec<_> = retained
            .iter()
            .filter_map(super::RetainedEndpoint::embedded)
            .collect();
        assert_eq!(embedded.len(), facts.len());
        for (retained, fact) in embedded.into_iter().zip(facts) {
            assert_eq!(retained, &fact.into_owned());
        }
    }
}
