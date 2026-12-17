//! Exact selection over adapter-owned receipts.
#[cfg(feature = "typescript")]
pub(crate) mod candidates;
#[cfg(feature = "typescript")]
pub(crate) mod catalog;
mod native;
#[cfg(feature = "typescript")]
pub(crate) mod recognition;
#[cfg(all(feature = "csharp", feature = "dotnet"))]
pub(crate) use native::csharp;
#[cfg(feature = "typescript")]
pub(crate) use native::typescript;
pub(crate) use native::{ExactEvidence, Refusal};

pub(crate) fn select_exact<'a, Identity: PartialEq + ?Sized, Proof: ?Sized>(
    evidence: Result<ExactEvidence<'a, Identity, Proof>, Refusal>,
    selector: &Identity,
) -> Result<&'a Proof, Refusal> {
    let receipt = evidence?;
    if receipt.identity() != selector {
        return Err(Refusal::DifferentIdentity);
    }
    Ok(receipt.proof())
}

/// Consume a receipt when the caller needs any established native result at
/// the selected occurrence rather than an additional identity restriction.
#[cfg(feature = "angular")]
pub(crate) fn established<'a, Identity: ?Sized, Proof: ?Sized>(
    evidence: Result<ExactEvidence<'a, Identity, Proof>, Refusal>,
) -> Result<&'a Proof, Refusal> {
    evidence.map(|receipt| receipt.proof())
}

/// A consumer requiring exactly one occurrence cannot pick a competing record.
#[cfg(feature = "typescript")]
pub(crate) fn select_unique<T>(mut candidates: impl Iterator<Item = T>) -> Result<T, Refusal> {
    let first = candidates.next().ok_or(Refusal::MissingProof)?;
    if candidates.next().is_some() {
        return Err(Refusal::CompetingProof);
    }
    Ok(first)
}

/// Treat repeated records as one result only when their full proof key
/// agrees. Retain the first borrowed record because every key is equivalent.
#[cfg(feature = "typescript")]
pub(crate) fn reconcile_equivalent<T: PartialEq>(
    mut candidates: impl Iterator<Item = T>,
) -> Result<T, Refusal> {
    let first = candidates.next().ok_or(Refusal::MissingProof)?;
    if candidates.any(|candidate| candidate != first) {
        return Err(Refusal::CompetingProof);
    }
    Ok(first)
}

/// Select one required argument and a separately optional argument. A caller
/// with different arity rules can supply its own operation.
#[cfg(feature = "angular")]
pub(crate) fn required_and_optional<T>(
    mut arguments: impl Iterator<Item = T>,
) -> Result<(T, Option<T>), Refusal> {
    let required = arguments.next().ok_or(Refusal::MissingProof)?;
    let optional = arguments.next();
    if arguments.next().is_some() {
        return Err(Refusal::CompetingProof);
    }
    Ok((required, optional))
}

/// A written property occurrence has stricter uniqueness than a declaration
/// proof that can be repeated by equivalent native acquisition paths.
#[cfg(feature = "angular")]
pub(crate) struct WrittenProperty<T> {
    value: Option<T>,
    competing: bool,
}

#[cfg(feature = "angular")]
impl<T> Default for WrittenProperty<T> {
    fn default() -> Self {
        Self {
            value: None,
            competing: false,
        }
    }
}

#[cfg(feature = "angular")]
impl<T> WrittenProperty<T> {
    pub(crate) fn record(&mut self, value: Option<T>) {
        self.competing |= self.value.is_some();
        self.value = value;
    }

    pub(crate) fn qualify(self) -> Option<Result<T, Refusal>> {
        self.value.map(|value| {
            if self.competing {
                Err(Refusal::CompetingProof)
            } else {
                Ok(value)
            }
        })
    }
}

#[cfg(all(test, feature = "angular"))]
#[path = "tests/semantic_intelligence/exact_selection.rs"]
mod tests;

#[cfg(all(
    test,
    any(
        feature = "typescript",
        feature = "csharp",
        feature = "java",
        feature = "rust"
    )
))]
#[path = "tests/semantic_intelligence/native_coverage.rs"]
mod native_coverage;

#[cfg(all(test, feature = "typescript"))]
#[path = "tests/semantic_intelligence/http_composition.rs"]
mod http_composition;
