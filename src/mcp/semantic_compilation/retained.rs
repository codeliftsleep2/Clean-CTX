//! Typed payload carried with an existing source-owned semantic generation.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct RetainedAuthority {
    #[cfg(all(feature = "angular", feature = "csharp"))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) mvc_actions:
        Option<crate::semantic_intelligence::catalog::shadow::http::MvcActionSnapshot>,
    /// Set only by live C# reconciliation after checking the pinned authority.
    /// Decoding claims cannot confer currentness.
    #[cfg(all(feature = "angular", feature = "csharp"))]
    #[serde(skip)]
    pub(crate) mvc_actions_reproved: bool,
    /// The selected installed plan digest, or an explicitly withheld plan.
    /// SQLite records it in the existing semantic configuration identity.
    #[cfg(feature = "angular")]
    #[serde(skip)]
    pub angular_role_digest: Option<Option<[u8; 32]>>,
    #[cfg(feature = "angular")]
    #[serde(skip)]
    pub(crate) angular_route_projection: Option<crate::angular_meta::class_role_authority::InstalledRouteProjection>,
    #[cfg(feature = "angular")]
    #[serde(skip)]
    pub(crate) angular_written_projection: Option<crate::angular_meta::form_shapes::InstalledWrittenProjection>,
    #[cfg(all(feature = "angular", feature = "csharp"))]
    #[serde(skip)]
    pub(crate) clr_role_digest: Option<[u8; 32]>,
    // None: unbound scope; Some(false): checked outside this producer scope;
    // Some(true): the actual configured evaluation requires the collection.
    // Rebind after decoding; never infer this from a conservative producer hint.
    #[serde(skip)]
    pub resolver_registration_scope: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolver_registrations:
        Option<crate::layers::meta::resolver_registrations::ResolverRegistrations>,
    #[cfg(feature = "typescript")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typescript_authority: Option<crate::ir::typescript_resolution::TypeScriptAuthority>,
}

impl std::fmt::Debug for RetainedAuthority {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut value = formatter.debug_struct("RetainedAuthority");
        value
            .field(
                "resolver_registration_scope",
                &self.resolver_registration_scope,
            )
            .field("resolver_registrations", &self.resolver_registrations);
        #[cfg(feature = "typescript")]
        value.field("typescript_authority", &self.typescript_authority);
        #[cfg(all(feature = "angular", feature = "csharp"))]
        if let Some(actions) = &self.mvc_actions {
            value.field("mvc_actions", actions);
        }
        #[cfg(feature = "angular")]
        if let Some(digest) = self.angular_role_digest {
            value.field("angular_role_digest", &digest);
        }
        #[cfg(all(feature = "angular", feature = "csharp"))]
        if let Some(digest) = self.clr_role_digest {
            value.field("clr_role_digest", &digest);
        }
        value.finish()
    }
}

impl RetainedAuthority {
    /// Existing subset relationship API; no complete registration requirement.
    pub(crate) fn admits_relation_evidence(
        &self,
        edges: &[crate::layers::meta::semantic::SemanticEdge],
    ) -> bool {
        #[cfg(feature = "typescript")]
        if let Some(authority) = &self.typescript_authority {
            return authority.admits_projection_with_routes(edges, None, false,
                #[cfg(feature = "angular")]
                (self.angular_route_projection.as_ref(), false),
            );
        }
        #[cfg(feature = "angular")]
        if self.angular_route_projection.as_ref().is_some_and(|routes| edges.iter().any(|edge| routes.owns_relation(edge.relation))) {
            return false;
        }
        edges.iter().all(|edge| {
            !matches!(
                edge.subject.entity_type,
                "ApplicationBootstrap" | "RouterInstallation"
            ) && !matches!(
                edge.relation,
                crate::layers::meta::semantic::SemanticRelation::DeclaresBootstrapRoot
                    | crate::layers::meta::semantic::SemanticRelation::DeclaresBootstrapModule
                    | crate::layers::meta::semantic::SemanticRelation::UsesApplicationConfig
                    | crate::layers::meta::semantic::SemanticRelation::IncludesApplicationConfig
                    | crate::layers::meta::semantic::SemanticRelation::ProvidesRouteConfig
            ) && edge.relation
                != crate::layers::meta::semantic::SemanticRelation::ProviderUsesExisting
                && edge.relation
                    != crate::layers::meta::semantic::SemanticRelation::RegistersViewProvider
                && edge.subject.canonical.is_none()
                && edge.object.canonical.is_none()
        })
    }

    /// Complete produced payload admission, with applicability from current config.
    pub(crate) fn admits_semantic_projection(
        &self,
        edges: &[crate::layers::meta::semantic::SemanticEdge],
        registrations_enabled: bool,
    ) -> bool {
        if self.resolver_registrations.is_some() && self.resolver_registration_scope != Some(true) {
            return false;
        }
        if !registrations_enabled {
            #[cfg(feature = "angular")]
            if self.angular_route_projection.as_ref().is_some_and(|routes| edges.iter().any(|edge| routes.owns_relation(edge.relation))) {
                return false;
            }
            if self.resolver_registration_scope == Some(true) || self.resolver_registrations.is_some() {
                return false;
            }
        }
        if self.resolver_registration_scope == Some(true) && self.resolver_registrations.is_none() {
            return false;
        }
        #[cfg(feature = "typescript")]
        if let Some(authority) = &self.typescript_authority {
            return authority.admits_projection_with_routes(
                edges,
                self.resolver_registrations.as_ref(),
                self.resolver_registration_scope == Some(true),
                #[cfg(feature = "angular")]
                (self.angular_route_projection.as_ref(), true),
            );
        }
        self.resolver_registration_scope != Some(true)
            && self.resolver_registrations.is_none()
            && self.admits_relation_evidence(edges)
    }

    pub(crate) fn is_current(&self, source_hash: &str) -> bool {
        self.is_current_with_dependencies(source_hash, &[])
    }

    pub(crate) fn is_current_with_dependencies(
        &self,
        source_hash: &str,
        dependencies: &[crate::layers::meta::semantic::SemanticDependency],
    ) -> bool {
        use crate::layers::meta::semantic::SemanticDependency;
        let revisions = dependencies.iter().map(SemanticDependency::revision);
        #[cfg(feature = "angular")]
        let revisions = self.angular_route_projection.iter().flat_map(|routes| &routes.dependencies)
            .chain(self.angular_written_projection.iter().flat_map(|forms| &forms.dependencies))
            .map(SemanticDependency::revision)
            .chain(revisions);
        if !SemanticDependency::revisions_current(revisions) {
            return false;
        }
        #[cfg(all(feature = "angular", feature = "csharp"))]
        if self.mvc_actions.is_some() && !self.mvc_actions_reproved {
            return false;
        }
        #[cfg(feature = "typescript")]
        if let Some(authority) = &self.typescript_authority {
            return authority.source_hash == source_hash
                && authority.capture_current
                && authority.disposition.is_none()
                && crate::ir::typescript_resolution::Witness::all_current(&authority.witnesses);
        }
        let _ = source_hash;
        true
    }
}
