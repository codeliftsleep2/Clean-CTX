//! Resolve catalog roles from exact written Angular decorator occurrences.
use super::{
    CORE, ClassKind, DeclarationFacet, DeclarationId, DecoratorFacet, Evidence, Operation, Plan,
    Refusal, Resolution, Resolved, SLOT, is_embedded_dispatch, resolve_role_claim, role_evidence,
};

type WrittenRole<'a> = Result<Option<(&'a DecoratorFacet, ClassKind)>, Refusal>;

pub(crate) struct OwnerSelection<'a> {
    pub(crate) role: WrittenRole<'a>,
    pub(crate) occurrences: usize,
    pub(crate) origins: usize,
    pub(crate) duplicated: bool,
    pub(crate) complete_occurrences: bool,
    pub(crate) absent_dispatches: usize,
    pub(crate) proved_role_absence: bool,
}

pub(crate) struct RolePackages<'native> {
    operation: Operation<'native>,
    retained_sources: Option<std::collections::HashSet<(&'native std::path::Path, &'native str)>>,
    observed: std::collections::BTreeMap<
        DeclarationId,
        Result<crate::semantic_intelligence::typescript::PackageObservation<'native>, Refusal>,
    >,
}

impl<'native> RolePackages<'native> {
    pub(crate) fn new(operation: &Operation<'native>) -> Self {
        Self {
            operation: *operation,
            retained_sources: None,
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

    pub(crate) fn select_owner<'a>(
        &mut self,
        plan: &Plan<String>,
        (facet_index, owner): (usize, &'a DeclarationFacet),
        mut known_predecessor: impl FnMut(&DeclarationId) -> bool,
        mut observe: impl FnMut(&str, Result<Evidence, Refusal>),
    ) -> OwnerSelection<'a> {
        use crate::ir::typescript_resolution::declaration_facets::ExpressionValue;
        let mut occurrences = 0;
        let mut origins = 0;
        let mut complete_occurrences = true;
        let mut absent_dispatches = 0;
        let mut proved_role_absence = false;
        let declares_roles = plan.declares_classification(SLOT);
        let native_owner = self.admits_owner(&owner.declaration);
        let results = owner
            .decorators
            .iter()
            .enumerate()
            .filter_map(|(index, decorator)| {
                let endpoint = match &decorator.callee.value {
                    ExpressionValue::Reference(Resolution::Resolved(endpoint)) => endpoint,
                    ExpressionValue::Reference(Resolution::Ambiguous(candidates))
                        if candidates.iter().any(|candidate| {
                            plan.contains_slot(CORE, &candidate.name, SLOT)
                                || declares_roles && is_embedded_dispatch(&candidate.name)
                        }) =>
                    {
                        return Some(Err(Refusal::CompetingProof));
                    }
                    _ => {
                        complete_occurrences = false;
                        return None;
                    }
                };
                if !plan.contains_slot(CORE, &endpoint.name, SLOT) {
                    if declares_roles && known_predecessor(endpoint) {
                        absent_dispatches += 1;
                        proved_role_absence = true;
                    }
                    return None;
                }
                Some(
                    native_owner
                        .and_then(|()| {
                            resolve_bound_facet_role(
                                plan,
                                self,
                                (facet_index, owner),
                                index,
                                &mut observe,
                            )
                        })
                        .inspect_err(|reason| {
                            if *reason == Refusal::NoApplicableRule && known_predecessor(endpoint) {
                                proved_role_absence = true;
                            }
                        })
                        .and_then(|resolved| {
                            let (claim, retained_origins) = resolved.into_parts();
                            let role = ClassKind::from_claim(claim)
                                .ok_or(Refusal::UndeterminedApplicability)?;
                            occurrences += 1;
                            origins += retained_origins.count();
                            Ok((decorator, role))
                        }),
                )
            });
        let (role, duplicated) = reconcile_written_owner(results);
        OwnerSelection {
            role,
            occurrences,
            origins,
            duplicated,
            complete_occurrences,
            absent_dispatches,
            proved_role_absence,
        }
    }

    fn admits_owner(&mut self, owner: &DeclarationId) -> Result<(), Refusal> {
        let authority = self.operation.authority();
        let exact = if owner.source == authority.source {
            owner.source_hash == authority.source_hash
        } else {
            let sources = self.retained_sources.get_or_insert_with(|| {
                authority
                    .witnesses
                    .iter()
                    .filter_map(|witness| match witness {
                        super::Witness::Content { path, hash } => {
                            Some((path.as_path(), hash.as_str()))
                        }
                        _ => None,
                    })
                    .collect()
            });
            sources.contains(&(owner.source.as_path(), owner.source_hash.as_str()))
        };
        exact.then_some(()).ok_or(Refusal::DifferentIdentity)
    }
}

/// Resolve one written decorator with the same catalog and native evidence
/// used by compilation. Observe each demanded field once per occurrence.
#[cfg(test)]
pub(crate) fn resolve_written_role<'a, Claim: Eq>(
    plan: &'a Plan<Claim>,
    packages: &mut RolePackages<'_>,
    owner: &DeclarationId,
    decorator_index: usize,
    observe: impl FnMut(&str, Result<Evidence, Refusal>),
) -> Result<Resolved<'a, Claim>, Refusal> {
    let authority = packages.operation.authority();
    if owner.source != authority.source || owner.source_hash != authority.source_hash {
        return Err(Refusal::DifferentIdentity);
    }
    let index = authority
        .declaration_facets
        .binary_search_by(|facet| facet.declaration.cmp(owner))
        .map_err(|_| Refusal::MissingProof)?;
    resolve_facet_role(
        plan,
        packages,
        (index, &authority.declaration_facets[index]),
        decorator_index,
        observe,
    )
}

#[cfg(test)]
pub(crate) fn resolve_facet_role<'a, Claim: Eq>(
    plan: &'a Plan<Claim>,
    packages: &mut RolePackages<'_>,
    (facet_index, facet): (usize, &DeclarationFacet),
    decorator_index: usize,
    observe: impl FnMut(&str, Result<Evidence, Refusal>),
) -> Result<Resolved<'a, Claim>, Refusal> {
    let authority = packages.operation.authority();
    if facet.declaration.source != authority.source
        || facet.declaration.source_hash != authority.source_hash
    {
        return Err(Refusal::DifferentIdentity);
    }
    resolve_bound_facet_role(
        plan,
        packages,
        (facet_index, facet),
        decorator_index,
        observe,
    )
}

fn resolve_bound_facet_role<'a, Claim: Eq>(
    plan: &'a Plan<Claim>,
    packages: &mut RolePackages<'_>,
    (facet_index, facet): (usize, &DeclarationFacet),
    decorator_index: usize,
    mut observe: impl FnMut(&str, Result<Evidence, Refusal>),
) -> Result<Resolved<'a, Claim>, Refusal> {
    use crate::ir::typescript_resolution::declaration_facets::ExpressionValue;

    let operation = packages.operation;
    let authority = operation.authority();
    let owner = &facet.declaration;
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

/// Select the one written occurrence that can own role-dependent metadata.
/// Equivalent catalog rules have already been coalesced by the evaluator.
fn reconcile_written_owner<'a>(
    roles: impl IntoIterator<Item = Result<(&'a super::DecoratorFacet, ClassKind), Refusal>>,
) -> (WrittenRole<'a>, bool) {
    let mut written = None;
    let mut duplicate = false;
    let role = reconcile_owner_roles(roles.into_iter().map(|result| {
        result.map(|(decorator, role)| {
            duplicate |= written.replace(decorator).is_some();
            role
        })
    }));
    match role {
        Ok(Some(_)) if duplicate => (Err(Refusal::CompetingProof), true),
        result => (result.map(|role| written.zip(role)), false),
    }
}
