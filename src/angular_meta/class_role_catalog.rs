//! Resolve catalog roles from exact written Angular decorator occurrences.
use super::{
    CORE, ClassKind, DeclarationFacet, DeclarationId, Evidence, Operation, Plan, Refusal,
    Resolution, Resolved, resolve_role_claim, role_evidence,
};

pub(crate) struct RolePackages<'operation, 'native> {
    operation: &'operation Operation<'native>,
    observed: std::collections::BTreeMap<
        DeclarationId,
        Result<crate::semantic_intelligence::typescript::PackageObservation<'native>, Refusal>,
    >,
}

impl<'operation, 'native> RolePackages<'operation, 'native> {
    pub(crate) fn new(operation: &'operation Operation<'native>) -> Self {
        Self {
            operation,
            observed: Default::default(),
        }
    }

    pub(crate) fn observation(
        &mut self,
        endpoint: &DeclarationId,
    ) -> Result<&crate::semantic_intelligence::typescript::PackageObservation<'native>, Refusal>
    {
        self.observed
            .entry(endpoint.clone())
            .or_insert_with(|| {
                crate::semantic_intelligence::typescript::package_observation(
                    self.operation.authority(),
                    endpoint,
                    CORE,
                )
            })
            .as_ref()
            .map_err(|reason| *reason)
    }

    pub(crate) fn observation_count(&self) -> usize {
        self.observed.len()
    }
}

/// Resolve one written decorator with the same catalog and native evidence
/// used by compilation. Observe each demanded field once per occurrence.
#[cfg(test)]
pub(crate) fn resolve_written_role<'a, Claim: Eq>(
    plan: &'a Plan<Claim>,
    packages: &mut RolePackages<'_, '_>,
    owner: &DeclarationId,
    decorator_index: usize,
    observe: impl FnMut(&str, Result<Evidence, Refusal>),
) -> Result<Resolved<'a, Claim>, Refusal> {
    let authority = packages.operation.authority();
    if owner.source != authority.source || owner.source_hash != authority.source_hash {
        return Err(Refusal::DifferentIdentity);
    }
    let index = authority.declaration_facets
        .binary_search_by(|facet| facet.declaration.cmp(owner))
        .map_err(|_| Refusal::MissingProof)?;
    resolve_facet_role(plan, packages, (index, &authority.declaration_facets[index]), decorator_index, observe)
}

pub(crate) fn resolve_facet_role<'a, Claim: Eq>(
    plan: &'a Plan<Claim>,
    packages: &mut RolePackages<'_, '_>,
    (facet_index, facet): (usize, &DeclarationFacet),
    decorator_index: usize,
    mut observe: impl FnMut(&str, Result<Evidence, Refusal>),
) -> Result<Resolved<'a, Claim>, Refusal> {
    use crate::ir::typescript_resolution::declaration_facets::ExpressionValue;

    let operation = packages.operation;
    let authority = operation.authority();
    let owner = &facet.declaration;
    if owner.source != authority.source || owner.source_hash != authority.source_hash {
        return Err(Refusal::DifferentIdentity);
    }
    if !authority
        .declaration_facets
        .get(facet_index)
        .is_some_and(|retained| std::ptr::eq(retained, facet))
    {
        return Err(Refusal::MissingProof);
    }
    let decorator = facet
        .decorators
        .get(decorator_index)
        .ok_or(Refusal::MissingProof)?;
    let endpoint = match &decorator.callee.value {
        ExpressionValue::Reference(Resolution::Resolved(endpoint)) => endpoint,
        ExpressionValue::Reference(Resolution::Ambiguous(_)) => {
            return Err(Refusal::CompetingProof);
        }
        _ => return Err(Refusal::MissingProof),
    };
    let observation = packages.observation(endpoint)?;
    let mut booleans = std::collections::BTreeMap::new();
    resolve_role_claim(plan, endpoint, |atom| {
        role_evidence(
            atom,
            |version| observation.applies(endpoint, version),
            |property| {
                if let Some(observed) = booleans.get(property).copied() {
                    return observed;
                }
                let proof = operation.written_boolean(owner, decorator, property, true);
                observe(property, proof);
                let observed = proof.unwrap_or(Evidence::Unknown);
                booleans.insert(property.to_owned(), observed);
                observed
            },
        )
    })
}

/// Reconcile independently qualified written roles for a single owner.
pub(crate) fn reconcile_owner_roles(
    roles: impl IntoIterator<Item = Result<ClassKind, Refusal>>,
) -> Result<Option<ClassKind>, Refusal> {
    let mut observed = None;
    let mut unresolved = false;
    for role in roles {
        match role {
            Ok(role) => {
                if observed.is_some_and(|known| known != role) {
                    return Err(Refusal::CompetingProof);
                }
                observed = Some(role);
            }
            Err(Refusal::NoApplicableRule) => {}
            Err(Refusal::MissingProof | Refusal::UndeterminedApplicability) => unresolved = true,
            Err(reason) => return Err(reason),
        }
    }
    if unresolved {
        return Err(Refusal::UndeterminedApplicability);
    }
    Ok(observed)
}

