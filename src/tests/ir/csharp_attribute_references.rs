use super::*;
use crate::ir::csharp_resolution::CSharpSourceSpan;
use serde_json::json;

#[test]
fn issue_192_csharp_base_receipt_requires_compiler_manifest_and_unique_span() {
    use super::base_occurrences::{BaseOccurrence, index};

    let workspace = tempfile::tempdir().unwrap();
    let source = workspace.path().join("Program.cs");
    let assembly = workspace.path().join("System.Runtime.dll");
    std::fs::write(&assembly, b"compiler input").unwrap();
    let hash = crate::cache::content_hash(b"compiler input");
    let compilation: CompilationInputs = serde_json::from_value(json!({
        "assembly":"Program",
        "sources":[{"path":source,"hash":hash}],
        "references":[{"path":assembly,"hash":hash}],
    })).unwrap();
    let row = json!({
        "source":source,"source_hash":hash,"start":10,"end":24,
        "type":"System.IEquatable`1","arity":1,"kind":"Interface",
        "assembly":assembly,"assembly_identity":"System.Runtime","assembly_hash":hash,
    });
    let decode = |row| serde_json::from_value::<BaseOccurrence>(row).unwrap();
    let evaluated = EvaluatedReferences::decode(&serde_json::to_vec(&json!({
        "Properties":{"TargetFramework":"net8.0","RuntimeFrameworkVersion":"8.0.99"},
        "Items":{
            "Compile":[{"FullPath":source}],
            "ReferencePath":[{
                "FullPath":assembly,"FrameworkReferenceName":"Microsoft.NETCore.App",
                "FrameworkReferenceVersion":"8.0.12","NuGetPackageId":"Microsoft.NETCore.App.Ref",
                "NuGetPackageVersion":"8.0.12"
            }]
        }
    })).unwrap()).unwrap();
    let base = decode(row.clone());
    let owner = crate::dictionary::path::canonical_identity_key(source.to_str().unwrap());
    let mut verified = HashMap::new();
    assert!(base.bind(&evaluated, &owner, "stale", &mut verified).is_none());
    assert!(base.bind(&evaluated, "foreign.cs", &hash, &mut verified).is_none());
    assert!(verified.is_empty());
    let reference = base.bind(&evaluated, &owner, &hash, &mut verified).unwrap();
    assert_eq!(reference.target_framework, "net8.0");
    assert!(matches!(reference.reference_owner, ReferenceOwner::FrameworkPack { pack_version, .. }
        if pack_version == "8.0.12"));
    std::fs::write(&assembly, b"changed compiler input").unwrap();
    assert!(base.bind(&evaluated, &owner, &hash, &mut HashMap::new()).is_none());
    let mut independent = row.clone();
    independent["start"] = json!(30);
    independent["end"] = json!(44);
    let rows = index(vec![decode(row.clone()), decode(independent), decode(row.clone())], &compilation);
    assert!(rows[&owner][&(10, 24)].is_none());
    assert!(rows[&owner][&(30, 44)].is_some());
    let mut changed = row.clone();
    changed["assembly_hash"] = json!(crate::cache::content_hash(b"different reference"));
    assert!(index(vec![decode(changed)], &compilation)[&owner][&(10, 24)].is_none());
    let mut changed = row;
    changed["arity"] = json!(0);
    assert!(index(vec![decode(changed)], &compilation)[&owner][&(10, 24)].is_none());
}

#[test]
fn issue_192_csharp_attribute_receipt_requires_exact_occurrence_and_revision() {
    let workspace = tempfile::tempdir().unwrap();
    let source = workspace.path().join("Controller.cs");
    std::fs::write(&source, "class Controller {}").unwrap();
    let owner = crate::dictionary::path::canonical_identity_key(source.to_str().unwrap());
    let assembly = workspace.path().join("Mvc.Core.dll");
    let revision = crate::cache::content_hash(b"class Controller {}");
    let type_name = "Microsoft.AspNetCore.Mvc.HttpGetAttribute";
    let message = json!({
        "source":source,
        "source_hash":revision,
        "start":10,
        "end":15,
        "type":type_name,
        "assembly":assembly,
        "assembly_identity":"Mvc.Core, Version=8.0.0.0, Culture=neutral, PublicKeyToken=null",
        "assembly_hash":crate::cache::content_hash(b"reference bytes"),
    });
    let row = json!({"ruleId":"CCTX0192", "message":{"text":message.to_string()}});
    let log = |results| {
        serde_json::to_vec(&json!({
            "version":"2.1.0",
            "runs":[{"results":results}],
        }))
        .unwrap()
    };
    let invalid_base = json!({"ruleId":"CCTX0194", "message":{"text":"malformed"}});
    let receipts = AttributeReferences::decode(&log(vec![row.clone(), invalid_base])).unwrap();
    assert!(receipts.bases.is_empty());
    let span = CSharpSourceSpan {
        start_byte: 10,
        end_byte: 15,
    };
    assert_eq!(
        receipts
            .get(&owner, &revision, span, type_name)
            .unwrap()
            .assembly,
        assembly
    );
    assert!(
        receipts
            .get(&owner, "superseded", span, type_name)
            .is_none()
    );
    assert!(
        receipts
            .get(&owner, &revision, span, "Decoy.HttpGetAttribute")
            .is_none()
    );
    assert!(
        receipts
            .get(
                &owner,
                &revision,
                CSharpSourceSpan {
                    start_byte: 11,
                    ..span
                },
                type_name
            )
            .is_none()
    );
    let duplicates = AttributeReferences::decode(&log(vec![row.clone(), row])).unwrap();
    assert!(duplicates.get(&owner, &revision, span, type_name).is_none());
    assert!(duplicates.at_occurrence(&owner, &revision, span).is_none());
    assert!(receipts.at_occurrence(&owner, "superseded", span).is_none());
    assert_eq!(
        receipts
            .at_occurrence(&owner, &revision, span)
            .unwrap()
            .type_name(),
        type_name
    );
}
