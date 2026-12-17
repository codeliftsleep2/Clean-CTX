//! Compile admitted package definitions once. Evaluation borrows exact native
//! evidence and never opens the durable store.
mod model;
#[cfg(feature = "angular")]
mod receipt;
#[cfg(feature = "angular")]
pub(crate) mod shadow;
#[cfg(any(test, feature = "angular"))]
mod store;

use crate::semantic_intelligence::{
    Refusal,
    candidates::{CandidateIndex, EstablishedClaim, Rule},
    recognition::{Evidence, Recognition, Term},
};
pub(crate) use model::{Atom, Cardinality, Endpoint, Output, Package};
#[cfg(test)]
use model::{Definition, Descriptor};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroUsize,
};

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize)]
pub(crate) struct Origin {
    pub(crate) namespace: String,
    pub(crate) revision: u64,
    pub(crate) rule: String,
    pub(crate) descriptor_revision: u64,
}

type Index<Claim> = CandidateIndex<String, String, Claim, Origin, Atom>;
pub(crate) type Resolved<'a, Claim> = EstablishedClaim<'a, String, Claim, Origin, Atom>;
#[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
type DomainExports =
    BTreeMap<String, BTreeMap<String, crate::layers::meta::http::EndpointRecipeTarget>>;
#[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
type EndpointDemands = BTreeMap<u64, BTreeMap<String, DomainExports>>;
#[cfg(all(feature = "angular", feature = "csharp"))]
type EndpointSlots = BTreeMap<
    crate::layers::meta::http::EndpointRecipeTarget,
    BTreeMap<String, BTreeSet<(String, String)>>,
>;

#[derive(Default)]
struct EndpointDefinitions {
    recipes: BTreeMap<String, crate::layers::meta::http::EndpointRecipe>,
    targets: BTreeMap<String, crate::layers::meta::http::EndpointRecipeTarget>,
}

pub(crate) struct Plan<Claim> {
    packages: BTreeMap<String, Index<Claim>>,
    outputs: BTreeMap<String, Output>,
    definition_revisions: BTreeMap<String, ClassificationRevision>,
    #[cfg(feature = "angular")]
    http_recipes: BTreeMap<String, crate::layers::meta::http::RequestRecipe>,
    #[cfg(all(feature = "angular", feature = "csharp"))]
    http_endpoints: EndpointSlots,
    #[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
    http_endpoint_demands: EndpointDemands,
    #[cfg(all(feature = "angular", feature = "csharp"))]
    http_methods: BTreeMap<String, crate::layers::meta::http::EndpointRecipe>,
    #[cfg(all(feature = "angular", feature = "csharp"))]
    http_domains: BTreeMap<u64, model::HttpRoutePolicy>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ClassificationRevision {
    pub(crate) package: u64,
    pub(crate) descriptor: u64,
    pub(crate) digest: [u8; 32],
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
    #[cfg(feature = "angular")]
    pub(crate) fn has_http_slots(&self) -> bool {
        !self.http_recipes.is_empty()
    }

    pub(crate) fn compile(
        packages: impl IntoIterator<Item = Package>,
        candidate_bound: NonZeroUsize,
        expression_bound: NonZeroUsize,
        claim: impl Fn(&str) -> Option<Claim>,
    ) -> Result<Self, Error> {
        let mut by_package = BTreeMap::<String, Vec<_>>::new();
        let mut namespaces = BTreeSet::new();
        let mut outputs = BTreeMap::new();
        let mut definition_revisions = BTreeMap::new();
        let mut http_recipes = BTreeMap::new();
        let mut endpoints = EndpointDefinitions::default();
        let mut http_domains = BTreeMap::new();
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
            if let Some(policy) = package.http_domain
                && (!package.descriptors.is_empty()
                    || !package.rules.is_empty()
                    || http_domains.insert(package.revision, policy).is_some())
            {
                return Err(Error::InvalidPackage);
            }
            index_definition_revisions(&package, &mut definition_revisions)?;
            compile_package(
                package,
                expression_bound,
                &claim,
                &mut by_package,
                &mut outputs,
                &mut http_recipes,
                &mut endpoints,
            )?;
        }
        if outputs.values().any(|output| match output {
            Output::Classification => false,
            Output::HttpConsumerToEndpoint(http) => {
                !http_domains.contains_key(&http.domain_revision)
            }
            Output::HttpEndpoint { domain_revision } => !http_domains.contains_key(domain_revision),
        }) {
            return Err(Error::InvalidDescriptor);
        }
        #[cfg(all(feature = "angular", feature = "csharp"))]
        let mut http_endpoints = EndpointSlots::new();
        #[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
        let mut http_endpoint_demands = EndpointDemands::new();
        #[cfg(all(feature = "angular", feature = "csharp"))]
        for (package, rules) in &by_package {
            for (export, rule) in rules {
                if matches!(outputs.get(&rule.slot), Some(Output::HttpEndpoint { .. })) {
                    http_endpoints
                        .entry(endpoints.targets[&rule.slot])
                        .or_default()
                        .entry(export.clone())
                        .or_default()
                        .insert((package.clone(), rule.slot.clone()));
                    #[cfg(feature = "java")]
                    if let Some(Output::HttpEndpoint { domain_revision }) = outputs.get(&rule.slot)
                    {
                        http_endpoint_demands
                            .entry(*domain_revision)
                            .or_default()
                            .entry(package.clone())
                            .or_default()
                            .entry(export.clone())
                            .or_default()
                            .insert(rule.slot.clone(), endpoints.targets[&rule.slot]);
                    }
                }
            }
        }
        let packages = by_package
            .into_iter()
            .map(|(package, rules)| {
                CandidateIndex::compile(rules, candidate_bound)
                    .map(|index| (package, index))
                    .map_err(Error::RuleBound)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            packages,
            outputs,
            definition_revisions,
            #[cfg(feature = "angular")]
            http_recipes,
            #[cfg(all(feature = "angular", feature = "csharp"))]
            http_endpoints,
            #[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
            http_endpoint_demands,
            #[cfg(all(feature = "angular", feature = "csharp"))]
            http_methods: endpoints.recipes,
            #[cfg(all(feature = "angular", feature = "csharp"))]
            http_domains,
        })
    }

    #[cfg(all(feature = "angular", feature = "csharp"))]
    fn http_domain(&self, revision: u64) -> Option<model::HttpRoutePolicy> {
        self.http_domains.get(&revision).copied()
    }

    #[cfg(all(feature = "angular", feature = "csharp"))]
    fn http_endpoint_method(&self, claim: &str) -> Option<crate::layers::meta::http::Method> {
        self.http_methods
            .get(claim)
            .and_then(crate::layers::meta::http::EndpointRecipe::method_only)
    }

    #[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
    fn http_endpoint_recipe(
        &self,
        claim: &str,
    ) -> Option<&crate::layers::meta::http::EndpointRecipe> {
        self.http_methods.get(claim)
    }

    #[cfg(all(feature = "angular", feature = "csharp", test))]
    pub(crate) fn http_endpoint_slots(
        &self,
        export: &str,
    ) -> impl Iterator<Item = (&str, &str, Output)> {
        self.http_endpoints
            .values()
            .filter_map(move |slots| slots.get(export))
            .flatten()
            .map(|(package, slot)| (package.as_str(), slot.as_str(), self.outputs[slot]))
    }

    #[cfg(all(feature = "angular", feature = "csharp"))]
    fn http_endpoint_slots_for_target(
        &self,
        export: &str,
        target: crate::layers::meta::http::EndpointRecipeTarget,
    ) -> impl Iterator<Item = (&str, &str, Output)> + use<'_, Claim> {
        self.http_endpoints
            .get(&target)
            .and_then(|slots| slots.get(export))
            .into_iter()
            .flatten()
            .map(|(package, slot)| (package.as_str(), slot.as_str(), self.outputs[slot]))
    }

    #[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
    fn http_endpoint_demands(
        &self,
        domain: u64,
        package: &str,
    ) -> impl Iterator<Item = (&str, impl Iterator<Item = &str>)> {
        self.http_endpoint_demands
            .get(&domain)
            .and_then(|packages| packages.get(package))
            .into_iter()
            .flatten()
            .map(|(export, slots)| (export.as_str(), slots.keys().map(String::as_str)))
    }

    #[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
    fn http_endpoint_slots_in_domain<'a>(
        &'a self,
        domain: u64,
        package: &str,
        export: &str,
        target: crate::layers::meta::http::EndpointRecipeTarget,
    ) -> impl Iterator<Item = (&'a str, Output)> + use<'a, Claim> {
        self.http_endpoint_demands
            .get(&domain)
            .and_then(|packages| packages.get(package))
            .and_then(|exports| exports.get(export))
            .into_iter()
            .flatten()
            .filter(move |(_, candidate)| **candidate == target)
            .map(move |(slot, _)| (slot.as_str(), self.outputs[slot]))
    }

    pub(crate) fn contains_slot(&self, package: &str, export: &str, slot: &str) -> bool {
        self.packages
            .get(package)
            .is_some_and(|index| index.contains_slot(export, slot))
    }

    pub(crate) fn declares_classification(&self, slot: &str) -> bool {
        self.classification_revision(slot).is_some()
    }

    pub(crate) fn classification_revision(&self, slot: &str) -> Option<ClassificationRevision> {
        (self.outputs.get(slot) == Some(&Output::Classification))
            .then(|| self.definition_revisions.get(slot).copied())
            .flatten()
    }

    #[cfg(all(feature = "angular", feature = "csharp"))]
    fn mvc_action_plan_digest(&self, domain_revision: u64) -> Option<[u8; 32]> {
        let policy = self.http_domains.get(&domain_revision)?;
        let slots: BTreeSet<_> = self
            .http_endpoints
            .get(&crate::layers::meta::http::EndpointRecipeTarget::Method)
            .into_iter()
            .flat_map(|exports| exports.values().flatten())
            .map(|(_, slot)| slot)
            .filter(|slot| {
                self.outputs.get(*slot) == Some(&Output::HttpEndpoint { domain_revision })
            })
            .collect();
        let mut digest = Sha256::new();
        digest.update(b"mvc-action-plan-v1");
        digest.update(domain_revision.to_le_bytes());
        digest.update(serde_json::to_vec(policy).ok()?);
        for slot in slots {
            digest.update(self.definition_revisions.get(slot)?.digest);
        }
        Some(digest.finalize().into())
    }

    pub(crate) fn classify(
        &self,
        package: &str,
        export: &str,
        slot: &str,
        native: impl FnMut(&Atom) -> Evidence,
    ) -> Result<Resolved<'_, Claim>, Refusal> {
        self.resolve(package, export, slot, Output::Classification, native)
    }

    #[cfg(feature = "angular")]
    pub(crate) fn http_slots<'a>(
        &'a self,
        package: &str,
        export: &'a str,
    ) -> impl Iterator<Item = (&'a str, Output)> + 'a {
        let mut seen = BTreeSet::new();
        self.packages
            .get(package)
            .into_iter()
            .flat_map(move |index| index.slots(export))
            .filter_map(move |slot| {
                let &output = self.outputs.get(slot)?;
                (matches!(output, Output::HttpConsumerToEndpoint(_)) && seen.insert(slot))
                    .then_some((slot.as_str(), output))
            })
    }

    pub(crate) fn resolve(
        &self,
        package: &str,
        export: &str,
        slot: &str,
        output: Output,
        mut native: impl FnMut(&Atom) -> Evidence,
    ) -> Result<Resolved<'_, Claim>, Refusal> {
        if self.outputs.get(slot) != Some(&output) {
            return Err(Refusal::MissingProof);
        }
        let index = self.packages.get(package).ok_or(Refusal::MissingProof)?;
        if !index.contains_slot(export, slot) {
            return Err(Refusal::MissingProof);
        }
        // Exact native dispatch proof is mandatory for both output shapes.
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

fn index_definition_revisions(
    package: &Package,
    revisions: &mut BTreeMap<String, ClassificationRevision>,
) -> Result<(), Error> {
    let mut rules: BTreeMap<_, _> = package
        .descriptors
        .iter()
        .filter(|descriptor| {
            matches!(
                descriptor.output,
                Output::Classification | Output::HttpEndpoint { .. }
            )
        })
        .map(|descriptor| (descriptor.name.as_str(), (descriptor, Vec::new())))
        .collect();
    if rules.is_empty() {
        return Ok(());
    }
    for rule in &package.rules {
        if let Some((_, applicable)) = rules.get_mut(rule.descriptor.as_str()) {
            applicable.push(rule);
        }
    }
    for (slot, (descriptor, mut applicable)) in rules {
        applicable.sort_unstable_by(|left, right| left.id.cmp(&right.id));
        // The definition digest tracks this slot's rules. The admitting
        // package revision is recorded separately for exact provenance.
        let bytes = serde_json::to_vec(&(
            package.schema,
            package.operator_abi,
            &package.namespace,
            descriptor,
            applicable,
        ))
        .map_err(|_| Error::InvalidRule)?;
        revisions.insert(
            slot.to_owned(),
            ClassificationRevision {
                package: package.revision,
                descriptor: descriptor.revision,
                digest: Sha256::digest(bytes).into(),
            },
        );
    }
    Ok(())
}

fn compile_package<Claim>(
    package: Package,
    expression_bound: NonZeroUsize,
    claim: &impl Fn(&str) -> Option<Claim>,
    by_package: &mut BTreeMap<String, Vec<CompiledRule<Claim>>>,
    outputs: &mut BTreeMap<String, Output>,
    http_recipes: &mut BTreeMap<String, crate::layers::meta::http::RequestRecipe>,
    endpoints: &mut EndpointDefinitions,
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
        match (
            descriptor.output,
            descriptor.subject,
            descriptor.cardinality,
        ) {
            (Output::Classification, Endpoint::Declaration, Cardinality::UniquePerSlot) => {}
            (
                Output::HttpConsumerToEndpoint(http),
                Endpoint::Invocation,
                Cardinality::UniquePerSlot,
            ) if http.domain_revision != 0 && http.destination == Endpoint::Declaration => {}
            (
                Output::HttpEndpoint { domain_revision },
                Endpoint::Declaration,
                Cardinality::UniquePerSlot,
            ) if domain_revision != 0 => {}
            _ => return Err(Error::InvalidDescriptor),
        }
        let name = descriptor.name.clone();
        outputs.insert(name.clone(), descriptor.output);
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
        if !matches!(descriptor.output, Output::Classification)
            && rule
                .recognition
                .iter()
                .flatten()
                .any(|condition| matches!(condition.atom, Atom::WrittenBoolean { .. }))
        {
            return Err(Error::InvalidRule);
        }
        if matches!(descriptor.output, Output::HttpEndpoint { .. }) {
            let recipe = match endpoints.recipes.entry(rule.claim.clone()) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => {
                    let recipe = crate::layers::meta::http::EndpointRecipe::decode(entry.key())
                        .ok_or(Error::InvalidRule)?;
                    entry.insert(recipe)
                }
            };
            if *endpoints
                .targets
                .entry(rule.descriptor.clone())
                .or_insert(recipe.target)
                != recipe.target
            {
                return Err(Error::InvalidRule);
            }
        }
        if matches!(descriptor.output, Output::HttpConsumerToEndpoint(_))
            && let std::collections::btree_map::Entry::Vacant(entry) =
                http_recipes.entry(rule.claim.clone())
        {
            let recipe = crate::layers::meta::http::decode_request_recipe(entry.key())
                .ok_or(Error::InvalidRule)?;
            entry.insert(recipe);
        }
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

impl Plan<String> {
    #[cfg(feature = "angular")]
    pub(crate) fn http_recipe(
        &self,
        claim: &str,
    ) -> Option<&crate::layers::meta::http::RequestRecipe> {
        self.http_recipes.get(claim)
    }
}

#[cfg(test)]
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
        http_domain: None,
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

#[cfg(all(test, feature = "angular"))]
fn http_domain_fixture(revision: u64) -> Package {
    Package {
        schema: model::SCHEMA,
        operator_abi: model::OPERATOR_ABI,
        namespace: "http-domain".into(),
        revision,
        http_domain: Some(model::HttpRoutePolicy::FixedSegments),
        descriptors: Vec::new(),
        rules: Vec::new(),
    }
}
