use super::{
    ClassKind, DeclarationFacet, DeclarationId, DecoratorFacet, Refusal, TypeScriptAuthority,
    embedded_endpoint, embedded_role_proof, select_class_decorator,
};
#[cfg(feature = "angular")]
use super::declaration_facet_role;
use crate::semantic_intelligence::typescript::PackageObservation;

type EndpointProof<'a> = (ClassKind, PackageObservation<'a>);
type ClassSelection<'a> = Result<Option<(&'a DecoratorFacet, ClassKind)>, Refusal>;

pub(crate) struct EmbeddedRoles<'a> {
    pub(super) authority: &'a TypeScriptAuthority,
    endpoints: std::collections::BTreeMap<DeclarationId, Result<EndpointProof<'a>, Refusal>>,
    selections: std::collections::BTreeMap<DeclarationId, ClassSelection<'a>>,
    #[cfg(feature = "angular")]
    declarations: std::collections::BTreeMap<DeclarationId, Option<ClassKind>>,
    #[cfg(feature = "angular")]
    standalone: std::collections::BTreeMap<DeclarationId, Option<bool>>,
}

impl<'a> EmbeddedRoles<'a> {
    pub(super) fn new(authority: &'a TypeScriptAuthority) -> Self {
        Self {
            authority,
            endpoints: Default::default(),
            selections: Default::default(),
            #[cfg(feature = "angular")]
            declarations: Default::default(),
            #[cfg(feature = "angular")]
            standalone: Default::default(),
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
        let selected = select_class_decorator(owner, |_, resolution| {
            self.endpoint(embedded_endpoint(resolution)?)
        });
        self.selections.insert(owner.declaration.clone(), selected);
        selected
    }

    fn endpoint_proof(&mut self, endpoint: &DeclarationId) -> Result<&EndpointProof<'a>, Refusal> {
        self.endpoints
            .entry(endpoint.clone())
            .or_insert_with(|| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|work| {
                    work.angular_embedded_dispatches += 1
                });
                embedded_role_proof(self.authority, endpoint)
            })
            .as_ref()
            .map_err(|reason| *reason)
    }

    #[cfg(feature = "angular")]
    pub(crate) fn package_version(&mut self, endpoint: &DeclarationId) -> Option<&'a str> {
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
        let role = authority
            .declaration_facet(id)
            .and_then(|facet| declaration_facet_role(facet, |endpoint| self.endpoint(endpoint)));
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
        if let Some(eligible) = self.standalone.get(id) {
            return *eligible;
        }
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|work| {
            work.angular_standalone_target_evaluations += 1;
        });
        self.standalone_from_fields(id, |cache| {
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
