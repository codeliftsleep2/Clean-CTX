use crate::{
    compression::Fidelity,
    ir::csharp_resolution::resolve_compilation_units,
    mcp::semantic_compilation::compile::{CompilationRequest, compile_source_artifact},
};

pub(crate) fn compile_orders(
    root: &std::path::Path,
) -> crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact {
    let path = root.join("Orders.cs");
    let file = path.to_str().unwrap();
    let source = ORDERS_SOURCE;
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
#[test]
fn semantic_http_aspnet_artifact_retains_exact_action_and_positional_template() {
    let workspace = tempfile::tempdir().unwrap();
    let artifact = compile_orders(workspace.path());
    let source = ORDERS_SOURCE;
    let classes = resolve_compilation_units(
        std::slice::from_ref(artifact.csharp_resolution_unit().unwrap()),
        &crate::dotnet_meta::semantic::known_csharp_type_identities(),
    );
    let facts = artifact.csharp_http_endpoint_facts(&classes);
    assert_eq!(facts.len(), 7);
    for (fact, (name, method, template, written, prefix, arity)) in facts.iter().zip([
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
        ("Compound", "GET", None, None, None, None),
        ("Escaped", "GET", None, None, None, None),
    ]) {
        assert_eq!(fact.action.name, name);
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
}
