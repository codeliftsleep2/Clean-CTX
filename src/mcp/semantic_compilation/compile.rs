use crate::compression::Fidelity;
use crate::mcp::semantic_compilation::artifact::SemanticCompilationArtifact;
use std::collections::HashSet;
use std::path::Path;

#[cfg(test)]
pub(crate) static TEST_INJECTED_IR_FAILURE: std::sync::Mutex<Option<String>> =
    std::sync::Mutex::new(None);

#[cfg(test)]
pub(crate) static TEST_INJECTED_SOURCE_FAILURE: std::sync::Mutex<Option<String>> =
    std::sync::Mutex::new(None);

pub(crate) struct CompilationRequest<'a> {
    pub(crate) file_path: &'a str,
    pub(crate) source: &'a str,
    pub(crate) fidelity: Fidelity,
    pub(crate) config: &'a crate::config::CleanCtxConfig,
    pub(crate) authorized_roots: &'a [std::path::PathBuf],
    pub(crate) typescript_project: Option<&'a Path>,
    pub(crate) focus: Option<&'a HashSet<String>>,
    pub(crate) skip_set: Option<&'a HashSet<String>>,
    pub(crate) path_alias: &'a str,
    pub(crate) previous_version: u64,
    pub(crate) canonical_owner: &'a str,
    #[cfg(feature = "csharp")]
    pub(crate) csharp_authority: Option<&'a [crate::ir::csharp_exact_calls::Declaration]>,
}

#[cfg(test)]
pub(crate) fn compile_source_artifact(
    request: CompilationRequest<'_>,
) -> Result<SemanticCompilationArtifact, crate::error::CleanCtxError> {
    compile_source_artifact_in_operation(
        request,
        #[cfg(feature = "typescript")]
        None,
        #[cfg(feature = "angular")]
        |_| None,
        #[cfg(all(feature = "angular", feature = "csharp"))]
        |_| None,
    )
}

pub(crate) fn compile_source_artifact_in_operation(
    request: CompilationRequest<'_>,
    #[cfg(feature = "typescript")] operation: Option<
        std::sync::Arc<crate::ir::typescript_resolution::shared_acquisition::Operation>,
    >,
    #[cfg(feature = "angular")] installed_roles: impl FnOnce(
        &str,
    ) -> Option<
        crate::angular_meta::class_role_authority::InstalledRolePlan,
    >,
    #[cfg(all(feature = "angular", feature = "csharp"))] installed_clr_roles: impl FnOnce(&str) -> Option<crate::dotnet_meta::semantic::InstalledClrRolePlan>,
) -> Result<SemanticCompilationArtifact, crate::error::CleanCtxError> {
    #[cfg(test)]
    if let Ok(injected) = TEST_INJECTED_IR_FAILURE.lock()
        && let Some(reason) = injected.as_ref()
    {
        return Err(crate::error::CleanCtxError::Ir(format!(
            "injected IR failure: {reason}"
        )));
    }
    #[cfg(test)]
    if let Ok(injected) = TEST_INJECTED_SOURCE_FAILURE.lock()
        && let Some(marker) = injected.as_ref()
        && request.source.contains(marker)
    {
        return Err(crate::error::CleanCtxError::Ir(format!(
            "injected candidate IR failure: {marker}"
        )));
    }

    use crate::compression::language::language_for_extension;
    use crate::ir::compiler::IRCompiler;
    use crate::ir::layers::csharp::CSharpLayer;
    use crate::ir::layers::java::JavaLayer;
    use crate::ir::layers::rust::RustLayer;
    use crate::ir::layers::typescript::TypeScriptLayer;

    let path = Path::new(request.file_path);
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    let (language, query_string) = language_for_extension(extension).ok_or_else(|| {
        crate::error::CleanCtxError::Ir(format!("Unsupported file extension: .{extension}"))
    })?;
    let source_hash = crate::cache::content_hash(request.source.as_bytes());
    let mut compiler = IRCompiler::new();
    compiler.set_config(request.config.clone());
    #[cfg(feature = "typescript")]
    {
        compiler.typescript_authority = matches!(
            extension,
            "ts" | "tsx" | "js" | "jsx" | "mts" | "cts"
        )
        .then(|| {
            #[cfg(feature = "angular")]
            if request
                .config
                .meta_layers
                .get("angular")
                .is_none_or(|layer| layer.enabled)
            {
                return crate::ir::typescript_resolution::TypeScriptAuthority::capture_with_projection_demands(
                    path,
                    request.source,
                    request.authorized_roots,
                    request.typescript_project,
                    crate::ir::typescript_resolution::CaptureDemands {
                        fields: crate::angular_meta::module_metadata::declaration_fields(),
                        call_apis: crate::angular_meta::bootstrap_references::demanded_apis(),
                        mapping_fields: &[crate::angular_meta::module_metadata::mapping_field()],
                        arrow_fields: &crate::angular_meta::module_metadata::arrow_fields(),
                    },
                    operation.clone(),
                );
            }
            if operation.is_some() {
                return crate::ir::typescript_resolution::TypeScriptAuthority::capture_in_operation(
                    path,
                    request.source,
                    request.authorized_roots,
                    request.typescript_project,
                    (&[], &[]),
                    operation.clone(),
                );
            }
            if let Some(project) = request.typescript_project {
                crate::ir::typescript_resolution::TypeScriptAuthority::capture_in_project(
                    path,
                    request.source,
                    request.authorized_roots,
                    Some(project),
                )
            } else {
                crate::ir::typescript_resolution::TypeScriptAuthority::capture(
                    path,
                    request.source,
                    request.authorized_roots,
                )
            }
        });
    }
    #[cfg(feature = "csharp")]
    if let Some(authority) = request.csharp_authority {
        compiler.set_csharp_declaration_authority(authority.to_vec());
    }
    #[cfg(all(feature = "angular", feature = "csharp"))]
    if extension == "cs" {
        compiler.installed_clr_roles = installed_clr_roles(request.canonical_owner)
            .filter(|roles| roles.scope.admits(request.canonical_owner));
    }
    #[cfg(feature = "angular")]
    if (matches!(extension, "ts" | "tsx" | "js" | "jsx" | "mts" | "cts")
        && crate::semantic_intelligence::catalog::shadow::is_written_shape_enrolled(request.canonical_owner))
        || compiler
        .typescript_authority
        .as_ref()
        .is_some_and(|authority| {
            authority.declaration_facets.iter().any(|facet| {
                facet.declaration.source == authority.source && !facet.decorators.is_empty()
            }) || crate::angular_meta::route_objects::has_source_route_root(authority)
        })
    {
        compiler.installed_angular_roles = installed_roles(request.canonical_owner)
            .filter(|roles| roles.scope.admits(request.canonical_owner));
        if let (Some(roles), Some(authority)) = (
            compiler.installed_angular_roles.as_ref(),
            compiler.typescript_authority.as_mut(),
        ) {
            let demands = roles.uncovered_projection_fields(authority, request.source);
            let fields: Vec<_> = demands.ordinary.iter().map(String::as_str).collect();
            let mapping_fields: Vec<_> = demands.mapping.iter().map(String::as_str).collect();
            let arrow_fields: Vec<_> = demands.arrow.iter().map(String::as_str).collect();
            if (!fields.is_empty() || !mapping_fields.is_empty() || !arrow_fields.is_empty())
                && let Some(extended) = authority.recapture_with_projection_fields(
                    request.source,
                    request.authorized_roots,
                    request.typescript_project,
                    (&fields, &mapping_fields, &arrow_fields),
                    operation.clone(),
                )
                && crate::semantic_intelligence::catalog::shadow::compatible_extension(
                    authority, &extended,
                )
            {
                *authority = extended;
            }
        }
    }

    match extension {
        "ts" | "js" => compiler.add_language_layer(Box::new(TypeScriptLayer::new())),
        "cs" => compiler.add_language_layer(Box::new(CSharpLayer::new())),
        "rs" => compiler.add_language_layer(Box::new(RustLayer::new())),
        "java" => compiler.add_language_layer(Box::new(JavaLayer::new())),
        _ => {}
    }
    compiler.add_pattern_recognizer(Box::new(
        crate::ir::layers::patterns::CodePatternRecognizer::new(),
    ));
    compiler.add_pattern_recognizer(Box::new(
        crate::ir::patterns::CompressingPatternRecognizer::new(),
    ));
    #[cfg(feature = "angular")]
    let shadow = compiler
        .typescript_authority
        .as_ref()
        .filter(|_| compiler.installed_angular_roles.is_none())
        .and_then(|authority| {
            crate::semantic_intelligence::catalog::shadow::CompilationShadow::pin(
                authority,
                request.canonical_owner,
                request.authorized_roots,
                request.typescript_project,
                operation,
            )
        });
    let mut compiled = compiler.compile_focused(
        request.source,
        request.path_alias,
        Some(request.canonical_owner),
        language,
        query_string,
        request.fidelity,
        request.skip_set,
        request.focus,
    )?;
    crate::ir::type_aliases::apply_type_aliases_to_ir(
        &mut compiled.instructions,
        &request.config.type_aliases,
    );
    compiled.version = request.previous_version.saturating_add(1);
    SemanticCompilationArtifact::from_compiler(
        compiled,
        &mut compiler,
        source_hash,
        request.canonical_owner.to_string(),
        request.source,
        request.fidelity,
        path,
        request.config,
        extension,
        #[cfg(feature = "angular")]
        shadow,
    )
}
