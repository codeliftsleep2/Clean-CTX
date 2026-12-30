use crate::ir::compiler::CompiledIR;
use crate::ir::invocation_evidence::InvocationEvidenceSet;
use crate::layers::meta::semantic::{SemanticDependency, SemanticEdge};
use crate::mcp::compatibility::identity::ProducerKey;
use std::collections::BTreeMap;
use std::sync::Arc;

mod generation;

#[cfg(feature = "csharp")]
#[derive(Debug)]
pub(crate) struct CSharpSemanticArtifact {
    declarations: Vec<crate::ir::csharp_exact_calls::Declaration>,
    resolution: crate::ir::csharp_resolution::CSharpCompilationUnit,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ProducerGenerationFingerprint {
    canonical: BTreeMap<ProducerKey, u32>,
    semantic: BTreeMap<ProducerKey, u32>,
}

#[derive(Debug)]
pub(crate) struct ArtifactIdentity {
    canonical_owner: String,
    source_hash: String,
    fidelity: crate::compression::Fidelity,
    producer_generations: ProducerGenerationFingerprint,
}

#[derive(Debug)]
pub(crate) struct SemanticCompilationArtifact {
    #[cfg(all(feature = "angular", feature = "csharp"))]
    http_facts: crate::ir::pipeline::http_facts::ArtifactFacts,
    resolver_registration_scope: Option<bool>,
    #[cfg(feature = "angular")]
    angular_role_digest: Option<Option<[u8; 32]>>,
    #[cfg(feature = "angular")]
    angular_route_projection: Option<crate::angular_meta::class_role_authority::InstalledRouteProjection>,
    #[cfg(feature = "angular")]
    angular_written_projection: Option<crate::angular_meta::form_shapes::InstalledWrittenProjection>,
    #[cfg(all(feature = "angular", feature = "csharp"))]
    clr_role_digest: Option<[u8; 32]>,
    #[cfg(all(feature = "angular", feature = "csharp"))]
    clr_role_dependency_count: usize,
    #[cfg(feature = "typescript")]
    typescript_authority: Option<crate::ir::typescript_resolution::TypeScriptAuthority>,
    identity: ArtifactIdentity,
    source_snapshot: Arc<String>,
    compiled: CompiledIR,
    resolver_registrations:
        Option<crate::layers::meta::resolver_registrations::ResolverRegistrations>,
    semantic_edges: Vec<SemanticEdge>,
    semantic_dependencies: Vec<SemanticDependency>,
    invocation_evidence: Option<InvocationEvidenceSet>,
    dotnet_testing_enabled: bool,
    #[cfg(feature = "csharp")]
    csharp: Option<CSharpSemanticArtifact>,
}

impl SemanticCompilationArtifact {
    pub(crate) fn take_retained_authority(&mut self) -> super::retained::RetainedAuthority {
        super::retained::RetainedAuthority {
            #[cfg(all(feature = "angular", feature = "csharp"))]
            mvc_actions: None,
            #[cfg(all(feature = "angular", feature = "csharp"))]
            mvc_actions_reproved: false,
            #[cfg(feature = "angular")]
            angular_role_digest: self.angular_role_digest.take(),
            #[cfg(feature = "angular")]
            angular_route_projection: self.angular_route_projection.take(),
            #[cfg(feature = "angular")]
            angular_written_projection: self.angular_written_projection.take(),
            #[cfg(all(feature = "angular", feature = "csharp"))]
            clr_role_digest: self.clr_role_digest,
            resolver_registration_scope: self.resolver_registration_scope,
            resolver_registrations: self.resolver_registrations.take(),
            #[cfg(feature = "typescript")]
            typescript_authority: self.typescript_authority.take().filter(|authority| {
                // Preserve a once-valid capture if a dependency became stale.
                // Admission must reject it, rather than turn it into absent proof.
                authority.capture_current
                    && authority.disposition.is_none()
                    && authority.source_hash == self.identity.source_hash
            }),
        }
    }

    #[cfg(all(test, feature = "typescript"))]
    pub(crate) fn typescript_authority(
        &self,
    ) -> &crate::ir::typescript_resolution::TypeScriptAuthority {
        self.typescript_authority
            .as_ref()
            .expect("TypeScript artifact")
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn from_compiler(
        compiled: CompiledIR,
        compiler: &mut crate::ir::compiler::IRCompiler,
        source_hash: String,
        canonical_owner: String,
        source: &str,
        fidelity: crate::compression::Fidelity,
        path: &std::path::Path,
        config: &crate::config::CleanCtxConfig,
        extension: &str,
        #[cfg(feature = "angular")] shadow: Option<
            crate::semantic_intelligence::catalog::shadow::CompilationShadow<'_>,
        >,
    ) -> Result<Self, crate::error::CleanCtxError> {
        let producer_generations = ProducerGenerationFingerprint::current(source, path, config)
            .map_err(|error| crate::error::CleanCtxError::Ir(error.to_string()))?;
        let resolver_registration_scope = compiler.resolver_registration_scope.take();
        let resolver_registrations = compiler.resolver_registrations.take();
        let semantic_edges = std::mem::take(&mut compiler.semantic_edges);
        let semantic_dependencies = std::mem::take(&mut compiler.semantic_dependencies);
        let invocation_evidence = compiler.invocation_evidence.take();
        let dotnet_testing_enabled = config
            .meta_layers
            .get("dotnet")
            .map(|layer| layer.testing.enabled)
            .unwrap_or(true);
        #[cfg(feature = "csharp")]
        let csharp = (extension == "cs").then(|| CSharpSemanticArtifact {
            declarations: crate::ir::csharp_exact_calls::declaration_authority(
                &compiled.instructions,
            ),
            resolution: compiler.csharp_compilation_unit.take().unwrap_or_default(),
        });
        #[cfg(not(feature = "csharp"))]
        let _ = extension;
        #[cfg(feature = "angular")]
        if let (Some(shadow), Some(authority)) = (shadow, &compiler.typescript_authority) {
            shadow.compare(authority, &canonical_owner, source, &semantic_edges);
        }
        #[cfg(all(feature = "angular", feature = "java"))]
        if extension == "java" {
            crate::semantic_intelligence::catalog::shadow::java::observe(
                &canonical_owner,
                &source_hash,
                source,
                #[cfg(feature = "spring_boot")]
                &semantic_edges,
                #[cfg(feature = "spring_boot")]
                &std::mem::take(&mut compiler.java_metadata),
                #[cfg(feature = "spring_boot")]
                fidelity,
            );
        }

        Ok(Self {
            #[cfg(all(feature = "angular", feature = "csharp"))]
            http_facts: std::mem::take(&mut compiler.http_facts),
            resolver_registration_scope,
            #[cfg(feature = "angular")]
            angular_role_digest: compiler.angular_role_digest.take(),
            #[cfg(feature = "angular")]
            angular_route_projection: compiler.angular_route_projection.take(),
            #[cfg(feature = "angular")]
            angular_written_projection: compiler.angular_written_projection.take(),
            #[cfg(all(feature = "angular", feature = "csharp"))]
            clr_role_digest: compiler.clr_role_digest.take(),
            #[cfg(all(feature = "angular", feature = "csharp"))]
            clr_role_dependency_count: std::mem::take(&mut compiler.clr_role_dependency_count),
            #[cfg(feature = "typescript")]
            typescript_authority: compiler.typescript_authority.take(),
            identity: ArtifactIdentity {
                canonical_owner,
                source_hash,
                fidelity,
                producer_generations,
            },
            source_snapshot: Arc::new(source.to_string()),
            compiled,
            resolver_registrations,
            semantic_edges,
            semantic_dependencies,
            invocation_evidence,
            dotnet_testing_enabled,
            #[cfg(feature = "csharp")]
            csharp,
        })
    }

    pub(crate) fn into_parts(
        self,
    ) -> (
        CompiledIR,
        Vec<SemanticEdge>,
        Vec<SemanticDependency>,
        String,
    ) {
        let Self {
            #[cfg(all(feature = "angular", feature = "csharp"))]
            http_facts,
            #[cfg(feature = "typescript")]
            typescript_authority,
            identity,
            source_snapshot,
            compiled,
            resolver_registrations,
            semantic_edges,
            semantic_dependencies,
            invocation_evidence,
            dotnet_testing_enabled,
            #[cfg(feature = "csharp")]
            csharp,
            ..
        } = self;
        let ArtifactIdentity {
            canonical_owner,
            source_hash,
            fidelity,
            producer_generations,
        } = identity;
        let ProducerGenerationFingerprint {
            canonical,
            semantic,
        } = producer_generations;
        drop((
            canonical_owner,
            fidelity,
            canonical,
            semantic,
            source_snapshot,
        ));
        drop(invocation_evidence);
        #[cfg(all(feature = "angular", feature = "csharp"))]
        drop(http_facts);
        // Source-owned callers take the complete retained payload before this
        // legacy canonical/edge decomposition; canonical-only callers discard it.
        drop(resolver_registrations);
        #[cfg(feature = "typescript")]
        drop(typescript_authority);
        let _ = dotnet_testing_enabled;
        #[cfg(feature = "csharp")]
        if let Some(CSharpSemanticArtifact {
            declarations,
            resolution,
        }) = csharp
        {
            drop((declarations, resolution));
        }
        (compiled, semantic_edges, semantic_dependencies, source_hash)
    }

    #[cfg(test)]
    pub(crate) fn compiled(&self) -> &CompiledIR {
        &self.compiled
    }

    #[cfg(test)]
    pub(crate) fn semantic_edges(&self) -> &[SemanticEdge] {
        &self.semantic_edges
    }

    #[cfg(test)]
    pub(crate) fn semantic_dependencies(&self) -> &[SemanticDependency] {
        &self.semantic_dependencies
    }

    pub(crate) fn source_hash(&self) -> &str {
        &self.identity.source_hash
    }

    #[cfg(all(feature = "angular", feature = "csharp"))]
    pub(crate) fn http_requests(&self) -> &[crate::angular_meta::rx::RequestFact] {
        &self.http_facts.requests
    }

    #[cfg(all(feature = "angular", feature = "csharp"))]
    pub(crate) fn http_endpoints(
        &self,
    ) -> &[crate::dotnet_meta::semantic::aspnet_http::EndpointFact<'static>] {
        &self.http_facts.endpoints
    }

    #[cfg(all(feature = "angular", feature = "csharp"))]
    pub(crate) fn current_http_endpoint_input(
        &self,
        config: &crate::config::CleanCtxConfig,
    ) -> bool {
        self.csharp.is_some()
            && SemanticDependency::read_hash(self.canonical_owner()).as_deref()
                == Some(self.source_hash())
            && ProducerGenerationFingerprint::current(
                self.source_snapshot(),
                std::path::Path::new(self.canonical_owner()),
                config,
            )
            .is_ok_and(|current| current == self.identity.producer_generations)
            && self.clr_role_digest == crate::semantic_intelligence::catalog::shadow::clr_role_compatibility_digest(self.canonical_owner())
            && SemanticDependency::all_current(&self.semantic_dependencies)
    }

    pub(crate) fn canonical_owner(&self) -> &str {
        &self.identity.canonical_owner
    }

    pub(crate) fn fidelity(&self) -> crate::compression::Fidelity {
        self.identity.fidelity
    }

    #[cfg(feature = "csharp")]
    pub(crate) fn authority_identity_material(&self) -> String {
        format!(
            "{}\0{}\0{:?}\0{:?}",
            self.identity.canonical_owner,
            self.identity.source_hash,
            self.identity.producer_generations.canonical,
            self.identity.producer_generations.semantic
        )
    }

    pub(crate) fn published_semantics(
        &self,
    ) -> (Vec<SemanticEdge>, Vec<SemanticDependency>, String) {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|s| {
            s.artifact_publication_clones[0] += 1;
            s.artifact_publication_clones[1] += self.semantic_edges.len();
            s.artifact_publication_clones[2] += self.semantic_dependencies.len();
        });
        #[cfg(test)]
        crate::work_observations_af_perf_002::publication_copy(
            "artifact-accessor",
            &self.semantic_edges,
            &self.semantic_dependencies,
            &self.identity.source_hash,
        );
        (
            self.semantic_edges.clone(),
            self.semantic_dependencies.clone(),
            self.identity.source_hash.clone(),
        )
    }

    #[cfg(feature = "csharp")]
    pub(crate) fn generation_dependencies_owned(&self) -> Vec<SemanticDependency> {
        // CLR role projection is rebuilt from the pinned plan at generation
        // publication. Keep every earlier native and unrelated dependency.
        #[cfg(feature = "angular")]
        let dependencies = &self.semantic_dependencies[..self.semantic_dependencies.len() - self.clr_role_dependency_count];
        #[cfg(not(feature = "angular"))]
        let dependencies = self.semantic_dependencies.as_slice();
        #[cfg(test)]
        crate::work_observations_af_perf_002::publication_copy(
            "artifact-dependencies",
            &[],
            dependencies,
            "",
        );
        dependencies.to_vec()
    }

    #[cfg(feature = "csharp")]
    pub(crate) fn csharp_declarations(
        &self,
    ) -> Option<&[crate::ir::csharp_exact_calls::Declaration]> {
        self.csharp
            .as_ref()
            .map(|artifact| artifact.declarations.as_slice())
    }

    #[cfg(feature = "csharp")]
    pub(crate) fn csharp_resolution_unit(
        &self,
    ) -> Option<&crate::ir::csharp_resolution::CSharpCompilationUnit> {
        self.csharp.as_ref().map(|artifact| &artifact.resolution)
    }

    #[cfg(all(feature = "csharp", test))]
    pub(crate) fn csharp_http_endpoint_facts(
        &self,
        classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
    ) -> Vec<crate::dotnet_meta::semantic::aspnet_http::EndpointFact<'_>> {
        crate::dotnet_meta::semantic::aspnet_http::project(
            &crate::dotnet_meta::semantic::RoleDecisions::new(classes),
            self.canonical_owner(),
            self.source_hash(),
            self.source_snapshot.as_str(),
        )
    }

    #[cfg(feature = "csharp")]
    fn project_exact_csharp_calls(
        &self,
        authority: &[crate::ir::csharp_exact_calls::Declaration],
    ) -> Result<(Vec<SemanticEdge>, crate::ir::invocation_evidence::InvocationEvidenceView<'_>), String> {
        let Some(evidence) = self.invocation_evidence.as_ref() else {
            return Err(format!(
                "C# artifact lacks structured invocation evidence: {}",
                self.identity.canonical_owner
            ));
        };
        let evidence = evidence
            .view(
                &self.identity.canonical_owner,
                self.source_snapshot.as_str(),
            )
            .map_err(|error| format!("C# artifact evidence mismatch: {error:?}"))?;
        let mut edges: Vec<_> = self
            .semantic_edges
            .iter()
            .filter(|edge| edge.layer != "csharp-exact-call")
            .cloned()
            .collect();
        #[cfg(test)]
        crate::work_observations_af_perf_002::publication_copy(
            "artifact-base-edges",
            &edges,
            &[],
            "",
        );
        edges.extend(crate::ir::csharp_exact_calls::project_with_authority(
            self.source_snapshot.as_str(),
            &self.compiled.instructions,
            evidence.occurrences(),
            &self.identity.canonical_owner,
            authority,
        ));
        Ok((edges, evidence))
    }

    #[cfg(all(feature = "csharp", test))]
    pub(crate) fn project_csharp_generation_semantics(
        &self,
        authority: &[crate::ir::csharp_exact_calls::Declaration],
        resolved_classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
    ) -> Result<Vec<SemanticEdge>, String> {
        self.project_csharp_generation_semantics_for_fidelity(
            authority,
            resolved_classes,
            self.fidelity(),
        )
    }

    #[cfg(all(feature = "csharp", test))]
    pub(crate) fn project_csharp_generation_semantics_for_fidelity(
        &self,
        authority: &[crate::ir::csharp_exact_calls::Declaration],
        resolved_classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
        fidelity: crate::compression::Fidelity,
    ) -> Result<Vec<SemanticEdge>, String> {
        self.project_csharp_generation_with_actions(authority, resolved_classes, fidelity, None)
    }

    /// An explicit empty action set preserves the other C# projections and emits no
    /// controller-action edges. The caller owns qualification and publication evidence.
    #[cfg(all(feature = "csharp", test))]
    pub(crate) fn project_csharp_generation_with_actions(
        &self,
        authority: &[crate::ir::csharp_exact_calls::Declaration],
        resolved_classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
        fidelity: crate::compression::Fidelity,
        actions: Option<&std::collections::BTreeSet<(usize, usize)>>,
    ) -> Result<Vec<SemanticEdge>, String> {
        let roles = crate::dotnet_meta::semantic::RoleDecisions::new(resolved_classes);
        self.project_csharp_generation_with_roles(authority, &roles, fidelity, actions)
    }

    #[cfg(feature = "csharp")]
    pub(crate) fn project_csharp_generation_with_roles(
        &self,
        authority: &[crate::ir::csharp_exact_calls::Declaration],
        roles: &crate::dotnet_meta::semantic::RoleDecisions<'_>,
        fidelity: crate::compression::Fidelity,
        actions: Option<&std::collections::BTreeSet<(usize, usize)>>,
    ) -> Result<Vec<SemanticEdge>, String> {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|s| s.artifact_projection_owners += 1);
        let (mut edges, invocations) = self.project_exact_csharp_calls(authority)?;
        edges.retain(|edge| {
            if edge.subject.domain != "dotnet" {
                return true;
            }
            let generation_owned = match edge.subject.entity_type {
                "DbContext" => matches!(
                    edge.relation,
                    crate::layers::meta::semantic::SemanticRelation::Defines
                        | crate::layers::meta::semantic::SemanticRelation::HasEntity
                ),
                "MapperProfile" => matches!(
                    edge.relation,
                    crate::layers::meta::semantic::SemanticRelation::MapsFrom
                        | crate::layers::meta::semantic::SemanticRelation::MapsTo
                ),
                "Hub" => {
                    edge.relation
                        == crate::layers::meta::semantic::SemanticRelation::HubMethodTargets
                }
                "Controller" => matches!(
                    edge.relation,
                    crate::layers::meta::semantic::SemanticRelation::Defines
                        | crate::layers::meta::semantic::SemanticRelation::HasRoute
                        | crate::layers::meta::semantic::SemanticRelation::ControllerAction
                ),
                "TestClass" => true,
                _ => false,
            };
            !generation_owned
        });
        edges.extend(
            crate::dotnet_meta::semantic::project_resolved_dbcontext_edges(
                roles,
                self.canonical_owner(),
            ),
        );
        let mappings = crate::dotnet_meta::semantic::project_resolved_automapper_edges(
            roles, self.canonical_owner(),
        );
        crate::dotnet_meta::semantic::trace_written_mapping_operands(roles, &invocations, &mappings);
        edges.extend(mappings);
        edges.extend(
            crate::dotnet_meta::semantic::project_resolved_signalr_edges(
                roles,
                self.canonical_owner(),
                fidelity,
            ),
        );
        let aspnet = match actions {
            Some(actions) => {
                crate::dotnet_meta::semantic::project_resolved_aspnet_edges_with_actions(
                    roles,
                    self.canonical_owner(),
                    self.source_snapshot(),
                    fidelity,
                    |span, _| actions.contains(&(span.start_byte, span.end_byte)),
                )
            }
            None => crate::dotnet_meta::semantic::project_resolved_aspnet_edges(
                roles,
                self.canonical_owner(),
                self.source_snapshot(),
                fidelity,
            ),
        };
        edges.extend(aspnet);
        if self.dotnet_testing_enabled {
            edges.extend(crate::dotnet_meta::semantic::project_resolved_mstest_edges(
                roles,
                self.canonical_owner(),
            ));
        }
        Ok(edges)
    }

    #[cfg(all(feature = "csharp", test))]
    pub(crate) fn project_csharp_generation_ir(
        &self,
        resolved_classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
    ) -> CompiledIR {
        self.project_csharp_generation_ir_with_roles(&crate::dotnet_meta::semantic::RoleDecisions::new(resolved_classes))
    }

    #[cfg(feature = "csharp")]
    pub(crate) fn project_csharp_generation_ir_with_roles(
        &self,
        roles: &crate::dotnet_meta::semantic::RoleDecisions<'_>,
    ) -> CompiledIR {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|s| {
            s.artifact_ir_instruction_clones += self.compiled.instructions.len();
        });
        #[cfg(test)]
        crate::work_observations_af_perf_002::publication_ir_copy(
            "artifact-generation-ir",
            &self.compiled,
        );
        let mut compiled = self.compiled.clone();
        compiled.instructions.retain(|instruction| {
            !matches!(
                instruction,
                crate::ir::opcodes::CoreOp::ExecutionContext(
                    _,
                    crate::ir::opcodes::ExecutionContextKind::Realtime
                )
            )
        });
        compiled.instructions.extend(
            crate::dotnet_meta::semantic::project_resolved_signalr_execution_contexts(
                roles,
                self.canonical_owner(),
            ),
        );
        compiled
    }

    #[cfg(any(test, feature = "csharp"))]
    pub(crate) fn source_snapshot(&self) -> &str {
        self.source_snapshot.as_str()
    }

    #[cfg(test)]
    pub(crate) fn producer_generation_count(&self) -> usize {
        self.identity.producer_generations.canonical.len()
            + self.identity.producer_generations.semantic.len()
    }

    #[cfg(any(
        all(test, any(feature = "csharp", feature = "angular")),
        all(feature = "angular", feature = "csharp")
    ))]
    pub(crate) fn invocation_evidence(&self) -> Option<&InvocationEvidenceSet> {
        self.invocation_evidence.as_ref()
    }
}
