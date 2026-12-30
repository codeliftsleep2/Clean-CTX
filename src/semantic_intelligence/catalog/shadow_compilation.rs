use super::{Refusal, Shadow, TypeScriptAuthority, WorkspaceScope, http};
use crate::ir::typescript_resolution::{
    CompilerOption, ProjectOwnership, shared_acquisition::Operation,
};
use crate::layers::meta::semantic::SemanticEdge;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Default)]
pub(crate) struct InstalledFrameworkRoles {
    pub(crate) angular: Option<crate::angular_meta::class_role_authority::InstalledRolePlan>,
    pub(crate) written_shape_witnesses_current: Option<bool>,
    #[cfg(feature = "csharp")]
    pub(crate) clr: Option<crate::dotnet_meta::semantic::InstalledClrRolePlan>,
    #[cfg(feature = "csharp")]
    pub(crate) clr_digest: Option<[u8; 32]>,
    #[cfg(feature = "csharp")]
    pub(crate) clr_dependencies: Vec<crate::layers::meta::semantic::SemanticDependency>,
}

pub(crate) fn is_role_enrolled(owner: &str) -> bool {
    http::reader()
        .and_then(|reader| reader.projection_scope(owner))
        .is_some()
}

pub(crate) fn is_route_enrolled(owner: &str) -> bool {
    http::reader().is_some_and(|reader| reader.routes_enrolled() && reader.admits(owner))
}

pub(crate) fn is_written_shape_enrolled(owner: &str) -> bool {
    http::reader().is_some_and(|reader| reader.written_shapes_enrolled() && reader.admits(owner))
}

pub(crate) fn is_ngrx_enrolled(owner: &str) -> bool {
    http::reader().is_some_and(|reader| reader.ngrx_enrolled() && reader.admits(owner))
}

/// Restore uses freshly admitted projection plans and exact recorded witnesses.
/// The decoded native capture and semantic configuration cannot confer admission.
pub(crate) fn reprove_angular_projection_snapshot(
    loaded: &mut crate::mcp::compatibility::validator::UntrustedDurableContext,
    path: &Path,
    documents: Option<&crate::pcg::documents::Session>,
) -> Result<(), crate::mcp::compatibility::validator::CompatibilityFailure> {
    use crate::mcp::compatibility::validator::CompatibilityFailure;
    if loaded.compatibility.semantic_config.as_ref().and_then(|identity| identity.angular.as_ref()).is_none() {
        return Ok(());
    }
    let Some(owner) = path.to_str().filter(|owner| is_route_enrolled(owner) || is_written_shape_enrolled(owner)) else {
        return Ok(());
    };
    let installed = installed_role_plan(owner, documents).ok_or(CompatibilityFailure::SemanticDependencyStale)?;
    let expected = installed.compatibility_digest().ok_or(CompatibilityFailure::SemanticDependencyStale)?;
    let persisted = loaded.compatibility.semantic_config.as_ref()
        .and_then(|identity| identity.angular.as_ref())
        .and_then(|identity| identity.class_role_digest);
    if persisted != Some(expected) {
        return Err(CompatibilityFailure::SemanticConfigurationIncompatible);
    }
    let required = installed.written_shapes.iter().flat_map(|forms| &forms.dependencies)
        .chain(installed.routes.iter().flat_map(|routes| &routes.dependencies));
    if !crate::layers::meta::semantic::SemanticDependency::recorded_current(&loaded.semantic_dependencies, required) {
        return Err(CompatibilityFailure::SemanticDependencyStale);
    }
    loaded.authority.angular_written_projection = installed.written_shapes;
    loaded.authority.angular_route_projection = installed.routes;
    Ok(())
}

pub(crate) fn installed_role_plan(
    owner: &str,
    documents: Option<&crate::pcg::documents::Session>,
) -> Option<crate::angular_meta::class_role_authority::InstalledRolePlan> {
    use crate::angular_meta::class_role_authority::{InstalledRouteProjection, InstalledRolePlan};
    let reader = http::reader()?;
    let scope = reader.projection_scope(owner)?.clone();
    let class_enrolled = reader.role_scope(owner).is_some();
    let shadow = reader.pin_qualified(owner).ok();
    let activation = std::cell::OnceCell::new();
    let admit = |authority: &str, contract: &str, available: bool| {
        let shadow = shadow.as_ref()?;
        if !available {
            return None;
        }
        let documents = documents?;
        let started =
            tracing::enabled!(target: "clean_ctx::semantic_angular", tracing::Level::TRACE)
                .then(std::time::Instant::now);
        let result = documents.protected_authority(&shadow.workspace, authority, contract);
        if let Some(started) = started {
            tracing::trace!(
                target: "clean_ctx::semantic_angular",
                owner, catalog_epoch = shadow.active.epoch,
                duration_ns = started.elapsed().as_nanos() as u64,
                admitted = result.as_ref().is_ok_and(Option::is_some),
                authority,
                "Angular role authority lookup"
            );
        }
        let proof = result.ok()??;
        let mut witnesses = activation
            .get_or_init(|| reader.activation_dependencies(shadow))
            .as_ref()?
            .clone();
        witnesses.extend(proof.source_dependencies(&shadow.workspace, contract)?);
        Some((Arc::clone(&shadow.active.plan), witnesses))
    };
    let plan = if class_enrolled {
        admit(
            "AUTH.ANGULAR_CLASS_ROLE_CATALOG",
            "docs/architecture/contracts/angular-class-role-catalog.md",
            shadow.as_ref().is_some_and(|shadow| shadow.active.plan.declares_classification(super::SLOT)),
        )
    } else {
        None
    };
    let projection_admission = std::cell::OnceCell::new();
    let admit_projection = |available: bool| {
        if !available {
            return None;
        }
        projection_admission.get_or_init(|| admit(
            "AUTH.DECLARATIVE_FRAMEWORK_PROJECTION",
            "docs/architecture/contracts/declarative-framework-projection.md",
            true,
        )).clone()
    };
    let member = reader.members_enrolled().then(|| {
        admit_projection(shadow.as_ref().is_some_and(|shadow| shadow.active.plan.member_revision().is_some()))
    });
    let (plan, dependencies) = plan.map_or_else(
        || (None, Vec::new()),
        |(plan, dependencies)| (Some(plan), dependencies),
    );
    let mut member_dependencies = Vec::new();
    let member_plan = member.map(|admission| {
        admission.map(|(plan, witnesses)| {
            member_dependencies = witnesses;
            plan
        })
    });
    let routes = reader.routes_enrolled().then(|| {
        let admitted = admit_projection(shadow.as_ref().is_some_and(|shadow| {
            (reader.guards_enrolled() && shadow.active.plan.route_guard_digest().is_some())
                || (reader.resolvers_enrolled() && shadow.active.plan.route_resolver_revision().is_some())
                || (reader.components_enrolled() && shadow.active.plan.route_component_digest().is_some())
                || (reader.providers_enrolled() && shadow.active.plan.route_provider_revision().is_some())
                || (reader.children_enrolled() && shadow.active.plan.route_target_revision(super::super::RouteTargetRole::LazyChildren).is_some())
        }));
        let (plan, dependencies) = admitted.map_or_else(|| (None, Vec::new()), |(plan, deps)| (Some(plan), deps));
        InstalledRouteProjection { owner: owner.to_owned(), plan, dependencies, guards_enrolled: reader.guards_enrolled(), resolvers_enrolled: reader.resolvers_enrolled(), components_enrolled: reader.components_enrolled(), children_enrolled: reader.children_enrolled(), providers_enrolled: reader.providers_enrolled() }
    });
    let written_shapes = reader.written_shapes_enrolled().then(|| {
        let enrolled = reader.forms_enrolled();
        let admitted = admit_projection(shadow.as_ref().is_some_and(|shadow| {
            shadow.active.plan.form_shape_enrollment().into_iter().zip(enrolled)
                .any(|(available, required)| available && required)
                || (reader.ngrx_enrolled() && shadow.active.plan.ngrx_factory_revision().is_some())
        }));
        let (plan, dependencies) = admitted.map_or_else(|| (None, Vec::new()), |(plan, deps)| (Some(plan), deps));
        crate::angular_meta::form_shapes::InstalledWrittenProjection { owner: owner.to_owned(), enrolled, ngrx_enrolled: reader.ngrx_enrolled(), plan, dependencies }
    });
    Some(InstalledRolePlan {
        plan,
        class_enrolled,
        member_plan,
        scope,
        dependencies,
        member_dependencies,
        routes,
        written_shapes,
    })
}

pub(crate) fn role_compatibility_digest(owner: &str) -> Option<Option<[u8; 32]>> {
    use crate::angular_meta::class_role_authority::{embedded_class_role_digest, embedded_guard_digest, projection_digest};
    let reader = http::reader()?;
    reader.projection_scope(owner)?;
    Some(reader.pin_qualified(owner).ok().and_then(|shadow| {
        let class = if reader.role_scope(owner).is_some() {
            shadow.active.plan.classification_revision(super::SLOT)?.digest
        } else {
            embedded_class_role_digest()
        };
        let member = if reader.members_enrolled() {
            shadow.active.plan.member_revision()?.digest
        } else {
            crate::angular_meta::member_authority::embedded_member_digest()
        };
        let guards = if reader.guards_enrolled() {
            shadow.active.plan.route_guard_digest()?
        } else {
            embedded_guard_digest()
        };
        let resolver = if reader.resolvers_enrolled() {
            Some(shadow.active.plan.route_resolver_revision()?.digest)
        } else {
            None
        };
        let components = if reader.components_enrolled() { Some(shadow.active.plan.route_component_digest()?) } else { None };
        let children = if reader.children_enrolled() { Some(shadow.active.plan.route_target_revision(super::super::RouteTargetRole::LazyChildren)?.digest) } else { None };
        let providers = if reader.providers_enrolled() { Some(shadow.active.plan.route_provider_revision()?.digest) } else { None };
        let base = projection_digest(class, member, guards, resolver, [components, children, providers]);
        super::super::written_shapes::compatibility_digest(base, reader.forms_enrolled(), reader.ngrx_enrolled(), Some(&shadow.active.plan))
    }))
}

/// One admitted shadow snapshot pinned before projecting the compilation.
pub(crate) struct CompilationShadow<'a> {
    shadow: Arc<Shadow>,
    role_revision: super::super::ClassificationRevision,
    owner: PathBuf,
    source_route: PathBuf,
    source_revision: String,
    native_project: Option<(PathBuf, Option<PathBuf>, String)>,
    project_ownership: Option<ProjectOwnership>,
    compiler_version: Option<String>,
    compiler_options: BTreeMap<String, CompilerOption>,
    source_only: bool,
    authorized_roots: &'a [PathBuf],
    project: Option<&'a Path>,
    operation: Option<Arc<Operation>>,
}

impl<'a> CompilationShadow<'a> {
    pub(crate) fn pin(
        authority: &TypeScriptAuthority,
        canonical_owner: &str,
        authorized_roots: &'a [PathBuf],
        project: Option<&'a Path>,
        operation: Option<Arc<Operation>>,
    ) -> Option<Self> {
        // Only the diagnostic comparison consumes this pin. Avoid catalog
        // work when its results cannot be observed.
        if !tracing::enabled!(tracing::Level::DEBUG) {
            return None;
        }
        if authority.source.to_str() != Some(canonical_owner) {
            return None;
        }
        match Self::pin_with_reader(
            http::reader()?,
            authority,
            authorized_roots,
            project,
            operation,
        ) {
            Ok(pin) => Some(pin),
            Err(Refusal::OutsideScope | Refusal::NoApplicableRule) => None,
            Err(reason) => {
                tracing::debug!(?reason, "Angular catalog compilation pin refused");
                None
            }
        }
    }

    pub(super) fn pin_with_reader(
        reader: &super::reload::Reader,
        authority: &TypeScriptAuthority,
        authorized_roots: &'a [PathBuf],
        project: Option<&'a Path>,
        operation: Option<Arc<Operation>>,
    ) -> Result<Self, Refusal> {
        let (root, additional) = authorized_roots
            .split_first()
            .ok_or(Refusal::OutsideScope)?;
        let additional: Vec<_> = additional
            .iter()
            .filter_map(|path| path.to_str().map(str::to_owned))
            .collect();
        let scope = WorkspaceScope::new(root.to_str(), &additional).ok_or(Refusal::OutsideScope)?;
        let owner = authority
            .source
            .to_str()
            .filter(|owner| scope.admits(owner))
            .ok_or(Refusal::OutsideScope)?;
        let shadow = reader.pin_qualified(owner)?;
        let role_revision = shadow
            .active
            .plan
            .classification_revision(super::SLOT)
            .ok_or(Refusal::NoApplicableRule)?;
        Ok(Self {
            shadow,
            role_revision,
            owner: authority.source.clone(),
            source_route: authority.source_route.clone(),
            source_revision: authority.source_hash.clone(),
            native_project: authority.project.clone(),
            project_ownership: authority.project_ownership.clone(),
            compiler_version: authority.compiler_version.clone(),
            compiler_options: authority.compiler_options.clone(),
            source_only: authority.source_only,
            authorized_roots,
            project,
            operation,
        })
    }

    pub(crate) fn compare(
        self,
        authority: &TypeScriptAuthority,
        canonical_owner: &str,
        source: &str,
        edges: &[SemanticEdge],
    ) {
        if self.owner.to_str() != Some(canonical_owner) || !self.matches(authority) {
            tracing::debug!("Semantic catalog shadow skipped: compilation identity changed");
            return;
        }
        let Self {
            shadow,
            role_revision,
            authorized_roots,
            project,
            operation,
            ..
        } = self;
        match shadow.compare_with_acquisition(authority, source, edges, |fields| {
            authority.recapture_with_fields(source, authorized_roots, project, fields, operation)
        }) {
            Ok(result) => tracing::debug!(
                epoch = shadow.active.epoch,
                role_package_revision = ?Some(role_revision.package),
                role_descriptor_revision = ?Some(role_revision.descriptor),
                role_definition_digest = ?Some(role_revision.digest),
                agreed = result.agreed,
                different = result.different,
                unresolved = result.unresolved,
                proved_dispatch_absences = result.proved_dispatch_absences,
                graph_agreed = result.graph_agreed,
                graph_different = result.graph_different,
                graph_unresolved = result.graph_unresolved,
                graph_stale = result.graph_stale,
                competing = result.competing,
                package_observations = result.package_observations,
                literal_observations = result.literal_observations,
                uncovered_literal_demands = result.uncovered_literal_demands,
                recapture_attempted = result.recapture_attempted,
                recapture_admitted = result.recapture_admitted,
                role_occurrence_proofs = result.role_occurrence_proofs,
                non_unique_role_owners = result.non_unique_role_owners,
                role_rule_origins = result.role_rule_origins,
                relationship_agreed = result.relationships.agreed,
                relationship_missing = result.relationships.missing,
                relationship_extra = result.relationships.extra,
                relationship_unresolved = result.relationships.unresolved,
                "Semantic catalog shadow comparison",
            ),
            Err(Refusal::OutsideScope) => {}
            Err(reason) => tracing::debug!(?reason, "Semantic catalog shadow skipped"),
        }
    }

    pub(super) fn matches(&self, authority: &TypeScriptAuthority) -> bool {
        authority.source == self.owner
            && authority.source_route == self.source_route
            && authority.source_hash == self.source_revision
            && authority.project == self.native_project
            && authority.project_ownership == self.project_ownership
            && authority.compiler_version == self.compiler_version
            && authority.compiler_options == self.compiler_options
            && authority.source_only == self.source_only
    }

    #[cfg(test)]
    pub(super) fn epoch(&self) -> u64 {
        self.shadow.active.epoch
    }
}
