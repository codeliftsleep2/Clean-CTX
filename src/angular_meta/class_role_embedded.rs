use super::{
    ClassKind, DeclarationFacet, DeclarationId, DecoratorFacet, Refusal, TypeScriptAuthority,
    embedded_role_proof, select_class_decorator,
};
#[cfg(feature = "angular")]
use super::{RolePackages, declaration_facet_role};
use crate::semantic_intelligence::typescript::PackageObservation;

#[cfg(all(test, feature = "angular"))]
#[path = "../tests/angular_meta/class_role_package_reuse.rs"]
mod tests;

#[cfg(feature = "angular")]
#[derive(Clone)]
pub(crate) struct InstalledRolePlan {
    pub(crate) plan: Option<std::sync::Arc<super::Plan<String>>>,
    pub(crate) class_enrolled: bool,
    pub(crate) member_plan: Option<Option<std::sync::Arc<super::Plan<String>>>>,
    pub(crate) scope: crate::workspace::scope::WorkspaceScope,
    pub(crate) dependencies: Vec<crate::layers::meta::semantic::SemanticDependency>,
    pub(crate) member_dependencies: Vec<crate::layers::meta::semantic::SemanticDependency>,
}

#[cfg(feature = "angular")]
impl InstalledRolePlan {
    pub(crate) fn current_member_plan(&self) -> Option<Option<&super::Plan<String>>> {
        self.member_plan.as_ref().map(|plan| {
            plan.as_deref().filter(|_| {
                crate::layers::meta::semantic::SemanticDependency::all_current(&self.member_dependencies)
            })
        })
    }

    pub(crate) fn compatibility_digest(&self) -> Option<[u8; 32]> {
        let class = if self.class_enrolled {
            self.plan.as_ref()?.classification_revision(super::SLOT)?.digest
        } else {
            super::embedded_class_role_digest()
        };
        let member = match &self.member_plan {
            Some(plan) => plan.as_ref()?.member_revision()?.digest,
            None => crate::angular_meta::member_authority::embedded_member_digest(),
        };
        Some(super::projection_digest(class, member))
    }

    fn admits(&self, id: &DeclarationId) -> bool {
        self.class_enrolled && id.source
            .to_str()
            .is_none_or(|owner| self.scope.admits(owner))
    }

    pub(crate) fn uncovered_fields(
        &self,
        authority: &TypeScriptAuthority,
        source: &str,
    ) -> std::collections::BTreeSet<String> {
        use crate::semantic_intelligence::typescript::Operation;
        let mut fields = std::collections::BTreeSet::new();
        let Some(plan) = self.plan.as_ref().filter(|_| self.class_enrolled) else {
            return fields;
        };
        let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
        let uncovered: std::collections::BTreeSet<&str> = plan
            .role_fields
            .iter()
            .map(String::as_str)
            .filter(|field| !authority.covers_acquisition(generation, &[*field], &[]))
            .collect();
        if uncovered.is_empty() {
            return fields;
        }
        let Ok(operation) = Operation::open(authority, source, generation, Some(&self.scope))
        else {
            return fields;
        };
        let mut packages = RolePackages::new(&operation);
        for (index, facet) in authority.declaration_facets.iter().enumerate() {
            if facet.declaration.source == authority.source
                && facet.declaration.source_hash == authority.source_hash
            {
                packages.select_owner(
                    plan,
                    (index, facet),
                    |_| false,
                    |property, proof| {
                        if proof == Err(Refusal::MissingProof) && uncovered.contains(property) {
                            fields.insert(property.to_owned());
                        }
                    },
                );
            }
        }
        fields
    }
}

type EndpointProof<'a> = (ClassKind, PackageObservation<'a>);
type ClassSelection<'a> = Result<Option<(&'a DecoratorFacet, ClassKind)>, Refusal>;

pub(crate) struct RoleEvidence<'a> {
    pub(super) authority: &'a TypeScriptAuthority,
    endpoints: std::collections::BTreeMap<DeclarationId, Result<EndpointProof<'a>, Refusal>>,
    selections: std::collections::BTreeMap<DeclarationId, ClassSelection<'a>>,
    #[cfg(feature = "angular")]
    installed: Option<InstalledRolePlan>,
    #[cfg(feature = "angular")]
    installed_packages: Option<RolePackages<'a>>,
    #[cfg(feature = "angular")]
    installed_current: bool,
    #[cfg(feature = "angular")]
    declarations: std::collections::BTreeMap<DeclarationId, Option<ClassKind>>,
    #[cfg(feature = "angular")]
    standalone: std::collections::BTreeMap<DeclarationId, Option<bool>>,
}

impl<'a> RoleEvidence<'a> {
    pub(super) fn new(authority: &'a TypeScriptAuthority) -> Self {
        Self {
            authority,
            endpoints: Default::default(),
            selections: Default::default(),
            #[cfg(feature = "angular")]
            installed: None,
            #[cfg(feature = "angular")]
            installed_packages: None,
            #[cfg(feature = "angular")]
            installed_current: false,
            #[cfg(feature = "angular")]
            declarations: Default::default(),
            #[cfg(feature = "angular")]
            standalone: Default::default(),
        }
    }

    #[cfg(feature = "angular")]
    pub(super) fn install(&mut self, plan: InstalledRolePlan) {
        self.installed_current = plan.class_enrolled && plan.plan.is_some()
            && crate::layers::meta::semantic::SemanticDependency::all_current(&plan.dependencies);
        self.installed = Some(plan);
    }

    #[cfg(feature = "angular")]
    pub(super) fn bind_operation(&mut self, operation: &super::Operation<'a>) {
        if self.installed_current && self.installed_packages.is_none() {
            self.installed_packages = Some(RolePackages::new(operation));
        }
    }

    pub(super) fn endpoint(&mut self, endpoint: &DeclarationId) -> Result<ClassKind, Refusal> {
        self.endpoint_proof(endpoint).map(|(kind, _)| *kind)
    }

    pub(super) fn select(&mut self, owner: &'a DeclarationFacet) -> ClassSelection<'a> {
        if let Some(selected) = self.selections.get(&owner.declaration) {
            return *selected;
        }
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|work| {
            work.angular_class_decorator_selections += 1;
        });
        let selected = self.select_authorized(owner);
        self.selections.insert(owner.declaration.clone(), selected);
        selected
    }

    fn select_authorized(&mut self, owner: &'a DeclarationFacet) -> ClassSelection<'a> {
        #[cfg(feature = "angular")]
        if let Some(installed) = self
            .installed
            .as_ref()
            .filter(|plan| plan.admits(&owner.declaration))
        {
            let packages = self
                .installed_packages
                .as_mut()
                .ok_or(Refusal::MissingProof)?;
            let index = self
                .authority
                .declaration_facet_index(&owner.declaration)
                .ok_or(Refusal::MissingProof)?;
            let plan = installed.plan.as_ref().ok_or(Refusal::MissingProof)?;
            let selection = packages.select_owner(plan, (index, owner), |_| false, |_, _| {});
            return match selection.role {
                Ok(None) if !selection.complete_occurrences => Err(Refusal::MissingProof),
                role => role,
            };
        }
        select_class_decorator(owner, |endpoint| self.endpoint(endpoint))
    }

    fn endpoint_proof(&mut self, endpoint: &DeclarationId) -> Result<&EndpointProof<'a>, Refusal> {
        #[cfg(feature = "angular")]
        let installed_packages = &mut self.installed_packages;
        self.endpoints
            .entry(endpoint.clone())
            .or_insert_with(|| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|work| {
                    work.angular_embedded_dispatches += 1
                });
                #[cfg(feature = "angular")]
                if let Some(packages) = installed_packages {
                    let proof = *packages.observation(endpoint)?;
                    let role = super::classify_embedded_role(endpoint, &proof)?;
                    return Ok((role, proof));
                }
                embedded_role_proof(self.authority, endpoint)
            })
            .as_ref()
            .map_err(|reason| *reason)
    }

    #[cfg(feature = "angular")]
    pub(crate) fn package_version(&mut self, endpoint: &DeclarationId) -> Option<&'a str> {
        if let Some(packages) = &mut self.installed_packages {
            return packages
                .observation(endpoint)
                .ok()
                .map(|proof| proof.version());
        }
        self.endpoint_proof(endpoint)
            .ok()
            .map(|(_, proof)| proof.version())
    }

    #[cfg(feature = "angular")]
    pub(crate) fn declaration(&mut self, id: &DeclarationId) -> Option<ClassKind> {
        if let Some(role) = self.declarations.get(id) {
            return *role;
        }
        let authority = self.authority;
        let role = authority.declaration_facet(id).and_then(|facet| {
            if self.installed.as_ref().is_some_and(|plan| plan.admits(id)) {
                self.select(facet).ok().flatten().map(|(_, role)| role)
            } else {
                declaration_facet_role(facet, |endpoint| self.endpoint(endpoint))
            }
        });
        self.declarations.insert(id.clone(), role);
        role
    }

    #[cfg(feature = "angular")]
    pub(crate) fn standalone_from_fields(
        &mut self,
        id: &DeclarationId,
        evaluate: impl FnOnce(&mut Self) -> Option<bool>,
    ) -> Option<bool> {
        if let Some(eligible) = self.standalone.get(id) {
            return *eligible;
        }
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|work| {
            work.angular_standalone_eligibility_evaluations += 1;
        });
        let eligible = evaluate(self);
        self.standalone.insert(id.clone(), eligible);
        eligible
    }

    #[cfg(feature = "angular")]
    pub(crate) fn standalone(&mut self, id: &DeclarationId) -> Option<bool> {
        self.standalone_from_fields(id, |cache| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|work| {
                work.angular_standalone_target_evaluations += 1;
            });
            let authority = cache.authority;
            let facet = authority.declaration_facet(id)?;
            let (decorator, kind) = cache.select(facet).ok().flatten()?;
            super::super::module_metadata::standalone::eligible_decorator(
                authority,
                decorator,
                kind,
                |api| cache.package_version(api),
            )
        })
    }
}
