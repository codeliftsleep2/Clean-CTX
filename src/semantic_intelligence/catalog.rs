//! Compile admitted package definitions once. Evaluation borrows exact native
//! evidence and never opens the durable store.
mod compile;
mod model;
#[cfg(feature = "typescript")]
pub(crate) mod written_shapes;
#[cfg(all(test, any(feature = "angular", feature = "csharp")))]
pub(crate) use model::Condition;
#[cfg(all(feature = "angular", feature = "java"))]
#[path = "catalog/shadow_java_descriptor.rs"]
mod java_descriptor;
#[cfg(feature = "angular")]
mod receipt;
#[cfg(feature = "angular")]
pub(crate) mod shadow;
#[cfg(any(test, feature = "angular"))]
mod store;

use crate::semantic_intelligence::{
    Refusal,
    candidates::{CandidateIndex, EstablishedClaim},
    recognition::Evidence,
};
pub(crate) use model::{Atom, CLR_ATTRIBUTE_SLOT, CLR_BASE_SLOT, CLR_ENTITY_PROPERTY_SLOT, CLR_WRITTEN_INVOCATION_SLOT, MEMBER_RELATIONSHIP_SLOT, MemberRecipe, Output, Package};
#[cfg(feature = "angular")]
pub(crate) use model::{RouteGuardRole, RouteTargetRole, ROUTE_RESOLVER_SLOT, ROUTE_PROVIDER_SLOT};
#[cfg(feature = "csharp")]
pub(crate) use model::{AttributeRole, BaseRole, CLR_TYPE_AUTHORITY, CLR_WRITTEN_AUTHORITY, PropertyRecipe};
#[cfg(feature = "csharp")]
pub(crate) use model::WrittenGenericRecipe;
#[cfg(any(test, feature = "typescript", feature = "spring_boot"))]
pub(crate) use model::{Cardinality, Definition, Descriptor, Endpoint};
#[cfg(feature = "spring_boot")]
pub(crate) use model::HttpRoutePolicy;
use compile::{compile_package, index_definition_revisions};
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
#[cfg(feature = "angular")]
type ConsumerSlots = BTreeMap<String, BTreeMap<String, Vec<(String, Output)>>>;
#[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
type DomainExports = BTreeMap<
    String,
    BTreeMap<crate::layers::meta::http::EndpointRecipeTarget, BTreeSet<String>>,
>;
#[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
type EndpointDemands = BTreeMap<u64, BTreeMap<String, DomainExports>>;
#[cfg(all(feature = "angular", feature = "csharp"))]
type EndpointSlots = BTreeMap<
    crate::layers::meta::http::EndpointRecipeTarget,
    BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
>;

#[derive(Default)]
struct ProjectionDefinitions {
    #[cfg(feature = "typescript")]
    form_shapes: written_shapes::WrittenShapeDefinitions,
    #[cfg(feature = "csharp")]
    written_generic_recipes: BTreeMap<String, WrittenGenericRecipe>,
    #[cfg(feature = "csharp")]
    property_recipes: BTreeMap<String, PropertyRecipe>,
    #[cfg(feature = "csharp")]
    property_demands: crate::ir::csharp_resolution::PropertyArgumentDemands,
    recipes: BTreeMap<String, crate::layers::meta::http::EndpointRecipe>,
    targets: BTreeMap<String, crate::layers::meta::http::EndpointRecipeTarget>,
    members: BTreeMap<String, MemberRecipe>,
    route_fields: BTreeMap<String, BTreeSet<String>>,
    jvm_roles: BTreeMap<String, crate::spring_meta::annotations::JvmRoleRecipe>,
}

pub(crate) struct Plan<Claim> {
    #[cfg(feature = "typescript")]
    form_shapes: written_shapes::WrittenShapeDefinitions,
    #[cfg(feature = "csharp")]
    written_generic_recipes: BTreeMap<String, WrittenGenericRecipe>,
    packages: BTreeMap<String, Index<Claim>>,
    outputs: BTreeMap<String, Output>,
    definition_revisions: BTreeMap<String, ClassificationRevision>,
    #[cfg(feature = "csharp")]
    property_recipes: BTreeMap<String, PropertyRecipe>,
    #[cfg(feature = "csharp")]
    property_demands: crate::ir::csharp_resolution::PropertyArgumentDemands,
    #[cfg(any(feature = "typescript", test))]
    member_recipes: BTreeMap<String, MemberRecipe>,
    #[cfg(feature = "spring_boot")]
    jvm_roles: BTreeMap<String, crate::spring_meta::annotations::JvmRoleRecipe>,
    #[cfg(feature = "angular")]
    pub(crate) role_fields: BTreeSet<String>,
    #[cfg(feature = "angular")]
    route_fields: BTreeMap<String, BTreeSet<String>>,
    #[cfg(feature = "angular")]
    http_recipes: BTreeMap<String, crate::layers::meta::http::RequestRecipe>,
    #[cfg(feature = "angular")]
    http_consumers: ConsumerSlots,
    #[cfg(all(feature = "angular", feature = "csharp"))]
    http_endpoints: EndpointSlots,
    #[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
    http_endpoint_demands: EndpointDemands,
    #[cfg(any(all(feature = "angular", feature = "csharp"), feature = "spring_boot"))]
    http_methods: BTreeMap<String, crate::layers::meta::http::EndpointRecipe>,
    #[cfg(all(feature = "angular", feature = "csharp"))]
    http_domains: BTreeMap<u64, model::HttpRoutePolicy>,
    #[cfg(all(feature = "angular", feature = "csharp"))]
    mvc_action_digests: BTreeMap<u64, [u8; 32]>,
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
    #[cfg(all(feature = "angular", feature = "spring_boot"))]
    pub(crate) fn has_jvm_annotation_roles(&self) -> bool {
        use crate::semantic_intelligence::JvmAnnotationTarget::{Type, Method, Field};
        [Type, Method, Field].into_iter().any(|target| self.jvm_role_revision(target).is_some())
    }
    #[cfg(feature = "spring_boot")]
    pub(crate) fn jvm_role_recipe(&self, claim: &str) -> Option<&crate::spring_meta::annotations::JvmRoleRecipe> {
        self.jvm_roles.get(claim)
    }

    #[cfg(all(feature = "angular", feature = "spring_boot"))]
    pub(crate) fn jvm_role_revision(
        &self,
        target: crate::semantic_intelligence::JvmAnnotationTarget,
    ) -> Option<ClassificationRevision> {
        let slot = crate::spring_meta::annotations::native_role_slot(target);
        self.definition_revision(slot, Output::JvmAnnotationClassification(target))
    }
    #[cfg(feature = "angular")]
    pub(crate) fn has_http_slots(&self) -> bool {
        !self.http_consumers.is_empty()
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
        #[cfg(feature = "angular")]
        let mut role_fields = BTreeSet::new();
        let mut http_recipes = BTreeMap::new();
        let mut endpoints = ProjectionDefinitions::default();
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
            for rule in &package.rules {
                super::recognition::validate_bound(&rule.recognition, expression_bound)
                    .map_err(Error::RuleBound)?;
            }
            index_definition_revisions(&package, &mut definition_revisions)?;
            #[cfg(feature = "angular")]
            role_fields.extend(model::role_fields(&package).map(str::to_owned));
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
            Output::Classification | Output::NativeTypeClassification | Output::NativePropertyGenericArgument | Output::WrittenGenericInvocation | Output::MemberRelationships | Output::RouteGuardMembership(_) | Output::RouteResolverMembership | Output::RouteProviderMembership | Output::RouteTargetMembership(_) | Output::JvmAnnotationClassification(_) | Output::ReactiveFormsShape | Output::FormlyShape | Output::NgRxFactoryShape => false,
            Output::HttpConsumerToEndpoint(http) => {
                !http_domains.contains_key(&http.domain_revision)
            }
            Output::HttpEndpoint { domain_revision } => !http_domains.contains_key(domain_revision),
        }) {
            return Err(Error::InvalidDescriptor);
        }
        #[cfg(all(feature = "angular", feature = "csharp"))]
        let mut http_endpoints = EndpointSlots::new();
        #[cfg(feature = "angular")]
        let mut http_consumers = ConsumerSlots::new();
        #[cfg(feature = "angular")]
        for (package, rules) in &by_package {
            for (export, rule) in rules {
                if let Some(output @ Output::HttpConsumerToEndpoint(_)) = outputs.get(&rule.slot) {
                    let slots = http_consumers
                        .entry(package.clone())
                        .or_default()
                        .entry(export.clone())
                        .or_default();
                    if !slots.iter().any(|(slot, _)| slot == &rule.slot) {
                        slots.push((rule.slot.clone(), *output));
                    }
                }
                #[cfg(feature = "csharp")]
                if matches!(outputs.get(&rule.slot), Some(Output::HttpEndpoint { .. })) {
                    http_endpoints
                        .entry(endpoints.targets[&rule.slot])
                        .or_default()
                        .entry(export.clone())
                        .or_default()
                        .entry(package.clone())
                        .or_default()
                        .insert(rule.slot.clone());
                }
            }
        }
        #[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
        let http_endpoint_demands = index_endpoint_demands(&http_endpoints, &outputs);
        let packages = by_package
            .into_iter()
            .map(|(package, rules)| {
                CandidateIndex::compile(rules, candidate_bound)
                    .map(|index| (package, index))
                    .map_err(Error::RuleBound)
            })
            .collect::<Result<_, _>>()?;
        #[cfg(all(feature = "angular", feature = "csharp"))]
        let mvc_action_digests =
            endpoints.mvc_action_digests(&http_domains, &outputs, &definition_revisions)?;
        Ok(Self {
            #[cfg(feature = "typescript")]
            form_shapes: endpoints.form_shapes,
            #[cfg(feature = "csharp")]
            written_generic_recipes: endpoints.written_generic_recipes,
            packages,
            outputs,
            definition_revisions,
            #[cfg(feature = "csharp")]
            property_recipes: endpoints.property_recipes,
            #[cfg(feature = "csharp")]
            property_demands: endpoints.property_demands,
            #[cfg(any(feature = "typescript", test))]
            member_recipes: endpoints.members,
            #[cfg(feature = "spring_boot")]
            jvm_roles: endpoints.jvm_roles,
            #[cfg(feature = "angular")]
            role_fields,
            #[cfg(feature = "angular")]
            route_fields: endpoints.route_fields,
            #[cfg(feature = "angular")]
            http_recipes,
            #[cfg(feature = "angular")]
            http_consumers,
            #[cfg(all(feature = "angular", feature = "csharp"))]
            http_endpoints,
            #[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
            http_endpoint_demands,
            #[cfg(any(all(feature = "angular", feature = "csharp"), feature = "spring_boot"))]
            http_methods: endpoints.recipes,
            #[cfg(all(feature = "angular", feature = "csharp"))]
            http_domains,
            #[cfg(all(feature = "angular", feature = "csharp"))]
            mvc_action_digests,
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

    #[cfg(all(feature = "angular", feature = "csharp"))]
    fn http_endpoint_slots_for_target<'a>(
        &'a self,
        export: &str,
        target: crate::layers::meta::http::EndpointRecipeTarget,
        package: Option<&'a str>,
    ) -> impl Iterator<Item = (&'a str, &'a str, Output)> + use<'a, Claim> {
        use std::ops::Bound::Included;
        self.http_endpoints
            .get(&target)
            .and_then(|slots| slots.get(export))
            .into_iter()
            .flat_map(move |owners| match package {
                Some(owner) => owners.range::<str, _>((Included(owner), Included(owner))),
                None => owners.range::<str, _>(..),
            })
            .flat_map(move |(owner, slots)| {
                slots
                    .iter()
                    .map(move |slot| (owner.as_str(), slot.as_str(), self.outputs[slot]))
            })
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
            .map(|(export, targets)| {
                (export.as_str(), targets.values().flatten().map(String::as_str))
            })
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
            .and_then(|targets| targets.get(&target))
            .into_iter()
            .flatten()
            .map(move |slot| (slot.as_str(), self.outputs[slot]))
    }

    #[cfg(any(feature = "typescript", feature = "csharp"))]
    pub(crate) fn contains_slot(&self, package: &str, export: &str, slot: &str) -> bool {
        self.packages
            .get(package)
            .is_some_and(|index| index.contains_slot(export, slot))
    }

    #[cfg(feature = "typescript")]
    pub(crate) fn declares_classification(&self, slot: &str) -> bool {
        self.classification_revision(slot).is_some()
    }

    #[cfg(feature = "typescript")]
    pub(crate) fn classification_revision(&self, slot: &str) -> Option<ClassificationRevision> {
        self.definition_revision(slot, Output::Classification)
    }

    fn definition_revision(&self, slot: &str, output: Output) -> Option<ClassificationRevision> {
        (self.outputs.get(slot) == Some(&output)).then(|| self.definition_revisions.get(slot).copied()).flatten()
    }

    #[cfg(feature = "angular")]
    pub(crate) fn member_revision(&self) -> Option<ClassificationRevision> {
        self.definition_revision(MEMBER_RELATIONSHIP_SLOT, Output::MemberRelationships)
    }

    #[cfg(feature = "angular")]
    pub(crate) fn route_guard_revision(&self, role: RouteGuardRole) -> Option<ClassificationRevision> {
        self.definition_revision(role.slot(), Output::RouteGuardMembership(role))
    }

    #[cfg(feature = "angular")]
    pub(crate) fn route_guard_digest(&self) -> Option<[u8; 32]> {
        use sha2::{Digest, Sha256};
        let mut digest = Sha256::new();
        let mut present = false;
        for role in RouteGuardRole::ALL {
            if let Some(revision) = self.route_guard_revision(role) {
                present = true;
                digest.update([1]);
                digest.update(revision.digest);
            } else {
                digest.update([0]);
            }
        }
        present.then(|| digest.finalize().into())
    }

    #[cfg(feature = "csharp")]
    pub(crate) fn clr_recipe_revision(&self, slot: &str) -> Option<ClassificationRevision> {
        self.outputs.get(slot).is_some_and(|output| output.requires_native_type_identity() || *output == Output::WrittenGenericInvocation)
            .then(|| self.definition_revisions.get(slot).copied())
            .flatten()
    }

    #[cfg(feature = "csharp")]
    pub(crate) fn written_generic_recipe(&self, claim: &str) -> Option<&WrittenGenericRecipe> {
        self.written_generic_recipes.get(claim)
    }

    #[cfg(feature = "csharp")]
    pub(crate) fn has_written_generic_recipes(&self) -> bool {
        !self.written_generic_recipes.is_empty()
    }

    #[cfg(feature = "csharp")]
    pub(crate) fn property_recipe(&self, claim: &str) -> Option<&PropertyRecipe> {
        self.property_recipes.get(claim)
    }

    #[cfg(feature = "csharp")]
    pub(crate) fn property_demands(&self) -> &crate::ir::csharp_resolution::PropertyArgumentDemands {
        &self.property_demands
    }

    #[cfg(all(feature = "angular", feature = "csharp"))]
    fn mvc_action_plan_digest(&self, domain_revision: u64) -> Option<[u8; 32]> {
        self.mvc_action_digests.get(&domain_revision).copied()
    }

    #[cfg(any(feature = "typescript", test))]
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
    pub(crate) fn http_slots(
        &self,
        package: &str,
        export: &str,
    ) -> impl Iterator<Item = (&str, Output)> + use<'_, Claim> {
        self.http_consumers
            .get(package)
            .and_then(|exports| exports.get(export))
            .into_iter()
            .flatten()
            .map(|(slot, output)| (slot.as_str(), *output))
    }

    pub(crate) fn resolve(
        &self,
        package: &str,
        export: &str,
        slot: &str,
        output: Output,
        mut native: impl FnMut(&Atom) -> Evidence,
    ) -> Result<Resolved<'_, Claim>, Refusal> {
        if self.outputs.get(slot) != Some(&output)
            || matches!(output, Output::ReactiveFormsShape | Output::FormlyShape | Output::NgRxFactoryShape) {
            return Err(Refusal::MissingProof);
        }
        let index = self.packages.get(package).ok_or(Refusal::MissingProof)?;
        let required = if output.requires_native_type_identity() {
            Atom::NativeTypeIdentity
        } else if output == Output::WrittenGenericInvocation {
            Atom::WrittenInvocationIdentity
        } else {
            Atom::PackageExport
        };
        index.resolve_unique(export, slot, || {
            match native(&required) {
                Evidence::Proved => {}
                Evidence::Disproved => return Err(Refusal::DifferentIdentity),
                Evidence::Unknown => return Err(Refusal::MissingProof),
            }
            Ok(move |atom: &Atom| match atom {
                atom if atom == &required => Evidence::Proved,
                _ => native(atom),
            })
        })
    }
}

#[cfg(all(feature = "angular", feature = "csharp", feature = "java"))]
fn index_endpoint_demands(
    endpoints: &EndpointSlots,
    outputs: &BTreeMap<String, Output>,
) -> EndpointDemands {
    let mut demands = EndpointDemands::new();
    for (target, exports) in endpoints {
        for (export, packages) in exports {
            for (package, slots) in packages {
                for slot in slots {
                    let Output::HttpEndpoint { domain_revision } = outputs[slot] else {
                        unreachable!("endpoint dispatch contains only endpoint descriptors");
                    };
                    demands
                        .entry(domain_revision)
                        .or_default()
                        .entry(package.clone())
                        .or_default()
                        .entry(export.clone())
                        .or_default()
                        .entry(*target)
                        .or_default()
                        .insert(slot.clone());
                }
            }
        }
    }
    demands
}

#[cfg(any(feature = "typescript", feature = "spring_boot"))]
#[path = "catalog/written_recipes.rs"]
mod written_recipes;

impl Plan<String> {
    #[cfg(any(feature = "typescript", test))]
    pub(crate) fn member_recipe(&self, claim: &str) -> Option<&MemberRecipe> {
        self.member_recipes.get(claim)
    }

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
