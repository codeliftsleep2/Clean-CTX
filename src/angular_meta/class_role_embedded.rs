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
    pub(crate) routes: Option<InstalledRouteProjection>,
    pub(crate) written_shapes: Option<super::super::form_shapes::InstalledWrittenProjection>,
}

/// Operation-pinned projection knowledge and its current admission witnesses.
/// An enrolled but unavailable plan is represented by an empty plan.
#[cfg(feature = "angular")]
#[derive(Clone)]
pub(crate) struct InstalledRouteProjection {
    pub(crate) owner: String,
    pub(crate) guards_enrolled: bool,
    pub(crate) resolvers_enrolled: bool,
    pub(crate) components_enrolled: bool,
    pub(crate) children_enrolled: bool,
    pub(crate) providers_enrolled: bool,
    pub(crate) plan: Option<std::sync::Arc<super::Plan<String>>>,
    pub(crate) dependencies: Vec<crate::layers::meta::semantic::SemanticDependency>,
}

#[cfg(feature = "angular")]
impl std::fmt::Debug for InstalledRouteProjection {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("InstalledRouteProjection")
            .field("owner", &self.owner)
            .field("guards_enrolled", &self.guards_enrolled)
            .field("resolvers_enrolled", &self.resolvers_enrolled)
            .field("components_enrolled", &self.components_enrolled)
            .field("children_enrolled", &self.children_enrolled)
            .field("has_plan", &self.plan.is_some())
            .field("dependencies", &self.dependencies)
            .finish()
    }
}

#[cfg(feature = "angular")]
impl InstalledRouteProjection {
    pub(crate) fn owns_relation(&self, relation: crate::layers::meta::semantic::SemanticRelation) -> bool {
        (self.guards_enrolled && crate::semantic_intelligence::catalog::RouteGuardRole::contains_relation(relation))
            || (self.resolvers_enrolled && relation == crate::layers::meta::semantic::SemanticRelation::ResolvedBy)
            || (self.components_enrolled && relation == crate::layers::meta::semantic::SemanticRelation::RouteMapsTo)
            || (self.children_enrolled && relation == crate::layers::meta::semantic::SemanticRelation::LoadsChildren)
    }

    pub(crate) fn current_for(&self, authority: &TypeScriptAuthority) -> Option<&super::Plan<String>> {
        self.plan.as_deref().filter(|_| {
            authority.source.to_str().is_some_and(|source| {
                crate::dictionary::path::canonical_identity_key(source)
                    == crate::dictionary::path::canonical_identity_key(&self.owner)
            }) && crate::layers::meta::semantic::SemanticDependency::all_current(&self.dependencies)
        })
    }
}

#[cfg(feature = "angular")]
impl InstalledRolePlan {
    /// Bind a workspace-scoped admitted plan to one exact production owner.
    /// The immutable plan and admission witnesses are shared across compatible
    /// owners; the route replay carrier must never retain another job's owner.
    pub(crate) fn for_owner(&self, owner: &str) -> Option<Self> {
        if !self.scope.admits(owner) {
            return None;
        }
        let mut bound = self.clone();
        if let Some(routes) = &mut bound.routes {
            routes.owner = owner.to_owned();
        }
        if let Some(forms) = &mut bound.written_shapes {
            forms.owner = owner.to_owned();
        }
        Some(bound)
    }

    fn current_class_plan(&self) -> Option<&super::Plan<String>> {
        self.plan.as_deref().filter(|_| {
            self.class_enrolled
                && crate::layers::meta::semantic::SemanticDependency::all_current(&self.dependencies)
        })
    }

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
        let guards = match self.routes.as_ref().filter(|routes| routes.guards_enrolled) {
            Some(routes) => routes.plan.as_ref()?.route_guard_digest()?,
            None => super::embedded_guard_digest(),
        };
        let resolver = match self.routes.as_ref().filter(|routes| routes.resolvers_enrolled) {
            Some(routes) => Some(routes.plan.as_ref()?.route_resolver_revision()?.digest),
            None => None,
        };
        let components = match self.routes.as_ref().filter(|routes| routes.components_enrolled) {
            Some(routes) => Some(routes.plan.as_ref()?.route_component_digest()?),
            None => None,
        };
        let children = match self.routes.as_ref().filter(|routes| routes.children_enrolled) {
            Some(routes) => Some(routes.plan.as_ref()?.route_target_revision(crate::semantic_intelligence::catalog::RouteTargetRole::LazyChildren)?.digest),
            None => None,
        };
        let providers = match self.routes.as_ref().filter(|routes| routes.providers_enrolled) {
            Some(routes) => Some(routes.plan.as_ref()?.route_provider_revision()?.digest),
            None => None,
        };
        let base = super::projection_digest(class, member, guards, resolver, [components, children, providers]);
        let (enrolled, ngrx_enrolled, plan) = self.written_shapes.as_ref().map_or(([false; 2], false, None), |forms| {
            (forms.enrolled, forms.ngrx_enrolled, forms.plan.as_deref())
        });
        crate::semantic_intelligence::catalog::written_shapes::compatibility_digest(base, enrolled, ngrx_enrolled, plan)
    }

    fn admits(&self, id: &DeclarationId) -> bool {
        self.class_enrolled && id.source
            .to_str()
            .is_none_or(|owner| self.scope.admits(owner))
    }

    #[cfg(test)]
    pub(crate) fn uncovered_fields(
        &self,
        authority: &TypeScriptAuthority,
        source: &str,
    ) -> std::collections::BTreeSet<String> {
        self.uncovered_projection_fields(authority, source).ordinary
    }

    pub(crate) fn uncovered_projection_fields(
        &self,
        authority: &TypeScriptAuthority,
        source: &str,
    ) -> super::super::route_objects::ProjectionFieldDemands {
        use crate::semantic_intelligence::typescript::Operation;
        use super::super::route_objects::{ProjectionFieldDemands, uncovered_route_slots, resolve_uncovered_route_fields};
        let mut fields = ProjectionFieldDemands::default();
        let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
        let class_plan = self.current_class_plan();
        let route_demands = self.routes.as_ref().and_then(|routes| {
            let plan = routes.current_for(authority)?;
            let demands = uncovered_route_slots(authority, plan, routes);
            (!demands.is_empty()).then_some((plan, demands))
        });
        let uncovered: std::collections::BTreeSet<&str> = class_plan.into_iter()
            .flat_map(|plan| &plan.role_fields)
            .map(String::as_str)
            .filter(|field| !authority.covers_acquisition(generation, &[*field], &[]))
            .collect();
        if uncovered.is_empty() && route_demands.is_none() {
            return fields;
        }
        let Ok(operation) = Operation::open(authority, source, generation, Some(&self.scope)) else {
            return fields;
        };
        if let Some((plan, demands)) = route_demands {
            resolve_uncovered_route_fields(authority, plan, &demands, &mut fields);
        }
        let Some(plan) = class_plan else {
            return fields;
        };
        if uncovered.is_empty() {
            return fields;
        }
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
                            fields.ordinary.insert(property.to_owned());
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
    pub(crate) fn new(authority: &'a TypeScriptAuthority) -> Self {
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
        self.installed_current = plan.current_class_plan().is_some();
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

    pub(crate) fn select(&mut self, owner: &'a DeclarationFacet) -> ClassSelection<'a> {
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
                id,
                decorator,
                kind,
                |api| cache.package_version(api),
            )
        })
    }
}
