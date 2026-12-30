//! Descriptor validation and rule compilation for the immutable catalog plan.
use super::{
    Atom, ClassificationRevision, ProjectionDefinitions, Error, Origin, Output, Package, identifier,
    model::{Cardinality, Endpoint},
};
use crate::semantic_intelligence::{
    candidates::Rule,
    recognition::{Recognition, Term},
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroUsize,
};

pub(super) type CompiledRule<Claim> = (String, Rule<String, Claim, Origin, Atom>);

fn valid_jvm_endpoint_operands(
    recipe: &crate::layers::meta::http::EndpointRecipe,
    recognition: &[Vec<super::model::Condition>],
) -> bool {
    valid_jvm_scalar_operands(recognition, |member, is_boolean| {
        !recipe.path_members.is_empty()
            && (!is_boolean || !crate::layers::meta::http::is_path_member(&recipe.path_members, member))
    })
}

fn valid_jvm_scalar_operands(
    recognition: &[Vec<super::model::Condition>],
    compatible: impl Fn(&str, bool) -> bool,
) -> bool {
    recognition.iter().all(|clause| {
        let mut scalar_kinds = BTreeMap::new();
        clause.iter().all(|condition| {
            let (member, is_boolean) = match &condition.atom {
                Atom::JvmAnnotationBoolean { member, .. } => (member, true),
                Atom::JvmAnnotationString { member, .. } => (member, false),
                _ => return true,
            };
            compatible(member, is_boolean)
                && *scalar_kinds.entry(member).or_insert(is_boolean) == is_boolean
        })
    })
}

pub(super) fn index_definition_revisions(
    package: &Package,
    revisions: &mut BTreeMap<String, ClassificationRevision>,
) -> Result<(), Error> {
    let mut rules: BTreeMap<_, _> = package
        .descriptors
        .iter()
        .filter(|descriptor| {
            matches!(
                descriptor.output,
                Output::Classification | Output::NativeTypeClassification | Output::NativePropertyGenericArgument | Output::WrittenGenericInvocation | Output::MemberRelationships | Output::RouteGuardMembership(_) | Output::RouteResolverMembership | Output::RouteProviderMembership | Output::RouteTargetMembership(_) | Output::JvmAnnotationClassification(_) | Output::HttpEndpoint { .. } | Output::ReactiveFormsShape | Output::FormlyShape | Output::NgRxFactoryShape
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
        // The slot digest and admitting package revision track separate identities.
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

pub(super) fn compile_package<Claim>(
    package: Package,
    expression_bound: NonZeroUsize,
    claim: &impl Fn(&str) -> Option<Claim>,
    by_package: &mut BTreeMap<String, Vec<CompiledRule<Claim>>>,
    outputs: &mut BTreeMap<String, Output>,
    http_recipes: &mut BTreeMap<String, crate::layers::meta::http::RequestRecipe>,
    endpoints: &mut ProjectionDefinitions,
) -> Result<(), Error> {
    let mut descriptors = BTreeMap::new();
    let mut ids = BTreeSet::new();
    let namespace_prefix = format!("{}:", package.namespace);
    for descriptor in package.descriptors {
        if descriptor.revision == 0
            || !identifier(&descriptor.name)
            || descriptor.name.strip_prefix(namespace_prefix.as_str()).is_none_or(str::is_empty)
        {
            return Err(Error::InvalidDescriptor);
        }
        match (
            descriptor.output,
            descriptor.subject,
            descriptor.cardinality,
        ) {
            (Output::Classification, Endpoint::Declaration, Cardinality::UniquePerSlot) => {}
            (Output::NativeTypeClassification, Endpoint::Declaration, Cardinality::UniquePerSlot)
                if cfg!(feature = "csharp") && matches!(descriptor.name.as_str(), super::CLR_BASE_SLOT | super::CLR_ATTRIBUTE_SLOT) => {}
            (Output::NativePropertyGenericArgument, Endpoint::Property, Cardinality::UniquePerSlot)
                if cfg!(feature = "csharp") && descriptor.name == super::CLR_ENTITY_PROPERTY_SLOT => {}
            (Output::WrittenGenericInvocation, Endpoint::Invocation, Cardinality::UniquePerSlot)
                if cfg!(feature = "csharp") && descriptor.name == super::CLR_WRITTEN_INVOCATION_SLOT => {}
            (Output::MemberRelationships, Endpoint::Invocation, Cardinality::UniquePerSlot)
                if cfg!(feature = "typescript")
                    && descriptor.name == super::MEMBER_RELATIONSHIP_SLOT => {}
            (Output::RouteGuardMembership(role), Endpoint::Declaration, Cardinality::UniquePerSlot)
                if cfg!(feature = "angular") && descriptor.name == role.slot() => {}
            (Output::RouteResolverMembership, Endpoint::Declaration, Cardinality::UniquePerSlot)
                if cfg!(feature = "angular") && descriptor.name == super::model::ROUTE_RESOLVER_SLOT => {}
            (Output::RouteProviderMembership, Endpoint::Declaration, Cardinality::UniquePerSlot)
                if cfg!(feature = "angular") && descriptor.name == super::model::ROUTE_PROVIDER_SLOT => {}
            (Output::RouteTargetMembership(role), Endpoint::Declaration, Cardinality::UniquePerSlot)
                if cfg!(feature = "angular") && descriptor.name == role.slot() => {}
            #[cfg(feature = "typescript")]
            (Output::ReactiveFormsShape | Output::FormlyShape | Output::NgRxFactoryShape, Endpoint::Declaration, Cardinality::UniquePerSlot)
                if super::written_shapes::descriptor_matches(descriptor.output, &descriptor.name) => {}
            (Output::JvmAnnotationClassification(target), Endpoint::Declaration, Cardinality::UniquePerSlot)
                if cfg!(feature = "spring_boot")
                    && descriptor.name == crate::spring_meta::annotations::native_role_slot(target) => {}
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
        let std::collections::btree_map::Entry::Vacant(output) = outputs.entry(name.clone()) else {
            return Err(Error::InvalidDescriptor);
        };
        output.insert(descriptor.output);
        descriptors.insert(name, descriptor);
    }
    for mut rule in package.rules {
        let descriptor = descriptors
            .get(&rule.descriptor)
            .ok_or(Error::InvalidDescriptor)?;
        if rule.descriptor_revision != descriptor.revision
            || !identifier(&rule.id)
            || !ids.insert(rule.id.clone())
            || rule.native_package.is_empty()
            || rule.export.is_empty()
            || rule.claim.is_empty()
        {
            return Err(Error::InvalidRule);
        }
        if rule
            .recognition
            .iter()
            .flatten()
            .any(|condition| {
                let atom = &condition.atom;
                matches!(atom, Atom::ExactVersion(version) if version.is_empty())
                    || atom.written_property().is_some_and(str::is_empty)
                    || !atom.supported_by(descriptor.output, &rule)
            })
        {
            return Err(Error::InvalidRule);
        }
        let property = (descriptor.output == Output::NativePropertyGenericArgument)
            .then(|| super::model::PropertyRecipe::decode(&rule.claim)).flatten();
        if descriptor.output.requires_native_type_identity()
            && !super::model::valid_native_type_rule(&rule, property)
        {
            return Err(Error::InvalidRule);
        }
        #[cfg(feature = "csharp")]
        if let Some(recipe) = property {
            rule.claim = serde_json::to_string(&recipe).map_err(|_| Error::InvalidRule)?;
            endpoints.property_recipes.insert(rule.claim.clone(), recipe);
            for term in rule.recognition.iter().flatten() {
                if let Atom::NativeArity(arity) = term.atom
                    && !term.negated
                {
                    endpoints.property_demands.insert(&rule.export, arity, recipe.argument);
                }
            }
        }
        if descriptor.output == Output::WrittenGenericInvocation {
            let recipe = super::model::WrittenGenericRecipe::decode(&rule.claim).ok_or(Error::InvalidRule)?;
            if !recipe.valid_rule(&rule) {
                return Err(Error::InvalidRule);
            }
            rule.claim = serde_json::to_string(&recipe).map_err(|_| Error::InvalidRule)?;
            #[cfg(feature = "csharp")]
            endpoints.written_generic_recipes.insert(rule.claim.clone(), recipe);
        }
        #[cfg(feature = "typescript")]
        if matches!(descriptor.output, Output::ReactiveFormsShape | Output::FormlyShape | Output::NgRxFactoryShape) {
            endpoints.form_shapes.compile_rule(descriptor.output, &mut rule)?;
        }
        if matches!(descriptor.output, Output::RouteGuardMembership(_) | Output::RouteResolverMembership | Output::RouteProviderMembership | Output::RouteTargetMembership(_)) {
            if rule.native_package != "@angular/router"
                || rule.export != "Routes"
                || !identifier(&rule.claim)
            {
                return Err(Error::InvalidRule);
            }
            endpoints.route_fields.entry(rule.descriptor.clone()).or_default().insert(rule.claim.clone());
        }
        if let Output::JvmAnnotationClassification(target) = descriptor.output {
            if !valid_jvm_scalar_operands(&rule.recognition, |_, _| true) {
                return Err(Error::InvalidRule);
            }
            let recipe = crate::spring_meta::annotations::JvmRoleRecipe::decode(&rule.claim, target)
                .ok_or(Error::InvalidRule)?;
            rule.claim = serde_json::to_string(&recipe).map_err(|_| Error::InvalidRule)?;
            endpoints.jvm_roles.entry(rule.claim.clone()).or_insert(recipe);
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
            if !valid_jvm_endpoint_operands(recipe, &rule.recognition) {
                return Err(Error::InvalidRule);
            }
            if *endpoints
                .targets
                .entry(rule.descriptor.clone())
                .or_insert(recipe.target)
                != recipe.target
            {
                return Err(Error::InvalidRule);
            }
        }
        if descriptor.output == Output::MemberRelationships {
            if rule.native_package != "@angular/core" {
                return Err(Error::InvalidRule);
            }
            let recipe = super::MemberRecipe::decode(&rule.claim).ok_or(Error::InvalidRule)?;
            rule.claim = recipe.canonical_claim().map_err(|_| Error::InvalidRule)?;
            endpoints.members.entry(rule.claim.clone()).or_insert(recipe);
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
