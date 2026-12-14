//! Immutable dispatch over built-in and future admitted rule definitions.
use std::{borrow::Borrow, collections::BTreeMap, num::NonZeroUsize};

use super::{
    Refusal,
    recognition::{Evidence, Recognition},
};

pub(crate) struct Rule<Slot, Claim, Origin, Atom = Origin> {
    pub(crate) slot: Slot,
    pub(crate) claim: Claim,
    pub(crate) origin: Origin,
    pub(crate) recognition: Recognition<Atom>,
}

pub(crate) struct CandidateIndex<Key, Slot, Claim, Origin, Atom = Origin> {
    rules: BoundedBuckets<Key, Rule<Slot, Claim, Origin, Atom>>,
}

/// An operation-local dispatch index with an explicit limit per exact key.
pub(crate) struct BoundedBuckets<Key, Value>(BTreeMap<Key, Option<Vec<Value>>>);

impl<Key: Ord, Value> BoundedBuckets<Key, Value> {
    pub(crate) fn compile(
        values: impl IntoIterator<Item = (Key, Value)>,
        per_key: NonZeroUsize,
    ) -> Result<Self, Refusal> {
        Self::compile_buckets(values, per_key, false)
    }

    #[cfg(all(feature = "angular", feature = "csharp"))]
    pub(crate) fn compile_scoped(
        values: impl IntoIterator<Item = (Key, Value)>,
        per_key: NonZeroUsize,
    ) -> Self {
        Self::compile_buckets(values, per_key, true)
            .expect("a scoped overflow remains local to its partition")
    }

    #[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
    pub(crate) fn empty() -> Self {
        Self(BTreeMap::new())
    }

    #[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
    pub(crate) fn insert_scoped(&mut self, key: Key, value: Value, per_key: NonZeroUsize) {
        self.insert(key, value, per_key, true)
            .expect("a scoped overflow remains local to its partition");
    }

    fn compile_buckets(
        values: impl IntoIterator<Item = (Key, Value)>,
        per_key: NonZeroUsize,
        isolate_overflow: bool,
    ) -> Result<Self, Refusal> {
        let mut buckets = Self(BTreeMap::new());
        for (key, value) in values {
            buckets.insert(key, value, per_key, isolate_overflow)?;
        }
        Ok(buckets)
    }

    fn insert(
        &mut self,
        key: Key,
        value: Value,
        per_key: NonZeroUsize,
        isolate_overflow: bool,
    ) -> Result<(), Refusal> {
        let slot = self.0.entry(key).or_insert_with(|| Some(Vec::new()));
        let Some(bucket) = slot else { return Ok(()) };
        if bucket.len() < per_key.get() {
            bucket.push(value);
        } else if isolate_overflow {
            *slot = None;
        } else {
            return Err(Refusal::CandidateLimit);
        }
        Ok(())
    }

    pub(crate) fn get<Q: Ord + ?Sized>(&self, key: &Q) -> Option<&[Value]>
    where
        Key: Borrow<Q>,
    {
        self.get_scoped(key).ok().flatten()
    }

    pub(crate) fn get_scoped<Q: Ord + ?Sized>(&self, key: &Q) -> Result<Option<&[Value]>, Refusal>
    where
        Key: Borrow<Q>,
    {
        match self.0.get(key) {
            Some(Some(values)) => Ok(Some(values)),
            Some(None) => Err(Refusal::CandidateLimit),
            None => Ok(None),
        }
    }
}

pub(crate) struct EstablishedClaim<'a, Slot, Claim, Origin, Atom> {
    pub(crate) primary: &'a Rule<Slot, Claim, Origin, Atom>,
    pub(crate) equivalent_origins: Vec<&'a Origin>,
}

impl<Key: Ord, Slot: Eq, Claim: Eq, Origin, Atom> CandidateIndex<Key, Slot, Claim, Origin, Atom> {
    pub(crate) fn compile(
        rules: impl IntoIterator<Item = (Key, Rule<Slot, Claim, Origin, Atom>)>,
        candidates_per_key: NonZeroUsize,
    ) -> Result<Self, Refusal> {
        Ok(Self {
            rules: BoundedBuckets::compile(rules, candidates_per_key)?,
        })
    }

    #[cfg(feature = "angular")]
    pub(crate) fn slots<Q: Ord + ?Sized>(&self, key: &Q) -> impl Iterator<Item = &Slot>
    where
        Key: Borrow<Q>,
    {
        self.rules
            .get(key)
            .unwrap_or_default()
            .iter()
            .map(|rule| &rule.slot)
    }

    pub(crate) fn contains_slot<Q: Ord + ?Sized, S: Eq + ?Sized>(&self, key: &Q, slot: &S) -> bool
    where
        Key: Borrow<Q>,
        Slot: Borrow<S>,
    {
        self.rules.get(key).is_some_and(|candidates| {
            candidates
                .iter()
                .any(|candidate| candidate.slot.borrow() == slot)
        })
    }
    /// This is a single-valued projection slot. Other slots reconcile
    /// independently. Unknown applicability cannot establish uniqueness.
    pub(crate) fn resolve_unique<Q: Ord + ?Sized, S: Eq + ?Sized>(
        &self,
        key: &Q,
        slot: &S,
        mut evidence: impl FnMut(&Atom) -> Evidence,
    ) -> Result<EstablishedClaim<'_, Slot, Claim, Origin, Atom>, Refusal>
    where
        Slot: Borrow<S>,
        Key: Borrow<Q>,
    {
        let candidates = self.rules.get(key).ok_or(Refusal::MissingProof)?;
        let mut primary: Option<&Rule<Slot, Claim, Origin, Atom>> = None;
        let mut equivalent_origins = Vec::new();
        let mut unresolved = false;
        let mut examined = false;
        for candidate in candidates.iter().filter(|rule| rule.slot.borrow() == slot) {
            examined = true;
            match candidate.recognition.evaluate(&mut evidence) {
                Evidence::Disproved => continue,
                Evidence::Unknown => {
                    unresolved = true;
                    continue;
                }
                Evidence::Proved => {}
            }
            if let Some(first) = primary {
                if candidate.claim != first.claim {
                    return Err(Refusal::CompetingProof);
                }
                equivalent_origins.push(&candidate.origin);
            } else {
                primary = Some(candidate);
            }
        }
        if unresolved {
            return Err(Refusal::UndeterminedApplicability);
        }
        let primary = primary.ok_or(if examined {
            Refusal::NoApplicableRule
        } else {
            Refusal::MissingProof
        })?;
        Ok(EstablishedClaim {
            primary,
            equivalent_origins,
        })
    }
}

impl<'a, Slot, Claim, Origin, Atom> EstablishedClaim<'a, Slot, Claim, Origin, Atom> {
    /// Return the claim and the origins of both the primary and equal rules.
    pub(crate) fn into_parts(self) -> (&'a Claim, impl Iterator<Item = &'a Origin>) {
        (
            &self.primary.claim,
            std::iter::once(&self.primary.origin).chain(self.equivalent_origins),
        )
    }
}

#[cfg(all(test, feature = "angular"))]
#[path = "../tests/semantic_intelligence/candidates.rs"]
mod tests;
