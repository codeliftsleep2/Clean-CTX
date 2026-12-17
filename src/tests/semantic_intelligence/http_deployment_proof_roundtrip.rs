use super::*;

pub(super) fn check_roundtrip(proof: &DeploymentProof, binding: &Binding) {
    #[cfg(not(feature = "java"))]
    let _ = binding;
    #[cfg(not(feature = "java"))]
    let DeploymentProof::Clr(legacy) = proof;
    #[cfg(feature = "java")]
    let DeploymentProof::Clr(legacy) = proof else {
        panic!("the CLR capture must produce the legacy proof");
    };
    assert_eq!(legacy.endpoint_claims.len(), 2);
    let legacy_bytes = serde_json::to_vec(legacy).unwrap();
    assert_eq!(serde_json::to_vec(proof).unwrap(), legacy_bytes);
    let restored: DeploymentProof = serde_json::from_slice(&legacy_bytes).unwrap();
    assert_eq!(&restored, proof);
    #[cfg(feature = "java")]
    {
        let image = crate::layers::meta::semantic::SemanticDependency {
            file_path: "Orders.class".into(),
            source_hash: Some("a".repeat(64)),
        };
        let jvm = DeploymentProof::Jvm(Box::new(JvmDeploymentProof {
            jvm_registration: JvmRegistration {
                declaration: binding.destination.clone(),
                binary_owner: "Orders".into(),
                method_name: "read".into(),
                descriptor: "(I)Ljava/lang/String;".into(),
                method: Method::Get,
                route_template: "/orders/{id}".into(),
                image: image.clone(),
                runtime_configuration: image,
            },
            endpoint_claims: legacy.endpoint_claims.clone(),
            authority_inputs: vec![crate::layers::meta::semantic::SemanticDependency {
                file_path: "runtime-classpath.txt".into(),
                source_hash: Some("c".repeat(64)),
            }],
        }));
        let serialized = serde_json::to_value(&jvm).unwrap();
        let restored: DeploymentProof = serde_json::from_value(serialized.clone()).unwrap();
        assert!(jvm.reproved_by(&restored));
        assert!(!jvm.reproved_by(proof));
        for field in ["image", "runtime_configuration"] {
            let mut stale = serialized.clone();
            stale["jvm_registration"][field]["source_hash"] = serde_json::json!("b".repeat(64));
            let stale = serde_json::from_value(stale).unwrap();
            assert!(!jvm.reproved_by(&stale), "{field} revision changed");
        }
        let mut stale_classpath = serialized.clone();
        stale_classpath["authority_inputs"][0]["source_hash"] = serde_json::json!("d".repeat(64));
        let stale_classpath = serde_json::from_value(stale_classpath).unwrap();
        assert!(!jvm.reproved_by(&stale_classpath));
        let mut ambiguous = serialized;
        ambiguous["registration"] = serde_json::to_value(&legacy.registration).unwrap();
        assert!(serde_json::from_value::<DeploymentProof>(ambiguous).is_err());
    }
}
