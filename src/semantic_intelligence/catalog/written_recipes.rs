//! Written compatibility uses compiled recipes without granting native proof.
use super::{Atom, Evidence, Plan};

impl Plan<String> {
    #[cfg(feature = "angular")]
    pub(crate) fn route_provider_revision(&self) -> Option<super::ClassificationRevision> {
        self.definition_revision(super::ROUTE_PROVIDER_SLOT, super::Output::RouteProviderMembership)
    }
    #[cfg(feature = "angular")]
    pub(crate) fn route_fields(&self, slot: &str) -> impl Iterator<Item = &str> {
        self.route_fields.get(slot).into_iter().flatten().map(String::as_str)
    }
    #[cfg(feature = "angular")]
    pub(crate) fn route_resolver_revision(&self) -> Option<super::ClassificationRevision> {
        self.definition_revision(super::ROUTE_RESOLVER_SLOT, super::Output::RouteResolverMembership)
    }

    #[cfg(feature = "angular")]
    pub(crate) fn route_target_revision(&self, role: super::RouteTargetRole) -> Option<super::ClassificationRevision> {
        self.definition_revision(role.slot(), super::Output::RouteTargetMembership(role))
    }

    #[cfg(feature = "angular")]
    pub(crate) fn route_component_digest(&self) -> Option<[u8; 32]> {
        use super::RouteTargetRole::{EagerComponent, LazyComponent};
        use sha2::{Digest, Sha256};
        let mut digest = Sha256::new();
        let mut present = false;
        for role in [EagerComponent, LazyComponent] {
            if let Some(revision) = self.route_target_revision(role) {
                digest.update([1]);
                digest.update(revision.digest);
                present = true;
            } else {
                digest.update([0]);
            }
        }
        present.then(|| digest.finalize().into())
    }
    #[cfg(feature = "angular")]
    pub(crate) fn written_route_field(&self, package: &str, export: &str, slot: &str, output: super::Output) -> Option<&str> {
        if !matches!(output, super::Output::RouteResolverMembership | super::Output::RouteProviderMembership | super::Output::RouteTargetMembership(_))
            || self.outputs.get(slot) != Some(&output) {
            return None;
        }
        let resolved = self.packages.get(package)?
            .resolve_unique(export, slot, || Ok(|_: &Atom| Evidence::Unknown)).ok()?;
        Some(resolved.primary.claim.as_str())
    }
    #[cfg(feature = "spring_boot")]
    pub(crate) fn written_http_endpoint_recipe(
        &self,
        package: &str,
        annotation: &str,
        slot: &str,
    ) -> Option<&crate::layers::meta::http::EndpointRecipe> {
        if !matches!(self.outputs.get(slot), Some(super::Output::HttpEndpoint { .. })) {
            return None;
        }
        let resolved = self.packages.get(package)?
            .resolve_unique(annotation, slot, || Ok(|_: &Atom| Evidence::Unknown))
            .ok()?;
        self.http_methods.get(&resolved.primary.claim)
    }

    #[cfg(feature = "typescript")]
    pub(crate) fn written_member_recipe(
        &self,
        package: &str,
        export: &str,
    ) -> Option<&super::MemberRecipe> {
        let slot = super::MEMBER_RELATIONSHIP_SLOT;
        if self.outputs.get(slot) != Some(&super::Output::MemberRelationships) {
            return None;
        }
        let resolved = self.packages.get(package)?
            .resolve_unique(export, slot, || Ok(|_: &Atom| Evidence::Unknown))
            .ok()?;
        self.member_recipe(&resolved.primary.claim)
    }

    #[cfg(feature = "spring_boot")]
    pub(crate) fn written_jvm_recipe(
        &self,
        package: &str,
        annotation: &str,
        target: crate::semantic_intelligence::JvmAnnotationTarget,
    ) -> Option<&crate::spring_meta::annotations::JvmRoleRecipe> {
        let slot = crate::spring_meta::annotations::native_role_slot(target);
        if self.outputs.get(slot) != Some(&super::Output::JvmAnnotationClassification(target)) {
            return None;
        }
        let resolved = self.packages.get(package)?
            .resolve_unique(annotation, slot, || Ok(|_: &Atom| Evidence::Unknown))
            .ok()?;
        self.jvm_role_recipe(&resolved.primary.claim)
    }
}
