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
        Self::pin_with_reader(http::reader()?, authority, authorized_roots, project, operation)
    }

    pub(super) fn pin_with_reader(
        reader: &super::reload::Reader,
        authority: &TypeScriptAuthority,
        authorized_roots: &'a [PathBuf],
        project: Option<&'a Path>,
        operation: Option<Arc<Operation>>,
    ) -> Option<Self> {
        let (root, additional) = authorized_roots.split_first()?;
        let additional: Vec<_> = additional
            .iter()
            .filter_map(|path| path.to_str().map(str::to_owned))
            .collect();
        let scope = WorkspaceScope::new(root.to_str(), &additional)?;
        let owner = authority
            .source
            .to_str()
            .filter(|owner| scope.admits(owner))?;
        let shadow = reader.pin(owner)?;
        let role_revision = shadow.active.plan.classification_revision(super::SLOT)?;
        Some(Self {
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
