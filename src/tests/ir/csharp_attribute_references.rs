use super::*;
use crate::ir::csharp_resolution::CSharpSourceSpan;
use serde_json::json;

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
    let receipts = AttributeReferences::decode(&log(vec![row.clone()])).unwrap();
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
