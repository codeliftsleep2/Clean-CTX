//! Immutable catalog provenance for a projected claim.
#[cfg(test)]
use super::{Atom, Evidence, Plan};
use super::{Origin, Output, Resolved};
#[cfg(test)]
use crate::semantic_intelligence::Refusal;

#[cfg(test)]
#[path = "../../tests/semantic_intelligence/catalog_receipt.rs"]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CatalogClaimReceipt {
    package: String,
    export: String,
    slot: String,
    output: Output,
    claim: String,
    origins: Vec<Origin>,
}

impl CatalogClaimReceipt {
    pub(super) fn capture(
        package: &str,
        export: &str,
        slot: &str,
        output: Output,
        resolved: &Resolved<'_, String>,
    ) -> Self {
        let mut origins: Vec<_> = std::iter::once(&resolved.primary.origin)
            .chain(resolved.equivalent_origins.iter().copied())
            .cloned()
            .collect();
        origins.sort_unstable();
        Self {
            package: package.into(),
            export: export.into(),
            slot: slot.into(),
            output,
            claim: resolved.primary.claim.clone(),
            origins,
        }
    }

    #[cfg(feature = "csharp")]
    pub(super) fn slot(&self) -> &str {
        &self.slot
    }

    #[cfg(feature = "csharp")]
    pub(super) fn origins(&self) -> &[Origin] {
        &self.origins
    }

    /// Identify removal of this exact dispatch slot by an admitted successor.
    /// An unavailable native witness or a missing namespace cannot prove removal.
    #[cfg(all(feature = "angular", feature = "csharp"))]
    pub(super) fn removed_by(&self, current: &super::store::Snapshot<String>) -> bool {
        !self.origins.is_empty()
            && self.origins.iter().all(|origin| {
                current.revisions.iter().any(|revision| {
                    revision.namespace == origin.namespace && revision.revision > origin.revision
                })
            })
            && (current.plan.outputs.get(&self.slot) != Some(&self.output)
                || !current
                    .plan
                    .contains_slot(&self.package, &self.export, &self.slot))
    }

    #[cfg(feature = "csharp")]
    pub(super) fn reproved_by(&self, current: &Self) -> bool {
        self.package == current.package
            && self.export == current.export
            && self.slot == current.slot
            && self.output == current.output
            && self.claim == current.claim
            && !self.origins.is_empty()
            && self
                .origins
                .iter()
                .all(|origin| current.origins.binary_search(origin).is_ok())
    }

    /// Reconcile the claim with an independently admitted current plan.
    /// The caller supplies current native proof, never facts from this receipt.
    #[cfg(test)]
    pub(super) fn revalidate(
        &self,
        plan: &Plan<String>,
        native: impl FnMut(&Atom) -> Evidence,
    ) -> Result<(), Refusal> {
        let resolved =
            plan.resolve(&self.package, &self.export, &self.slot, self.output, native)?;
        let (claim, origins) = resolved.into_parts();
        let origins: std::collections::BTreeSet<_> = origins.collect();
        if claim != &self.claim
            || self.origins.is_empty()
            || !self.origins.iter().all(|origin| origins.contains(origin))
        {
            return Err(Refusal::MissingProof);
        }
        Ok(())
    }
}
