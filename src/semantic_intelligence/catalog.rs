//! Compile admitted package definitions once. Evaluation borrows exact native
//! evidence and never opens the durable store.
mod model;
#[cfg(feature = "angular")]
pub(crate) mod shadow;
#[cfg(any(test, feature = "angular"))]
mod store;

use crate::semantic_intelligence::{
    Refusal,
    candidates::{CandidateIndex, EstablishedClaim, Rule},
    recognition::{Evidence, Recognition, Term},
};
pub(crate) use model::{Atom, Cardinality, Definition, Descriptor, Endpoint, Output, Package};
use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroUsize,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Origin {
    pub(crate) namespace: String,
    pub(crate) revision: u64,
    pub(crate) rule: String,
    pub(crate) descriptor_revision: u64,
}

type Index<Claim> = CandidateIndex<String, String, Claim, Origin, Atom>;
type Resolved<'a, Claim> = EstablishedClaim<'a, String, Claim, Origin, Atom>;

pub(crate) struct Plan<Claim> {
    packages: BTreeMap<String, Index<Claim>>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Error {
    InvalidPackage,
    InvalidDescriptor,
    InvalidRule,
    RuleBound(Refusal),
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b':'))
}

impl<Claim: Eq> Plan<Claim> {
    pub(crate) fn compile(
        packages: impl IntoIterator<Item = Package>,
        candidate_bound: NonZeroUsize,
        expression_bound: NonZeroUsize,
        claim: impl Fn(&str) -> Option<Claim>,
    ) -> Result<Self, Error> {
        let mut by_package = BTreeMap::<String, Vec<_>>::new();
        let mut namespaces = BTreeSet::new();
        for package in packages {
            if package.schema != model::SCHEMA
                || package.operator_abi != model::OPERATOR_ABI
                || package.revision == 0
                || !identifier(&package.namespace)
                || package.namespace.contains(':')
                || !namespaces.insert(package.namespace.clone())
            {
                return Err(Error::InvalidPackage);
            }
            compile_package(package, expression_bound, &claim, &mut by_package)?;
        }
        let packages = by_package
            .into_iter()
            .map(|(package, rules)| {
                CandidateIndex::compile(rules, candidate_bound)
                    .map(|index| (package, index))
                    .map_err(Error::RuleBound)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { packages })
    }

    #[cfg(feature = "angular")]
    pub(crate) fn contains(&self, package: &str, export: &str) -> bool {
        self.packages
            .get(package)
            .is_some_and(|index| index.contains_key(export))
    }

    pub(crate) fn classify(
        &self,
        package: &str,
        export: &str,
        slot: &str,
        mut native: impl FnMut(&Atom) -> Evidence,
    ) -> Result<Resolved<'_, Claim>, Refusal> {
        let index = self.packages.get(package).ok_or(Refusal::MissingProof)?;
        if !index.contains_slot(export, slot) {
            return Err(Refusal::MissingProof);
        }
        // This is mandatory for every declaration-classification descriptor.
        // Profile expressions cannot bypass or negate the proof boundary.
        match native(&Atom::PackageExport) {
            Evidence::Proved => {}
            Evidence::Disproved => return Err(Refusal::DifferentIdentity),
            Evidence::Unknown => return Err(Refusal::MissingProof),
        }
        index.resolve_unique(export, slot, |atom| match atom {
            Atom::PackageExport => Evidence::Proved,
            Atom::ExactVersion(_) | Atom::WrittenBoolean { .. } => native(atom),
        })
    }
}

type CompiledRule<Claim> = (String, Rule<String, Claim, Origin, Atom>);

fn compile_package<Claim>(
    package: Package,
    expression_bound: NonZeroUsize,
    claim: &impl Fn(&str) -> Option<Claim>,
    by_package: &mut BTreeMap<String, Vec<CompiledRule<Claim>>>,
) -> Result<(), Error> {
    let mut descriptors = BTreeMap::new();
    let mut ids = BTreeSet::new();
    for descriptor in package.descriptors {
        if descriptor.revision == 0
            || !identifier(&descriptor.name)
            || !descriptor
                .name
                .starts_with(&format!("{}:", package.namespace))
        {
            return Err(Error::InvalidDescriptor);
        }
        let name = descriptor.name.clone();
        if descriptors.insert(name, descriptor).is_some() {
            return Err(Error::InvalidDescriptor);
        }
    }
    for rule in package.rules {
        let descriptor = descriptors
            .get(&rule.descriptor)
            .ok_or(Error::InvalidDescriptor)?;
        if rule.descriptor_revision != descriptor.revision
            || !identifier(&rule.id) || !ids.insert(rule.id.clone())
            || rule.native_package.is_empty() || rule.export.is_empty() || rule.claim.is_empty()
            || rule.recognition.iter().flatten().any(|condition|
                matches!(&condition.atom, Atom::ExactVersion(version) if version.is_empty())
                    || matches!(&condition.atom, Atom::WrittenBoolean { property, .. } if property.is_empty()))
        {
            return Err(Error::InvalidRule);
        }
        // Wire enum variants are closed. Adding a descriptor kind requires a
        // typed implementation of its minimum proof and projection contract.
        let (Output::Classification, Endpoint::Declaration, Cardinality::UniquePerSlot) = (
            descriptor.output,
            descriptor.subject,
            descriptor.cardinality,
        );
        let recognition = Recognition::compile(
            rule.recognition
                .into_iter()
                .map(|clause| {
                    clause
                        .into_iter()
                        .map(|term| Term {
                            atom: term.atom,
                            negated: term.negated,
                        })
                        .collect()
                })
                .collect(),
            expression_bound,
        )
        .map_err(Error::RuleBound)?;
        by_package.entry(rule.native_package).or_default().push((
            rule.export,
            Rule {
                slot: rule.descriptor,
                claim: claim(&rule.claim).ok_or(Error::InvalidRule)?,
                origin: Origin {
                    namespace: package.namespace.clone(),
                    revision: package.revision,
                    rule: rule.id,
                    descriptor_revision: descriptor.revision,
                },
                recognition,
            },
        ));
    }
    Ok(())
}

pub(crate) fn builtin_roles(
    namespace: &str,
    package: &str,
    slot: &str,
    entries: &[(&str, &str)],
) -> Package {
    Package {
        schema: model::SCHEMA,
        operator_abi: model::OPERATOR_ABI,
        namespace: namespace.into(),
        revision: 1,
        descriptors: vec![Descriptor {
            name: slot.into(),
            revision: 1,
            output: Output::Classification,
            subject: Endpoint::Declaration,
            cardinality: Cardinality::UniquePerSlot,
        }],
        rules: entries
            .iter()
            .map(|&(export, claim)| Definition {
                id: export.into(),
                native_package: package.into(),
                export: export.into(),
                descriptor: slot.into(),
                descriptor_revision: 1,
                claim: claim.into(),
                recognition: vec![vec![]],
            })
            .collect(),
    }
}
