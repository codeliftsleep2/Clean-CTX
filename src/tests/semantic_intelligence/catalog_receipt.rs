use super::*;
use crate::semantic_intelligence::catalog::builtin_roles;
use std::num::NonZeroUsize;

#[test]
fn semantic_catalog_receipt_reproves_claim_after_compatible_activation_only() {
    let package = "@scope/runtime";
    let export = "Decorate";
    let slot = "roles:role";
    let output = Output::Classification;
    let original = builtin_roles("roles", package, slot, &[(export, "service")]);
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
    let native = |_: &Atom| Evidence::Proved;
    let resolved = before
        .resolve(package, export, slot, output, native)
        .unwrap();
    let receipt = CatalogClaimReceipt::capture(package, export, slot, output, &resolved);
    let restored: CatalogClaimReceipt =
        serde_json::from_slice(&serde_json::to_vec(&receipt).unwrap()).unwrap();
    assert_eq!(restored, receipt);
    let compatible = compile(vec![original.clone(), unrelated.clone()]);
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
    let mut changed = original;
    changed.revision += 1;
    let changed = compile(vec![changed]);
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
