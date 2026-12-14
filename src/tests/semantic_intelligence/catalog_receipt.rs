use super::*;
use crate::semantic_intelligence::catalog::builtin_roles;
use std::num::NonZeroUsize;

#[test]
fn semantic_catalog_receipt_reproves_claim_after_compatible_activation_only() {
    let package = "@scope/runtime";
    let export = "Decorate";
    let slot = "roles:role";
    let output = Output::Classification;
    let original = builtin_roles(
        "roles",
        package,
        slot,
        &[(export, "service"), ("Other", "service")],
    );
    let unrelated = builtin_roles("extra", package, "extra:role", &[("Extra", "other")]);
    let compile = |packages| {
        Plan::compile(
            packages,
            NonZeroUsize::new(4).unwrap(),
            NonZeroUsize::new(4).unwrap(),
            |claim| Some(claim.to_owned()),
        )
        .unwrap()
    };
    let before = compile(vec![original.clone()]);
    let mut reordered = original.clone();
    reordered.rules.reverse();
    assert_eq!(
        before.classification_revision(slot),
        compile(vec![reordered]).classification_revision(slot),
    );
    let mut different_content = original.clone();
    different_content.rules[0].claim = "different".into();
    assert_ne!(
        before.classification_revision(slot),
        compile(vec![different_content]).classification_revision(slot),
    );
    let native = |_: &Atom| Evidence::Proved;
    let resolved = before
        .resolve(package, export, slot, output, native)
        .unwrap();
    let receipt = CatalogClaimReceipt::capture(package, export, slot, output, &resolved);
    let restored: CatalogClaimReceipt =
        serde_json::from_slice(&serde_json::to_vec(&receipt).unwrap()).unwrap();
    assert_eq!(restored, receipt);
    let compatible = compile(vec![original.clone(), unrelated.clone()]);
    assert_eq!(
        compatible.classification_revision(slot),
        before.classification_revision(slot)
    );
    #[cfg(feature = "csharp")]
    {
        let current = compatible
            .resolve(package, export, slot, output, native)
            .unwrap();
        assert!(restored.reproved_by(&CatalogClaimReceipt::capture(
            package, export, slot, output, &current
        )));
    }
    assert_eq!(restored.revalidate(&compatible, native), Ok(()));
    assert_eq!(
        restored.revalidate(&compatible, |_| Evidence::Unknown),
        Err(Refusal::MissingProof)
    );
    let retired = compile(vec![unrelated]);
    assert_eq!(
        restored.revalidate(&retired, native),
        Err(Refusal::MissingProof)
    );
    #[cfg(all(feature = "angular", feature = "csharp"))]
    {
        use crate::semantic_intelligence::catalog::store::{Revision, Snapshot};
        use std::sync::Arc;

        let mut successor = original.clone();
        successor.revision += 1;
        successor.rules.clear();
        let successor_revision = Revision {
            namespace: successor.namespace.clone(),
            revision: successor.revision,
        };
        let mut active = Snapshot {
            epoch: 2,
            revisions: vec![successor_revision],
            plan: Arc::new(compile(vec![successor])),
        };
        assert!(restored.removed_by(&active));
        active.revisions.clear();
        assert!(!restored.removed_by(&active));
        let mut still_present = original.clone();
        still_present.revision += 1;
        active.revisions.push(Revision {
            namespace: still_present.namespace.clone(),
            revision: still_present.revision,
        });
        active.plan = Arc::new(compile(vec![still_present]));
        assert!(!restored.removed_by(&active));
        let mut changed_output = original.clone();
        changed_output.revision += 1;
        changed_output.descriptors[0].output = Output::HttpEndpoint { domain_revision: 1 };
        for rule in &mut changed_output.rules {
            rule.claim = "GET".into();
        }
        active.plan = Arc::new(compile(vec![
            changed_output,
            super::super::http_domain_fixture(1),
        ]));
        assert!(restored.removed_by(&active));
    }
    let mut changed = original;
    changed.revision += 1;
    let changed = compile(vec![changed]);
    assert_ne!(
        changed.classification_revision(slot),
        before.classification_revision(slot)
    );
    assert_eq!(
        changed.classification_revision(slot).unwrap().digest,
        before.classification_revision(slot).unwrap().digest,
    );
    #[cfg(feature = "csharp")]
    {
        let current = changed
            .resolve(package, export, slot, output, native)
            .unwrap();
        assert!(!restored.reproved_by(&CatalogClaimReceipt::capture(
            package, export, slot, output, &current
        )));
    }
    assert_eq!(
        restored.revalidate(&changed, native),
        Err(Refusal::MissingProof)
    );
}
