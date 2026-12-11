use crate::{
    compression::Fidelity,
    ir::csharp_resolution::resolve_compilation_units,
    mcp::semantic_compilation::compile::{CompilationRequest, compile_source_artifact},
};

#[test]
fn semantic_http_aspnet_artifact_retains_exact_action_and_positional_template() {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().join("Orders.cs");
    let file = path.to_str().unwrap();
    let source = r#"
using Microsoft.AspNetCore.Mvc;
namespace Api {
    public class Orders : ControllerBase {
        [HttpGet("/orders/{id}")]
        public string Read(int id) => "";
        [HttpPost("/orders")]
        public string Write() => "";
        [HttpGet("relative/{id}")]
        public string Relative(int id) => "";
        [HttpGet(Name = "/named")]
        public string Named() => "";
        [HttpGet("/compound" + "/route")]
        public string Compound() => "";
        [HttpGet("/escaped\u002fpath")]
        public string Escaped() => "";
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
    std::fs::write(&path, source).unwrap();
    let artifact = compile_source_artifact(CompilationRequest {
        file_path: file,
        source,
        fidelity: Fidelity::High,
        config: &crate::tests::test_config(),
        authorized_roots: &[workspace.path().into()],
        typescript_project: None,
        focus: None,
        skip_set: None,
        path_alias: file,
        previous_version: 0,
        canonical_owner: file,
        csharp_authority: None,
    })
    .unwrap();
    let classes = resolve_compilation_units(
        std::slice::from_ref(artifact.csharp_resolution_unit().unwrap()),
        &crate::dotnet_meta::semantic::known_csharp_type_identities(),
    );
    let facts = artifact.csharp_http_endpoint_facts(&classes);
    assert_eq!(facts.len(), 2);
    for (fact, (name, method, template)) in facts.iter().zip([
        ("Read", "GET", "/orders/{id}"),
        ("Write", "POST", "/orders"),
    ]) {
        assert_eq!(fact.action.name, name);
        assert_eq!(fact.action.source_hash, artifact.source_hash());
        assert_eq!(fact.method, method);
        assert_eq!(fact.template, template);
        assert_eq!(&source[fact.literal.0..fact.literal.1], template);
        assert!(source[fact.action.start..fact.action.end].contains(template));
    }
}
