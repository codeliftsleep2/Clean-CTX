//! Immutable dispatch over built-in and future admitted rule definitions.
use std::{
    borrow::Borrow,
    collections::{BTreeMap, HashMap},
    hash::Hash,
    num::NonZeroUsize,
};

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

    /// A qualified partition can establish uniqueness only when the
    /// unresolved partition is empty. Overflow remains a refusal in either.
    #[cfg(all(feature = "angular", feature = "csharp"))]
    pub(crate) fn qualified_bucket(
        &self,
        qualified: &Key,
        unresolved: &Key,
    ) -> Result<&[Value], Refusal> {
        match self.get_scoped(unresolved)? {
            Some(_) => Err(Refusal::UndeterminedApplicability),
            None => self.get_scoped(qualified)?.ok_or(Refusal::MissingProof),
        }
    }
}

pub(crate) struct EstablishedClaim<'a, Slot, Claim, Origin, Atom> {
    pub(crate) primary: &'a Rule<Slot, Claim, Origin, Atom>,
    pub(crate) equivalent_origins: Vec<&'a Origin>,
}

impl<Key: Ord, Slot: Ord, Claim: Eq, Origin, Atom> CandidateIndex<Key, Slot, Claim, Origin, Atom> {
    pub(crate) fn compile(
        rules: impl IntoIterator<Item = (Key, Rule<Slot, Claim, Origin, Atom>)>,
        candidates_per_key: NonZeroUsize,
    ) -> Result<Self, Refusal> {
        let mut rules = BoundedBuckets::compile(rules, candidates_per_key)?;
        for candidates in rules.0.values_mut().flatten() {
            // Preserve relative order so the same equivalent rule remains primary.
            candidates.sort_by(|left, right| left.slot.cmp(&right.slot));
        }
        Ok(Self { rules })
    }

    #[cfg(any(feature = "typescript", feature = "csharp"))]
    pub(crate) fn contains_slot<Q: Ord + ?Sized, S: Ord + ?Sized>(&self, key: &Q, slot: &S) -> bool
    where
        Key: Borrow<Q>,
        Slot: Borrow<S>,
    {
        self.rules.get(key).is_some_and(|candidates| {
            candidates
                .binary_search_by(|candidate| candidate.slot.borrow().cmp(slot))
                .is_ok()
        })
    }
    /// This is a single-valued projection slot. Other slots reconcile
    /// independently. Unknown applicability cannot establish uniqueness.
    pub(crate) fn resolve_unique<Q: Ord + ?Sized, S: Ord + ?Sized, F>(
        &self,
        key: &Q,
        slot: &S,
        authorize: impl FnOnce() -> Result<F, Refusal>,
    ) -> Result<EstablishedClaim<'_, Slot, Claim, Origin, Atom>, Refusal>
    where
        Slot: Borrow<S>,
        Key: Borrow<Q>,
        Atom: Eq + Hash,
        F: FnMut(&Atom) -> Evidence,
    {
        let candidates = self.rules.get(key).ok_or(Refusal::MissingProof)?;
        let start = candidates.partition_point(|candidate| candidate.slot.borrow() < slot);
        let mut candidates = candidates[start..]
            .iter()
            .take_while(|rule| rule.slot.borrow() == slot)
            .peekable();
        candidates.peek().ok_or(Refusal::MissingProof)?;
        let mut evidence = authorize()?;
        let mut first_observation = None;
        let mut observed = HashMap::new();
        let mut primary: Option<&Rule<Slot, Claim, Origin, Atom>> = None;
        let mut equivalent_origins = Vec::new();
        let mut unresolved = false;
        for candidate in candidates {
            match candidate.recognition.evaluate(|atom| {
                // Most rules share one dispatch predicate. Keep its evidence
                // inline and allocate only when another distinct atom is demanded.
                let (first, result) =
                    first_observation.get_or_insert_with(|| (atom, evidence(atom)));
                if *first == atom {
                    *result
                } else {
                    *observed.entry(atom).or_insert_with(|| evidence(atom))
                }
            }) {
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
        let primary = primary.ok_or(Refusal::NoApplicableRule)?;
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
