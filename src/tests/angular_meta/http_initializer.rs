use crate::angular_meta::rx::extract_rx_shape;
use crate::compression::Fidelity;

#[test]
fn semantic_http_reference_compiler_refuses_invalid_or_duplicate_mappings() {
    use crate::layers::meta::http::Method;
    use crate::semantic_intelligence::compile_reference;

    let compile = |source: &'static str| {
        compile_reference(source, |(identity, method): (&str, &str)| {
            Some((identity, Method::from_token(method)?))
        })
    };
    assert_eq!(
        compile(r#"[["z","GET"],["a","POST"]]"#),
        Some(vec![("z", Method::Get), ("a", Method::Post)]),
    );
    assert!(compile(r#"[["a","GET"],["a","POST"]]"#).is_none());
    assert!(compile(r#"[["a","get"]]"#).is_none());
    assert!(compile(r#"[[" ","GET"]]"#).is_none());
    assert!(compile("[]").is_none());
}

#[cfg(feature = "angular")]
#[test]
fn semantic_http_positional_selection_keeps_proof_before_spread() {
    use crate::ir::invocation_evidence::{PositionalArguments, exact_positional_argument};

    let arguments = ["POST", "/orders", "...options"];
    let selects = |index| {
        exact_positional_argument(&arguments, index, |argument| argument.starts_with("..."))
            .copied()
    };
    assert_eq!(selects(0), Some("POST"));
    assert_eq!(selects(1), Some("/orders"));
    assert_eq!(selects(2), None);
    assert_eq!(selects(3), None);
    let checked = std::cell::Cell::new(0);
    let mut shared = PositionalArguments::new(&arguments, |argument| {
        checked.set(checked.get() + 1);
        argument.starts_with("...")
    });
    assert_eq!(shared.get(usize::MAX), None);
    assert_eq!(checked.get(), 0);
    assert_eq!(shared.get(1).copied(), Some("/orders"));
    assert_eq!(shared.get(0).copied(), Some("POST"));
    assert_eq!(checked.get(), 2);
    assert_eq!(shared.get(2), None);
    assert_eq!(shared.get(2), None);
    assert_eq!(shared.get(1).copied(), Some("/orders"));
    assert_eq!(checked.get(), 3);
}

#[test]
fn semantic_http_initializer_requires_an_ordinary_nonoptional_call() {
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
const ORDERS_SOURCE: &str = r#"
import { inject as create } from '@angular/core';
import { HttpClient as Client } from '@angular/common/http';
const fakeInject = (token: unknown) => token;
export class Orders {
  constructor(private http: Client) { this.http.get('/constructor'); }
  orders$ = this.http.get('/orders/42');
  posted$ = this.http.request('POST', '/orders');
  encoded$ = this.http.get('/orders/%2F');
  dynamic$ = this.http.get(buildPath());
  optional$ = this.http.get?.('/orders/42');
  private readonly injected = create(Client);
  private readonly foreign = fakeInject(Client);
  mutable = create(Client);
  run(verb: string, parts: string[]) {
    this.http.get('/orders/43');
    const later = () => this.http.request(verb, '/orders/42');
    this.http.request('POST', ...parts);
    this.injected.get('/orders/44');
    this.foreign.get('/wrong-injector');
    this.mutable.get('/mutable-receiver');
    function unrelated() { this.http.get('/wrong-this'); }
    return later;
  }
  static other() { this.http.get('/static'); }
}
"#;

#[cfg(all(feature = "angular", feature = "csharp"))]
pub(crate) fn capture_orders(root: &std::path::Path) -> Vec<super::RequestFact> {
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter("clean_ctx::semantic_http=trace")
        .with_writer(std::io::sink)
        .finish();
    let artifact = tracing::subscriber::with_default(subscriber, || {
        compile_orders(root, "20.1.2", ORDERS_SOURCE)
    });
    assert!(!artifact.http_requests().is_empty());
    artifact.http_requests().to_vec()
}

#[cfg(feature = "angular")]
pub(crate) fn compile_orders(
    root: &std::path::Path,
    version: &str,
    source: &str,
) -> crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact {
    use crate::mcp::semantic_compilation::compile::{CompilationRequest, compile_source_artifact};

    crate::tests::angular_authority_fixture::install(root);
    let core = root.join("node_modules/@angular/core/index.d.ts");
    let mut exports = std::fs::read_to_string(&core).unwrap();
    exports.push_str("\nexport declare function inject<T>(token: new (...args: any[]) => T): T;\n");
    std::fs::write(core, exports).unwrap();
    let package = root.join("node_modules/@angular/common");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(
        package.join("package.json"),
        serde_json::json!({"name":"@angular/common","version":version,"exports":{"./http":{"types":"./http.d.ts"}}}).to_string(),
    ).unwrap();
    std::fs::write(package.join("http.d.ts"),
        "export declare class HttpClient { get(path: string): unknown; request(method: string, path: string): unknown; sendRequest(path: string, method: string): unknown; }",
    ).unwrap();
    let file = root.join("orders.ts");
    let owner = file.to_str().unwrap();
    std::fs::write(&file, source).unwrap();
    compile_source_artifact(CompilationRequest {
        file_path: owner,
        source,
        fidelity: Fidelity::High,
        config: &crate::tests::test_config(),
        authorized_roots: &[root.into()],
        typescript_project: None,
        focus: None,
        skip_set: None,
        path_alias: owner,
        previous_version: 0,
        canonical_owner: owner,
        csharp_authority: None,
    })
    .unwrap()
}

#[cfg(feature = "angular")]
pub(crate) fn capture_requests(
    artifact: &crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact,
    source: &str,
) -> Vec<super::RequestFact> {
    let native = artifact.typescript_authority();
    let invocations = artifact.invocation_evidence().unwrap();
    let view = invocations.view(invocations.source_id(), source).unwrap();
    let mut requests = Vec::new();
    // Method calls can emit HTTP facts without producing an RxJS marker shape.
    let _ = crate::angular_meta::rx::extract_rx_shape_with_evidence(
        source,
        &crate::meta_util::LexicalRegions::new(source),
        &view,
        None,
        None,
        false,
        Some(native),
        |fact| requests.push(fact),
    );
    requests
}

#[cfg(feature = "angular")]
#[test]
fn semantic_http_angular_artifact_uses_native_package_and_exact_written_path() {
    let workspace = tempfile::tempdir().unwrap();
    let artifact = compile_orders(workspace.path(), "20.1.2", ORDERS_SOURCE);
    let requests = capture_requests(&artifact, ORDERS_SOURCE);
    let revision = crate::cache::content_hash(ORDERS_SOURCE.as_bytes());
    assert_eq!(requests.len(), 9);
    let manifest = &requests[0].package_manifest;
    for (fact, (method, path, conditional)) in requests.iter().zip([
        (Some("GET"), Some("/orders/42"), false),
        (Some("POST"), Some("/orders"), false),
        (Some("GET"), Some("/orders/%2F"), false),
        (Some("GET"), None, false),
        (Some("GET"), Some("/orders/42"), true),
        (Some("GET"), Some("/orders/43"), false),
        (None, Some("/orders/42"), false),
        (Some("POST"), None, false),
        (Some("GET"), Some("/orders/44"), false),
    ]) {
        assert_eq!(fact.client_type.name, "HttpClient");
        assert_eq!(fact.framework_version, "20.1.2");
        assert!(
            fact.package_manifest
                .ends_with("node_modules/@angular/common/package.json")
        );
        assert_eq!(
            fact.package_manifest_hash,
            crate::cache::content_hash(&std::fs::read(&fact.package_manifest).unwrap()),
        );
        assert_eq!(fact.invocation.source_hash, revision);
        assert_eq!(fact.method.map(|method| method.as_str()), method);
        assert_eq!(fact.path.as_ref().map(|path| path.as_str()), path);
        assert_eq!(fact.conditional, conditional);
        let written_receiver =
            &ORDERS_SOURCE[fact.receiver_span.start_byte()..fact.receiver_span.end_byte()];
        assert_eq!(written_receiver, "Client");
        if path == Some("/orders/44") {
            let span = fact.injector_span.unwrap();
            assert_eq!(&ORDERS_SOURCE[span.start_byte()..span.end_byte()], "create");
        } else {
            assert!(fact.injector_span.is_none());
        }
        if let Some(path) = path {
            let span = fact.path_span.unwrap();
            assert_eq!(
                fact.path.as_ref().unwrap().segments().is_some(),
                path != "/orders/%2F"
            );
            assert_eq!(
                &ORDERS_SOURCE[span.start_byte()..span.end_byte()],
                format!("'{path}'")
            );
        }
    }
    let mut manifest_text = std::fs::read_to_string(manifest).unwrap();
    manifest_text.push('\n');
    std::fs::write(manifest, manifest_text).unwrap();
    assert!(capture_requests(&artifact, ORDERS_SOURCE).is_empty());
}
