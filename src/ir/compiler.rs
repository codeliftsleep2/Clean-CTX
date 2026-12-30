// src/ir/compiler.rs
//
// IR Compiler — translates tree-sitter captures into Core IR instructions.
//
// The compiler is now an orchestration boundary. Production compilation
// stages are implemented in PassPipeline passes (src/ir/pipeline.rs).
// IRCompiler::compile_inner() constructs a PassContext, configures the
// pipeline, and delegates compilation to PassPipeline::run().
//
// Phase A: IR Core — the compiler reuses the existing capture pipeline
// (`run_capture_pipeline`) but emits `Vec<CoreOp>` instructions instead
// of formatted text strings.
//
// Phase A (FAANG remediation): Wire layers into the compile path.
//   - F-01: IRCompiler now owns language layers, meta layers, and pattern recognizers.
//   - F-02: MetaLayer::extract is called after the main compile loop.
//   - F-03: PatternRecognizer::recognize is called after meta extraction.
//   - F-27: `current_method` is tracked directly (O(1) instead of O(n) via find_last_method).
//   - F-28: Control summaries accumulate in a typed per-method Vec.
//   - F-29: Methods/fields without a current_class are skipped (not silently emitted with "").
//   - F-30: `compile` returns `CompileError` (a typed enum) instead of `Box<dyn Error>`.
//   - F-31: `id_counter` is `u64` (not `u32`) to avoid arithmetic overflow
//           after 4,294,967,295 instructions.

use super::invocation_evidence::InvocationEvidenceSet;
use super::layers::{LanguageLayer, PatternRecognizer};
use super::opcodes::CoreOp;
use super::pipeline::{PassContext, PassPipeline};
use crate::compression::Fidelity;
use crate::layers::meta::semantic::SemanticEdge;

/// The compiled IR for a single file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledIR {
    /// File identifier (path alias)
    pub file_id: String,
    /// Ordered instruction stream
    pub instructions: Vec<CoreOp>,
    /// Monotonic version number
    pub version: u64,
}

/// Errors that can occur during IR compilation (F-30).
///
/// Replaces the previous `Box<dyn std::error::Error>` return type so
/// callers can programmatically distinguish between parse failures,
/// "no captures" conditions, and other errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompileError {
    /// Underlying tree-sitter / capture pipeline failure.
    Capture(String),
    /// A language / meta / pattern layer raised an error.
    Layer(String),
}

impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CompileError::Capture(msg) => write!(f, "capture pipeline error: {msg}"),
            CompileError::Layer(msg) => write!(f, "layer error: {msg}"),
        }
    }
}

impl std::error::Error for CompileError {}

/// IR Compiler — translates tree-sitter captures into Core IR instructions.
///
/// The compiler is now primarily an orchestration boundary. It owns the
/// language layers and pattern recognizers, constructs a PassContext,
/// configures and runs the PassPipeline, and returns the resulting CompiledIR.
///
/// Individual compilation stages are implemented in the corresponding
/// IRPass implementations in src/ir/pipeline.rs.
pub struct IRCompiler {
    /// Running instruction counter for ID generation (F-31: `u64` instead
    /// of `u32` to avoid arithmetic overflow at 4,294,967,295 instructions).
    /// Used by compiler_methods.rs helpers and test code.
    id_counter: u64,
    /// Language-specific layers (Layer 2)
    language_layers: Vec<Box<dyn LanguageLayer>>,
    /// Pattern recognizers (Layer 4)
    pattern_recognizers: Vec<Box<dyn PatternRecognizer>>,
    /// Active runtime configuration for framework meta-layer opt-outs.
    config: Option<crate::config::CleanCtxConfig>,
    /// Semantic edges captured from the most recent compile_inner() call.
    /// Populated by draining PassContext.semantic_edges after pipeline.run().
    /// Reset to empty at the start of each new compilation.
    /// This is the boundary where meta-layer semantic facts survive the
    /// production compilation lifecycle (Phase 4 integration).
    pub semantic_edges: Vec<SemanticEdge>,
    #[cfg(all(feature = "angular", feature = "csharp"))]
    pub(crate) http_facts: crate::ir::pipeline::http_facts::ArtifactFacts,
    pub(crate) resolver_registration_scope: Option<bool>,
    pub(crate) resolver_registrations:
        Option<crate::layers::meta::resolver_registrations::ResolverRegistrations>,
    pub semantic_dependencies: Vec<crate::layers::meta::semantic::SemanticDependency>,
    /// Source-bound invocation evidence from the most recent successful compile.
    /// This side output is never part of CompiledIR or durable state.
    pub(crate) invocation_evidence: Option<InvocationEvidenceSet>,
    #[cfg(all(feature = "angular", feature = "spring_boot"))]
    pub(crate) java_metadata: crate::ir::java_field_evidence::JavaMetadataSyntax,
    #[cfg(feature = "typescript")]
    pub(crate) typescript_authority: Option<crate::ir::typescript_resolution::TypeScriptAuthority>,
    #[cfg(feature = "angular")]
    pub(crate) installed_angular_roles:
        Option<crate::angular_meta::class_role_authority::InstalledRolePlan>,
    #[cfg(feature = "angular")]
    pub(crate) angular_role_digest: Option<Option<[u8; 32]>>,
    #[cfg(feature = "angular")]
    pub(crate) angular_route_projection: Option<crate::angular_meta::class_role_authority::InstalledRouteProjection>,
    #[cfg(feature = "angular")]
    pub(crate) angular_written_projection: Option<crate::angular_meta::form_shapes::InstalledWrittenProjection>,
    #[cfg(all(feature = "angular", feature = "csharp"))]
    pub(crate) installed_clr_roles: Option<crate::dotnet_meta::semantic::InstalledClrRolePlan>,
    #[cfg(all(feature = "angular", feature = "csharp"))]
    pub(crate) clr_role_digest: Option<[u8; 32]>,
    #[cfg(all(feature = "angular", feature = "csharp"))]
    pub(crate) clr_role_dependency_count: usize,

    #[cfg(feature = "csharp")]
    csharp_declaration_authority: Option<Vec<crate::ir::csharp_exact_calls::Declaration>>,
    /// Framework-neutral syntax facts captured by the most recent C# compile.
    #[cfg(feature = "csharp")]
    pub csharp_syntax_facts: crate::ir::csharp_resolution::CSharpSyntaxFacts,
    #[cfg(feature = "csharp")]
    pub(crate) csharp_compilation_unit: Option<crate::ir::csharp_resolution::CSharpCompilationUnit>,
}

impl IRCompiler {
    pub fn new() -> Self {
        Self {
            id_counter: 0,
            language_layers: Vec::new(),
            pattern_recognizers: Vec::new(),
            config: None,
            semantic_edges: Vec::new(),
            #[cfg(all(feature = "angular", feature = "csharp"))]
            http_facts: Default::default(),
            resolver_registrations: None,
            resolver_registration_scope: None,
            semantic_dependencies: Vec::new(),
            invocation_evidence: None,
            #[cfg(all(feature = "angular", feature = "spring_boot"))]
            java_metadata: Default::default(),
            #[cfg(feature = "typescript")]
            typescript_authority: None,
            #[cfg(feature = "angular")]
            installed_angular_roles: None,
            #[cfg(feature = "angular")]
            angular_role_digest: None,
            #[cfg(feature = "angular")]
            angular_route_projection: None,
            #[cfg(feature = "angular")]
            angular_written_projection: None,
            #[cfg(all(feature = "angular", feature = "csharp"))]
            installed_clr_roles: None,
            #[cfg(all(feature = "angular", feature = "csharp"))]
            clr_role_digest: None,
            #[cfg(all(feature = "angular", feature = "csharp"))]
            clr_role_dependency_count: 0,
            #[cfg(feature = "csharp")]
            csharp_declaration_authority: None,
            #[cfg(feature = "csharp")]
            csharp_syntax_facts: crate::ir::csharp_resolution::CSharpSyntaxFacts::default(),
            #[cfg(feature = "csharp")]
            csharp_compilation_unit: None,
        }
    }

    /// Set the runtime configuration used by framework meta-layers.
    pub fn set_config(&mut self, config: crate::config::CleanCtxConfig) {
        self.config = Some(config);
    }

    #[cfg(feature = "csharp")]
    pub(crate) fn set_csharp_declaration_authority(
        &mut self,
        authority: Vec<crate::ir::csharp_exact_calls::Declaration>,
    ) {
        self.csharp_declaration_authority = Some(authority);
    }

    /// Add a language layer (Layer 2).
    pub fn add_language_layer(&mut self, layer: Box<dyn LanguageLayer>) {
        self.language_layers.push(layer);
    }

    /// Add a pattern recognizer (Layer 4).
    pub fn add_pattern_recognizer(&mut self, layer: Box<dyn PatternRecognizer>) {
        self.pattern_recognizers.push(layer);
    }

    /// `skip_set`: optional set of symbol names to exclude from IR output.
    /// When a class, method, or field name matches an entry in this set,
    /// the capture is dropped entirely (no `DefClass`, `DefMethod`, or
    /// `DefField` emitted). Used by the CBM filter-first architecture to
    /// exclude low-importance symbols.
    ///
    /// Returns a typed `CompileError` (F-30) — callers can pattern-match
    /// on `CompileError::Capture` or `Layer`. The
    /// `mcp::tools` boundary converts to `Box<dyn Error>` via `?` if needed.
    pub fn compile(
        &mut self,
        source: &str,
        file_id: &str,
        language: tree_sitter::Language,
        query_string: &str,
        fidelity: Fidelity,
        skip_set: Option<&std::collections::HashSet<String>>,
    ) -> Result<CompiledIR, CompileError> {
        self.compile_inner(
            source,
            file_id,
            None,
            language,
            query_string,
            fidelity,
            skip_set,
            None,
        )
    }

    /// Compile with symbol targeting (`focus`).
    ///
    /// `focus`: optional set of method names that should receive full
    /// verbatim bodies at `Edit` fidelity. When `Some(set)`, only methods
    /// whose parsed name is in the set get their body extracted into the IR
    /// (`CoreOp::Body`); all other methods are emitted signature-only. This
    /// mirrors the render-time gate in `render_llm.rs` and avoids extracting
    /// and storing body text for methods that will be filtered out at render
    /// time — a memory/CPU optimization. When `None`, every method's body is
    /// extracted (legacy behavior, byte-identical to `compile`).
    ///
    /// `#[allow(clippy::too_many_arguments)]`: mirrors the existing `compile`
    /// signature (7 args) plus the `focus` set (8 total). Grouping the
    /// compile inputs into a struct would churn every call site; the allow is
    /// scoped to this one symbol-targeting entry point.
    #[allow(clippy::too_many_arguments)]
    pub fn compile_focused(
        &mut self,
        source: &str,
        file_id: &str,
        canonical_path: Option<&str>,
        language: tree_sitter::Language,
        query_string: &str,
        fidelity: Fidelity,
        skip_set: Option<&std::collections::HashSet<String>>,
        focus: Option<&std::collections::HashSet<String>>,
    ) -> Result<CompiledIR, CompileError> {
        self.compile_inner(
            source,
            file_id,
            canonical_path,
            language,
            query_string,
            fidelity,
            skip_set,
            focus,
        )
    }

    /// Compile with a compiler-managed ID counter and no transfer of layers.
    /// Used by the compiler_methods.rs migration artifacts that still
    /// reference `IRCompiler::next_id()` for ID generation.
    #[allow(dead_code)]
    pub(super) fn next_id(&mut self, prefix: &str) -> String {
        self.id_counter += 1;
        format!("{}{}", prefix, self.id_counter)
    }

    /// Reset the ID counter (for deterministic testing).
    #[allow(dead_code)]
    pub fn reset_counter(&mut self) {
        self.id_counter = 0;
    }

    /// Shared implementation for `compile` and `compile_focused`.
    ///
    /// Constructs a PassContext, configures the PassPipeline, and delegates
    /// compilation to the pipeline. The resulting instruction stream is
    /// wrapped in a CompiledIR and returned.
    #[allow(clippy::too_many_arguments)]
    fn compile_inner(
        &mut self,
        source: &str,
        file_id: &str,
        canonical_path: Option<&str>,
        language: tree_sitter::Language,
        query_string: &str,
        fidelity: Fidelity,
        skip_set: Option<&std::collections::HashSet<String>>,
        focus: Option<&std::collections::HashSet<String>>,
    ) -> Result<CompiledIR, CompileError> {
        // Clear before fallible work so failure cannot expose stale spans.
        self.invocation_evidence = None;
        #[cfg(all(feature = "angular", feature = "spring_boot"))]
        {
            self.java_metadata = Default::default();
        }
        self.semantic_edges.clear();
        self.resolver_registrations = None;
        self.resolver_registration_scope = None;
        self.semantic_dependencies.clear();
        #[cfg(all(feature = "angular", feature = "csharp"))]
        {
            self.http_facts = Default::default();
        }
        #[cfg(feature = "csharp")]
        {
            self.csharp_syntax_facts = crate::ir::csharp_resolution::CSharpSyntaxFacts::default();
            self.csharp_compilation_unit = None;
        }

        // Construct PassContext with per-compilation state
        let mut ctx = PassContext::new(source.to_string(), file_id.to_string(), fidelity);
        #[cfg(feature = "typescript")]
        {
            ctx.typescript_authority = self.typescript_authority.take();
        }
        #[cfg(feature = "angular")]
        {
            ctx.installed_framework_roles.angular = self.installed_angular_roles.take();
            self.angular_role_digest = ctx.installed_framework_roles.angular.as_ref().map(|roles| {
                roles.compatibility_digest()
            });
            self.angular_route_projection = ctx.installed_framework_roles.angular.as_ref().and_then(|roles| roles.routes.clone());
            self.angular_written_projection = ctx.installed_framework_roles.angular.as_ref().and_then(|roles| roles.written_shapes.clone());
            #[cfg(feature = "csharp")]
            {
                ctx.installed_framework_roles.clr = self.installed_clr_roles.take();
                self.clr_role_digest = None;
                self.clr_role_dependency_count = 0;
            }
        }
        ctx.config = self.config.clone();
        ctx.canonical_path = canonical_path.map(|p| p.to_string());
        ctx.language = Some(language);
        ctx.query_string = query_string.to_string();
        ctx.skip_set = skip_set.cloned();
        ctx.focus = focus.cloned();

        // Transfer ownership of language layers and pattern recognizers
        // to the PassContext for the duration of this compilation.
        let compiler_layers = std::mem::take(&mut self.language_layers);
        let compiler_recognizers = std::mem::take(&mut self.pattern_recognizers);
        ctx.set_language_layers(compiler_layers);
        ctx.set_pattern_recognizers(compiler_recognizers);

        // Build and run the default production pipeline
        let pipeline = PassPipeline::default_production();
        pipeline.run(&mut ctx).map_err(|e| {
            // Map PassError to the appropriate CompileError variant
            if e.pass_name == "core_ir" && e.message.contains("capture pipeline error") {
                CompileError::Capture(e.message)
            } else {
                CompileError::Layer(e.message)
            }
        })?;

        // Capture semantic edges produced by MetaLayerPass (Pass 3) before
        // PassContext is dropped. This is the boundary where meta-layer
        // semantic facts survive the production compilation lifecycle.
        #[cfg(feature = "typescript")]
        {
            self.typescript_authority = ctx.typescript_authority.take();
        }
        self.semantic_edges = std::mem::take(&mut ctx.semantic_edges);
        #[cfg(all(feature = "angular", feature = "spring_boot"))]
        {
            self.java_metadata = ctx.spring_capture.take().map_or_else(Default::default, |(_, syntax)| syntax);
        }
        self.resolver_registrations = ctx.resolver_registrations.take();
        self.resolver_registration_scope = ctx.resolver_registration_scope.take();
        self.semantic_dependencies = std::mem::take(&mut ctx.semantic_dependencies);
        #[cfg(all(feature = "angular", feature = "csharp"))]
        {
            self.clr_role_digest = ctx.installed_framework_roles.clr_digest;
            let dependencies = std::mem::take(&mut ctx.installed_framework_roles.clr_dependencies);
            self.clr_role_dependency_count = dependencies.len();
            self.semantic_dependencies.extend(dependencies);
        }
        #[cfg(all(feature = "angular", feature = "csharp"))]
        {
            self.http_facts = std::mem::take(&mut ctx.http_facts);
        }

        // Language-agnostic generic facts are projected at the compilation
        // boundary (never inside a language layer), so every producer —
        // C# today, TypeScript/Java later — shares one semantic projection.
        // They are APPENDED so the relative order of meta-layer edges is
        // unchanged.
        let provenance = ctx
            .canonical_path
            .clone()
            .unwrap_or_else(|| ctx.file_id.clone());
        self.semantic_edges
            .extend(crate::ir::semantic_projection::project_generic_facts(
                &ctx.instructions,
                &provenance,
            ));

        if ctx.query_string == crate::queries::TS_QUERY {
            self.semantic_edges.extend(
                crate::ir::typescript_object_members::project_exported_object_members(
                    &ctx.source,
                    &provenance,
                    ctx.typescript_tree.as_ref(),
                ),
            );
        }

        // C# structs and records retain distinct public builtin identities,
        // but the canonical IR intentionally lowers every class-like type to
        // DefClass. Project their neutral written base types from structured
        // captures without changing or duplicating the v0.9.1 Class path.
        #[cfg(feature = "csharp")]
        if ctx.query_string == crate::queries::CS_QUERY {
            self.csharp_syntax_facts =
                crate::ir::csharp_resolution::collect_syntax_facts(&ctx.captures);
            #[cfg(feature = "dotnet")]
            let retained_unit = ctx.csharp_declarations.compilation_unit.take();
            #[cfg(not(feature = "dotnet"))]
            let retained_unit = None;
            self.csharp_compilation_unit = Some(retained_unit.unwrap_or_else(|| {
                crate::ir::csharp_resolution::collect_compilation_unit(
                    &ctx.captures,
                    &provenance,
                    &ctx.instructions,
                    &ctx.csharp_declarations,
                )
            }));
            self.semantic_edges.extend(
                crate::ir::semantic_projection::project_csharp_struct_record_base_types(
                    &ctx.captures,
                    &provenance,
                ),
            );
            let exact = match self.csharp_declaration_authority.as_deref() {
                Some(authority) => crate::ir::csharp_exact_calls::project_with_authority(
                    &ctx.source,
                    &ctx.instructions,
                    &ctx.invocation_occurrences,
                    &provenance,
                    authority,
                ),
                None => crate::ir::csharp_exact_calls::project(
                    &ctx.source,
                    &ctx.instructions,
                    &ctx.invocation_occurrences,
                    &provenance,
                ),
            };
            self.semantic_edges.extend(exact);
        }

        // Return ownership of language layers and pattern recognizers
        // back to the compiler for reuse in subsequent compilations.
        self.language_layers = std::mem::take(&mut ctx.language_layers);
        self.pattern_recognizers = std::mem::take(&mut ctx.pattern_recognizers);

        self.invocation_evidence = Some(InvocationEvidenceSet::new(
            provenance,
            &ctx.source,
            std::mem::take(&mut ctx.invocation_occurrences),
        ));

        Ok(CompiledIR {
            file_id: file_id.to_string(),
            instructions: ctx.instructions,
            version: 1,
        })
    }
}

impl Default for IRCompiler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "../tests/ir/compiler.rs"]
mod tests;

#[cfg(all(test, feature = "csharp"))]
#[path = "../tests/ir/csharp_semantic_resolution_r0.rs"]
mod tests_csharp_semantic_resolution_r0;
