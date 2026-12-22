//! Artifact-backed C# exact-call projection and deterministic commit.
//!
//! Current source-bound artifacts supply declaration and invocation evidence.
//! Missing artifacts are compiled once, then every caller is projected against
//! the complete declaration catalog without reparsing or rereading retained
//! source snapshots.

use crate::compression::Fidelity;
use crate::mcp::McpState;
use crate::mcp::csharp_calls::authority::{
    authority_fingerprint, authority_manifest, merge_declarations,
};
use crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact;
use crate::mcp::semantic_compilation::executor::CompilationJob;
use crate::workspace::index::SemanticFidelity;
use std::sync::Arc;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

struct Projection {
    file: String,
    ir: crate::ir::compiler::CompiledIR,
    edges: Vec<crate::layers::meta::semantic::SemanticEdge>,
    source_hash: String,
    dependencies: Vec<crate::layers::meta::semantic::SemanticDependency>,
    fidelity: SemanticFidelity,
    #[cfg(feature = "angular")]
    mvc_actions: Option<crate::semantic_intelligence::catalog::shadow::http::MvcActionSnapshot>,
    #[cfg(feature = "angular")]
    clr_role_digest: Option<[u8; 32]>,
    #[cfg(all(feature = "angular", feature = "csharp"))]
    http_endpoints: Option<Vec<crate::dotnet_meta::semantic::aspnet_http::RetainedEndpoint>>,
}

fn compilation_fidelity(fidelity: SemanticFidelity) -> Fidelity {
    match fidelity {
        SemanticFidelity::Low => Fidelity::Low,
        SemanticFidelity::Medium => Fidelity::Medium,
        SemanticFidelity::High => Fidelity::High,
    }
}

fn semantic_fidelity(fidelity: Fidelity) -> SemanticFidelity {
    match fidelity {
        Fidelity::Low => SemanticFidelity::Low,
        Fidelity::Medium => SemanticFidelity::Medium,
        Fidelity::High | Fidelity::Edit | Fidelity::Verbatim => SemanticFidelity::High,
    }
}

impl McpState {
    #[cfg(test)]
    pub(crate) fn reset_test_csharp_reconciliation_count(&self) {
        self.csharp_call_authority.reset_reconciliation_count();
    }

    #[cfg(test)]
    pub(crate) fn test_csharp_reconciliation_count(&self) -> usize {
        self.csharp_call_authority.reconciliation_count()
    }

    pub(crate) fn mark_csharp_call_authority_dirty_for_file(
        &self,
        changed_file: &str,
    ) -> Result<(), String> {
        let is_csharp = Path::new(changed_file)
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("cs"));
        if is_csharp {
            self.mark_csharp_authority_dirty();
        }
        Ok(())
    }

    pub(crate) fn project_csharp_exact_calls_for_generation(
        &self,
        generation: u64,
    ) -> Result<String, String> {
        #[cfg(test)]
        self.csharp_call_authority.record_reconciliation();

        let index = self.workspace_index_read();
        let mut files: Vec<_> = index
            .file_map()
            .keys()
            .filter(|file| {
                is_admitted_csharp_source(self, file)
                    && index.semantic_projection_fidelity(file).is_some()
            })
            .cloned()
            .collect();
        drop(index);
        files.sort();
        files.dedup();
        let artifacts = self.current_csharp_artifacts(&files)?;
        let manifest = authority_manifest(
            &artifacts,
            self.config.additional_roots.iter().cloned(),
            self.config.exclude_patterns.iter().cloned(),
        );
        let fingerprint = authority_fingerprint(&manifest);
        let authority = merge_declarations(&artifacts);
        #[cfg(feature = "angular")]
        let installed = artifacts.iter().find_map(|artifact| {
            crate::semantic_intelligence::catalog::shadow::installed_clr_role_plan(
                artifact.canonical_owner(), self.pcg.documents.as_ref(),
            )
        });
        #[cfg(feature = "angular")]
        let pinned = installed.as_ref().map(|plan| plan.pin());
        let observe_properties = tracing::enabled!(target: "clean_ctx::semantic_ef", tracing::Level::TRACE);
        let embedded_demand = observe_properties.then(crate::dotnet_meta::semantic::embedded_property_demand);
        #[cfg(feature = "angular")]
        let enrolled_demand = pinned.as_ref().filter(|_| observe_properties).map(|plan| plan.property_demand());
        let property_demand = |_file: &str| {
            #[cfg(feature = "angular")]
            if let (Some(plan), Some(demand)) = (&installed, enrolled_demand)
                && plan.scope.admits(_file)
            {
                return demand;
            }
            embedded_demand.unwrap_or(crate::ir::csharp_resolution::PropertyDemand::None)
        };
        let (resolved_classes, mut dependency_footprints) =
            crate::mcp::semantic_compilation::dependencies::resolve_generation(self, &artifacts, property_demand);
        let source_revisions = (observe_properties
            || tracing::enabled!(target: "clean_ctx::semantic_mapping", tracing::Level::TRACE)).then(|| artifacts.iter()
            .map(|artifact| (artifact.canonical_owner(), artifact.source_hash())).collect());
        let embedded_roles = crate::dotnet_meta::semantic::RoleDecisions::new(&resolved_classes)
            .with_source_revisions(source_revisions.as_ref());
        #[cfg(feature = "angular")]
        let installed_decisions = pinned.as_ref().map(|plan| {
            let (roles, digest) = plan.decisions(&resolved_classes);
            (roles.with_source_revisions(source_revisions.as_ref()), digest)
        });
        let mut projections = Vec::with_capacity(files.len());
        for artifact in &artifacts {
            let file = artifact.canonical_owner().to_string();
            // Reconciliation may strengthen exact-call evidence, but it must
            // preserve the semantic fidelity of the publication it reconciles.
            let fidelity = self
                .workspace_index_read()
                .semantic_projection_fidelity(&file)
                .unwrap_or_else(|| semantic_fidelity(artifact.fidelity()));
            let mut dependencies = artifact.generation_dependencies_owned();
            dependencies.extend(dependency_footprints.remove(&file).unwrap_or_default());
            let roles = &embedded_roles;
            #[cfg(feature = "angular")]
            let (roles, clr_role_digest) = match (&installed, &installed_decisions) {
                (Some(plan), Some((decisions, digest))) if plan.scope.admits(&file) => {
                    dependencies.extend(plan.dependencies.iter().cloned());
                    (decisions, Some(*digest))
                }
                _ => (roles, None),
            };
            #[cfg(not(feature = "angular"))]
            let edges = artifact.project_csharp_generation_with_roles(
                &authority,
                roles,
                compilation_fidelity(fidelity),
                None,
            )?;
            #[cfg(feature = "angular")]
            let (edges, mvc_actions) =
                crate::semantic_intelligence::catalog::shadow::http::project_mvc_generation(
                    self,
                    artifact,
                    &authority,
                    roles,
                    &mut dependencies,
                    compilation_fidelity(fidelity),
                )?;
            projections.push(Projection {
                dependencies,
                file,
                ir: artifact.project_csharp_generation_ir_with_roles(roles),
                edges,
                source_hash: artifact.source_hash().to_string(),
                fidelity,
                #[cfg(feature = "angular")]
                mvc_actions,
                #[cfg(feature = "angular")]
                clr_role_digest,
                #[cfg(all(feature = "angular", feature = "csharp"))]
                http_endpoints:
                    crate::semantic_intelligence::catalog::shadow::http::capture_requested(
                        Path::new(artifact.canonical_owner()),
                    )
                    .then(|| {
                        crate::dotnet_meta::semantic::aspnet_http::retain_occurrences(
                            roles,
                            artifact.canonical_owner(),
                            artifact.source_hash(),
                            artifact.source_snapshot(),
                        )
                    }),
            });
        }

        self.csharp_call_authority
            .commit_reconciled_generation(generation, || {
                let revisions = projections.iter().flat_map(|projection| {
                    std::iter::once((
                        projection.file.as_str(),
                        Some(projection.source_hash.as_str()),
                    ))
                    .chain(projection.dependencies.iter().map(|dependency| {
                        (
                            dependency.file_path.as_str(),
                            dependency.source_hash.as_deref(),
                        )
                    }))
                });
                if !crate::layers::meta::semantic::SemanticDependency::revisions_current(revisions)
                {
                    return Err(
                        "C# source or dependency changed before reconciliation publication".into(),
                    );
                }
                {
                    let mut index = self.workspace_index_lock();
                    for projection in &mut projections {
                        #[cfg(test)]
                        crate::work_observations_af_perf_002::publication_copy(
                            "reconciliation-index",
                            &projection.edges,
                            &projection.dependencies,
                            &projection.source_hash,
                        );
                        index.replace_semantic_projection_with_dependencies(
                            &projection.file,
                            projection.edges.clone(),
                            projection.fidelity,
                            projection.source_hash.clone(),
                            projection.dependencies.clone(),
                        );
                        #[cfg(all(feature = "angular", feature = "csharp"))]
                        if let Some(facts) = projection.http_endpoints.take() {
                            index.record_resolved_http_endpoints(
                                &projection.file,
                                &projection.source_hash,
                                facts,
                            );
                        }
                    }
                    index.commit_csharp_exact_call_coverage(fingerprint.0.clone(), generation);
                }
                for projection in projections {
                    self.ir_context_lock()
                        .load_ir(projection.ir, Some(projection.source_hash.clone()));
                    self.remember_context_fidelity(
                        &self.get_or_create_alias(projection.file.clone()),
                        compilation_fidelity(projection.fidelity),
                    );
                    if let Some(alias) = self.alias_for_path(&projection.file) {
                        #[cfg(feature = "angular")]
                        if projection.mvc_actions.is_some() || projection.clr_role_digest.is_some() {
                            self.remember_retained_semantic_projection(
                                &alias,
                                crate::mcp::state::durable_semantics::SemanticSnapshot {
                                    authority: crate::mcp::semantic_compilation::retained::RetainedAuthority {
                                        mvc_actions_reproved: projection.mvc_actions.is_some(),
                                        mvc_actions: projection.mvc_actions,
                                        clr_role_digest: projection.clr_role_digest,
                                        ..Default::default()
                                    },
                                    source_hash: projection.source_hash,
                                    edges: projection.edges,
                                    dependencies: projection.dependencies,
                                },
                            );
                            continue;
                        }
                        self.remember_semantic_projection(
                            &alias,
                            projection.edges,
                            projection.dependencies,
                        );
                    }
                }
                Ok(fingerprint.0)
            })
            .ok_or_else(|| {
                "C# authority generation changed before reconciliation publication".to_owned()
            })?
    }

    fn current_csharp_artifacts(
        &self,
        files: &[String],
    ) -> Result<Vec<Arc<SemanticCompilationArtifact>>, String> {
        let mut artifacts = Vec::with_capacity(files.len());
        let mut missing = Vec::new();
        for file in files {
            let source = self.read_source(file).map_err(|error| error.to_string())?;
            let source_hash = crate::cache::content_hash(source.as_bytes());
            if let Some(artifact) = self.csharp_call_authority.artifact(file)
                && artifact.source_hash() == source_hash
            {
                artifacts.push(artifact);
                continue;
            }
            let fidelity = self
                .workspace_index_read()
                .semantic_projection_fidelity(file)
                .unwrap_or(SemanticFidelity::High);
            let path_alias = self.get_or_create_alias(file.clone());
            missing.push(CompilationJob {
                authorized_roots: Vec::new(),
                typescript_project: None,
                file_path: file.clone(),
                source,
                fidelity: compilation_fidelity(fidelity),
                previous_version: self.file_version(&path_alias).unwrap_or(0),
                path_alias,
                canonical_owner: file.clone(),
                skip_set: self.get_skip_set(file),
            });
        }
        for result in
            self.semantic_compiler()
                .compile(&self.config, self.pcg.documents.as_ref(), missing)
        {
            let artifact = Arc::new(result.result.map_err(|error| error.to_string())?);
            let current = self
                .read_source(&result.file_path)
                .map_err(|error| error.to_string())?;
            if crate::cache::content_hash(current.as_bytes()) != artifact.source_hash() {
                return Err(format!(
                    "C# artifact source changed during compilation: {}",
                    result.file_path
                ));
            }
            self.csharp_call_authority
                .retain_artifact(Arc::clone(&artifact));
            artifacts.push(artifact);
        }
        artifacts.sort_by(|left, right| left.canonical_owner().cmp(right.canonical_owner()));
        Ok(artifacts)
    }
}

fn is_admitted_csharp_source(state: &McpState, file: &str) -> bool {
    let path = Path::new(file);
    path.is_file()
        && path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("cs"))
        && !state.config.is_excluded(file)
}

pub(crate) fn csharp_resolution_partition(state: &McpState, file: &str) -> String {
    CSharpPartitionLookup::default().partition(state, file)
}

/// One acquisition operation's directory observations. This selects source
/// peers. It does not establish evaluated project membership or references.
#[derive(Default)]
pub(crate) struct CSharpPartitionLookup {
    projects: HashMap<PathBuf, usize>,
}

impl CSharpPartitionLookup {
    pub(crate) fn partition(&mut self, state: &McpState, file: &str) -> String {
        let path = Path::new(file);
        if let Some(root) = state
            .config
            .additional_roots
            .iter()
            .map(Path::new)
            .find(|root| path.starts_with(root))
        {
            return root.to_string_lossy().into_owned();
        }
        let mut directory = path.parent();
        while let Some(candidate) = directory {
            let project_count = *self
                .projects
                .entry(candidate.to_owned())
                .or_insert_with(|| {
                    std::fs::read_dir(candidate)
                        .ok()
                        .into_iter()
                        .flatten()
                        .filter_map(Result::ok)
                        .filter(|entry| {
                            entry
                                .path()
                                .extension()
                                .is_some_and(|extension| extension.eq_ignore_ascii_case("csproj"))
                        })
                        .take(2)
                        .count()
                });
            if project_count == 1 {
                return candidate.to_string_lossy().into_owned();
            }
            if project_count > 1 {
                break;
            }
            directory = candidate.parent();
        }
        path.parent().unwrap_or(path).to_string_lossy().into_owned()
    }
}

#[cfg(test)]
#[path = "../../tests/mcp/csharp_call_reconciliation.rs"]
mod tests;
