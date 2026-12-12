use super::*;
use crate::semantic_intelligence::catalog::http_domain_fixture;

#[test]
fn semantic_catalog_http_endpoint_requires_its_own_proof_and_domain_revision() {
    use crate::layers::meta::http::Method;
    use crate::semantic_intelligence::{
        Refusal,
        catalog::{Endpoint, Output},
    };

    let output = Output::HttpEndpoint { domain_revision: 4 };
    let mut package = builtin_roles(
        "example",
        "@scope/server",
        "example:endpoint",
        &[("NativeVerb", "GET")],
    );
    package.descriptors[0].output = output;
    let compile = |package| {
        Plan::compile(
            [package, http_domain_fixture(4)],
            limit(1),
            limit(1),
            Method::from_token,
        )
    };
    assert!(matches!(
        Plan::compile([package.clone()], limit(1), limit(1), Method::from_token),
        Err(CompileError::InvalidDescriptor)
    ));
    let plan = compile(package.clone()).unwrap();
    #[cfg(feature = "csharp")]
    assert_eq!(
        plan.http_endpoint_slots("NativeVerb").collect::<Vec<_>>(),
        [("@scope/server", "example:endpoint", output)],
    );
    let resolve = |output, evidence| {
        plan.resolve(
            "@scope/server",
            "NativeVerb",
            "example:endpoint",
            output,
            |_| evidence,
        )
        .map(|resolved| *resolved.into_parts().0)
    };
    assert_eq!(
        resolve(output, Evidence::Unknown),
        Err(Refusal::MissingProof)
    );
    assert_eq!(
        resolve(output, Evidence::Disproved),
        Err(Refusal::DifferentIdentity)
    );
    assert_eq!(resolve(output, Evidence::Proved), Ok(Method::Get));
    assert_eq!(
        resolve(
            Output::HttpEndpoint { domain_revision: 5 },
            Evidence::Proved
        ),
        Err(Refusal::MissingProof),
    );
    package.rules[0].claim = "get".into();
    // The HTTP descriptor itself rejects bad method tokens even when a generic
    // compatibility caller accepts arbitrary claim text.
    assert!(matches!(
        Plan::compile(
            [package.clone(), http_domain_fixture(4)],
            limit(1),
            limit(1),
            decode_claim
        ),
        Err(CompileError::InvalidRule)
    ));
    package.rules[0].claim = "GET".into();
    package.descriptors[0].subject = Endpoint::Invocation;
    assert!(matches!(
        compile(package),
        Err(CompileError::InvalidDescriptor)
    ));
}

#[cfg(feature = "angular")]
#[test]
fn semantic_catalog_http_recipe_slots_change_across_sqlite_activations() {
    use crate::angular_meta::rx::{capture_http_fixture_requests, compile_http_fixture};
    use crate::ir::invocation_evidence::ArgumentQualifier;
    use crate::layers::meta::http::{Method, RequestRecipe, decode_request_recipe};

    use crate::semantic_intelligence::catalog::{Endpoint, Output, model::HttpRelationship};
    let output = Output::HttpConsumerToEndpoint(HttpRelationship {
        domain_revision: 1,
        destination: Endpoint::Declaration,
    });

    let release = |revision, version, recipe| {
        let (pin, bytes) = fixture(revision, version, recipe);
        let mut package: Package = serde_json::from_slice(&bytes).unwrap();
        package.descriptors[0].output = output;
        package.descriptors[0].subject = Endpoint::Invocation;
        package.descriptors[0].name = "example:http-consumer".into();
        package.rules[0].descriptor = "example:http-consumer".into();
        package.rules[0].native_package = "@angular/common".into();
        package.rules[0].export = "HttpClient.request".into();
        if revision == 1 {
            let mut removed = package.rules[0].clone();
            removed.id = "get".into();
            removed.export = "HttpClient.get".into();
            removed.claim = r#"{"method":"GET","path_argument":0}"#.into();
            package.rules.push(removed);
        } else if revision == 2 {
            let mut alias = package.rules[0].clone();
            alias.id = "sendRequest".into();
            alias.export = "HttpClient.sendRequest".into();
            package.rules.push(alias);
        }
        (pin, serde_json::to_vec(&package).unwrap())
    };
    let (original, original_bytes) = release(1, "20.0.0", r#"{"method":0,"path_argument":1}"#);
    let (revised, revised_bytes) = release(2, "21.0.0", r#"{"method":1,"path_argument":0}"#);
    let (invalid, invalid_bytes) = release(3, "21.0.0", r#"{"method":1,"path_argument":1}"#);
    let domain_package = http_domain_fixture(1);
    let domain = Revision {
        namespace: domain_package.namespace.clone(),
        revision: domain_package.revision,
    };
    let domain_bytes = serde_json::to_vec(&domain_package).unwrap();
    let trust = Trust {
        approved: BTreeMap::from([
            (original.clone(), Sha256::digest(&original_bytes).into()),
            (revised.clone(), Sha256::digest(&revised_bytes).into()),
            (invalid.clone(), Sha256::digest(&invalid_bytes).into()),
            (domain.clone(), Sha256::digest(&domain_bytes).into()),
        ]),
        revoked: BTreeSet::new(),
        delegated_packages: BTreeMap::new(),
    };
    let limits = Limits {
        packages: limit(2),
        package_bytes: limit(16_384),
        candidates: limit(1),
        expression: limit(2),
    };
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&mut db).unwrap();
    for bytes in [
        &original_bytes,
        &revised_bytes,
        &invalid_bytes,
        &domain_bytes,
    ] {
        install(&mut db, bytes, &trust, limits).unwrap();
    }
    let first = activate(
        &mut db,
        None,
        &[original, domain.clone()],
        &trust,
        limits,
        decode_request_recipe,
    )
    .unwrap();
    let second = activate(
        &mut db,
        Some(first.epoch),
        &[revised, domain.clone()],
        &trust,
        limits,
        decode_request_recipe,
    )
    .unwrap();
    assert!(matches!(
        activate(
            &mut db,
            Some(second.epoch),
            &second.revisions[..1],
            &trust,
            limits,
            decode_request_recipe,
        ),
        Err(Error::Compile(CompileError::InvalidDescriptor))
    ));
    assert!(
        activate(
            &mut db,
            Some(second.epoch),
            &[invalid, domain],
            &trust,
            limits,
            decode_request_recipe
        )
        .is_err()
    );
    let restored = load(&mut db, &trust, limits, decode_request_recipe).unwrap();
    assert_eq!(restored.epoch, second.epoch);
    let runtime = load(&mut db, &trust, limits, |claim| Some(claim.to_owned())).unwrap();
    assert_eq!(
        runtime
            .plan
            .http_slots("@angular/common", "HttpClient.request")
            .collect::<Vec<_>>(),
        [("example:http-consumer", output)],
    );
    assert!(
        runtime
            .plan
            .http_slots("@angular/common", "HttpClient.get")
            .next()
            .is_none()
    );
    assert_eq!(
        runtime
            .plan
            .http_slots("@angular/common", "HttpClient.sendRequest")
            .count(),
        1
    );
    assert!(
        runtime
            .plan
            .http_recipe(r#"{"method":1,"path_argument":0}"#)
            .is_some()
    );
    let no_evidence = |_: &Atom| panic!("incompatible descriptor must refuse before native lookup");
    assert_eq!(
        restored
            .plan
            .classify(
                "@angular/common",
                "HttpClient.request",
                "example:http-consumer",
                no_evidence
            )
            .err(),
        Some(crate::semantic_intelligence::Refusal::MissingProof),
    );
    assert_eq!(
        restored
            .plan
            .resolve(
                "@angular/common",
                "HttpClient.request",
                "example:http-consumer",
                Output::HttpConsumerToEndpoint(HttpRelationship {
                    domain_revision: 2,
                    destination: Endpoint::Declaration
                }),
                no_evidence,
            )
            .err(),
        Some(crate::semantic_intelligence::Refusal::MissingProof),
    );

    let project =
        |plan: &Plan<RequestRecipe>,
         artifact: &crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact,
         source: &str| {
            let facts = capture_http_fixture_requests(artifact, source);
            let evidence = artifact.invocation_evidence().unwrap();
            let view = evidence.view(evidence.source_id(), source).unwrap();
            facts
                .iter()
                .map(|fact| {
                    let resolved = plan
                        .resolve(
                            "@angular/common",
                            &format!("{}.{}", fact.client_type.name, fact.member),
                            "example:http-consumer",
                            output,
                            |atom| match atom {
                                Atom::PackageExport => Evidence::Proved,
                                Atom::ExactVersion(required)
                                    if required == &fact.framework_version =>
                                {
                                    Evidence::Proved
                                }
                                Atom::ExactVersion(_) => Evidence::Disproved,
                                Atom::WrittenBoolean { .. } => Evidence::Unknown,
                            },
                        )
                        .ok()?;
                    assert_eq!(fact.invocation.source_hash, evidence.source_hash());
                    let occurrence = crate::semantic_intelligence::select_unique(
                        view.occurrences().iter().filter(|call| {
                            (call.span().start_byte(), call.span().end_byte())
                                == (fact.invocation.start, fact.invocation.end)
                        }),
                    )
                    .unwrap();
                    let (method, path) = resolved.into_parts().0.project(
                        occurrence.arguments(),
                        |argument| argument.qualifier() == &ArgumentQualifier::Spread,
                        |argument| {
                            Method::from_token(
                                &crate::semantic_intelligence::typescript::written_string(
                                    source,
                                    argument.span(),
                                )?,
                            )
                        },
                    );
                    Some((
                        method,
                        path.and_then(|argument| {
                            crate::semantic_intelligence::typescript::written_string(
                                source,
                                argument.span(),
                            )
                        }),
                    ))
                })
                .collect::<Vec<_>>()
        };
    let imports = "import {HttpClient} from '@angular/common/http';";
    let legacy = format!(
        "{imports} class Client {{ constructor(private http: HttpClient) {{}} send() {{ return this.http.request('POST', '/orders'); }} removed() {{ return this.http.get('/legacy'); }} }}"
    );
    let modern = format!(
        "{imports} class Client {{ constructor(private http: HttpClient) {{}} send() {{ return this.http.request('/orders', 'POST'); }} partial() {{ return this.http.request('/orders', ...args); }} added() {{ return this.http.sendRequest('/orders', 'POST'); }} removed() {{ return this.http.get('/legacy'); }} }}"
    );
    let workspace = tempfile::tempdir().unwrap();
    let old_artifact = compile_http_fixture(&workspace.path().join("old"), "20.0.0", &legacy);
    let new_artifact = compile_http_fixture(&workspace.path().join("new"), "21.0.0", &modern);
    let expected = Some((Some(Method::Post), Some("/orders".to_owned())));
    assert_eq!(
        project(&first.plan, &old_artifact, &legacy),
        [
            expected.clone(),
            Some((Some(Method::Get), Some("/legacy".into())))
        ]
    );
    assert_eq!(
        project(&restored.plan, &new_artifact, &modern),
        [
            expected.clone(),
            Some((None, Some("/orders".into()))),
            expected,
            None,
        ]
    );
    assert_eq!(
        project(&restored.plan, &old_artifact, &legacy),
        [None, None]
    );
    assert_eq!(
        project(&first.plan, &new_artifact, &modern),
        [None, None, None, None]
    );
}
