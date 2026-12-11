use crate::angular_meta::rx::extract_rx_shape;
use crate::compression::Fidelity;

#[test]
fn http_initializer_requires_an_ordinary_nonoptional_call() {
    let source = r#"
import { Observable } from 'rxjs';
import { HttpClient } from '@angular/common/http';
export class Orders {
  constructor(private http: HttpClient) {}
  orders$ = this.http.get('/api/orders');
  posted$ = this.http.request('POST', '/api/orders');
  optional$ = this.http.get?.('/api/orders');
  receiver$ = this.http?.get('/api/orders');
  tagged$ = this.http.get`/api/orders`;
}
"#;
    let shape = extract_rx_shape(source, Fidelity::Medium).unwrap();
    let origins: Vec<_> = shape
        .observables
        .iter()
        .map(|observable| (observable.name.as_str(), observable.source.as_deref()))
        .collect();
    assert_eq!(
        origins,
        [
            ("orders$", Some("http.get('/api/orders')")),
            ("posted$", Some("http.request('POST', '/api/orders')")),
        ]
    );
}

#[cfg(feature = "angular")]
#[test]
fn semantic_http_angular_artifact_uses_native_package_and_exact_written_path() {
    use crate::mcp::semantic_compilation::compile::{CompilationRequest, compile_source_artifact};

    let workspace = tempfile::tempdir().unwrap();
    crate::tests::angular_authority_fixture::install(workspace.path());
    let package = workspace.path().join("node_modules/@angular/common");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(
        package.join("package.json"),
        r#"{"name":"@angular/common","version":"20.1.2","exports":{"./http":{"types":"./http.d.ts"}}}"#,
    ).unwrap();
    std::fs::write(package.join("http.d.ts"),
        "export declare class HttpClient { get(path: string): unknown; request(method: string, path: string): unknown; }",
    ).unwrap();
    let file = workspace.path().join("orders.ts");
    let owner = file.to_str().unwrap();
    let source = r#"
import { HttpClient as Client } from '@angular/common/http';
export class Orders {
  constructor(private http: Client) {}
  orders$ = this.http.get('/orders/42');
  posted$ = this.http.request('POST', '/orders');
  dynamic$ = this.http.get(buildPath());
  optional$ = this.http.get?.('/orders/42');
}
"#;
    std::fs::write(&file, source).unwrap();
    let artifact = compile_source_artifact(CompilationRequest {
        file_path: owner,
        source,
        fidelity: Fidelity::High,
        config: &crate::tests::test_config(),
        authorized_roots: &[workspace.path().into()],
        typescript_project: None,
        focus: None,
        skip_set: None,
        path_alias: owner,
        previous_version: 0,
        canonical_owner: owner,
        csharp_authority: None,
    })
    .unwrap();
    let native = artifact.typescript_authority();
    let invocations = artifact.invocation_evidence().unwrap();
    let view = invocations.view(invocations.source_id(), source).unwrap();
    let mut requests = Vec::new();
    crate::angular_meta::rx::extract_rx_shape_with_evidence(
        source,
        &crate::meta_util::LexicalRegions::new(source),
        &view,
        Some(native),
        |fact| requests.push(fact),
    )
    .unwrap();
    assert_eq!(requests.len(), 2);
    for (fact, (method, path)) in requests
        .iter()
        .zip([("GET", "/orders/42"), ("POST", "/orders")])
    {
        assert_eq!(fact.client_type.name, "HttpClient");
        assert_eq!(fact.framework_version, "20.1.2");
        assert_eq!(fact.invocation.source_hash, artifact.source_hash());
        assert_eq!(fact.method, method);
        assert_eq!(fact.path, path);
        assert_eq!(view.slice(fact.path_span).unwrap(), format!("'{path}'"));
    }
}
