//! Written compatibility uses compiled recipes without granting native proof.
use super::{Atom, Evidence, Plan};

impl Plan<String> {
    #[cfg(all(feature = "angular", feature = "spring_boot"))]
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

    #[cfg(all(feature = "angular", feature = "spring_boot"))]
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
