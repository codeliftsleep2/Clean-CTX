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

pub(crate) fn is_role_enrolled(owner: &str) -> bool {
    http::reader()
        .and_then(|reader| reader.role_scope(owner))
        .is_some()
}

pub(crate) fn installed_role_plan(
    owner: &str,
    documents: Option<&crate::pcg::documents::Session>,
) -> Option<crate::angular_meta::class_role_authority::InstalledRolePlan> {
    use crate::angular_meta::class_role_authority::InstalledRolePlan;
    const AUTHORITY: &str = "AUTH.ANGULAR_CLASS_ROLE_CATALOG";
    const CONTRACT: &str = "docs/architecture/contracts/angular-class-role-catalog.md";
    let reader = http::reader()?;
    let scope = reader.role_scope(owner)?.clone();
    let authorized = (|| {
        let shadow = reader.pin_qualified(owner).ok()?;
        shadow.active.plan.classification_revision(super::SLOT)?;
        let documents = documents?;
        let started =
            tracing::enabled!(target: "clean_ctx::semantic_angular", tracing::Level::TRACE)
                .then(std::time::Instant::now);
        let result = documents.protected_authority(&shadow.workspace, AUTHORITY, CONTRACT);
        if let Some(started) = started {
            tracing::trace!(
                target: "clean_ctx::semantic_angular",
                owner,
                catalog_epoch = shadow.active.epoch,
                duration_ns = started.elapsed().as_nanos() as u64,
                admitted = result.as_ref().is_ok_and(Option::is_some),
                "Angular role authority lookup"
            );
        }
        let authority = result.ok()??;
        let mut dependencies = reader.activation_dependencies(&shadow)?;
        dependencies.extend(authority.source_dependencies(&shadow.workspace, CONTRACT)?);
        Some((Arc::clone(&shadow.active.plan), dependencies))
    })();
    let (plan, dependencies) = authorized.map_or_else(
        || (None, Vec::new()),
        |(plan, dependencies)| (Some(plan), dependencies),
    );
    Some(InstalledRolePlan {
        plan,
        scope,
        dependencies,
    })
}

pub(crate) fn role_compatibility_digest(owner: &str) -> Option<Option<[u8; 32]>> {
    let reader = http::reader()?;
    reader.role_scope(owner)?;
    Some(reader.pin_qualified(owner).ok().and_then(|shadow| {
        shadow
            .active
            .plan
            .classification_revision(super::SLOT)
            .map(|revision| revision.digest)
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
                boolean_observations = result.boolean_observations,
                uncovered_boolean_demands = result.uncovered_boolean_demands,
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
