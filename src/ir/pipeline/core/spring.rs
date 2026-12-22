//! Reuse core Java syntax capture for Spring applicability and optional diagnostics.
use super::{CapturedNode, Fidelity, PassContext};

pub(super) fn capture(
    state: &mut PassContext,
    source: &str,
    java: &tree_sitter::Language,
    tree: &tree_sitter::Tree,
    captures: &[CapturedNode],
) {
    let applicable = crate::spring_meta::detect::is_spring_java_capture(source, java, tree);
    let spring_diagnostic = applicable && state.fidelity != Fidelity::Low
        && tracing::enabled!(target: "clean_ctx::semantic_spring_fields", tracing::Level::TRACE);
    #[cfg(feature = "angular")]
    let native_diagnostic = crate::semantic_intelligence::catalog::shadow::java::demands_parser_metadata(
        state.canonical_path.as_deref(),
    );
    #[cfg(not(feature = "angular"))]
    let native_diagnostic = false;
    let fields = if spring_diagnostic || native_diagnostic {
        let syntax = crate::ir::java_field_evidence::collect(tree, captures, native_diagnostic);
        if spring_diagnostic {
            let owner = state.canonical_path.as_deref().unwrap_or(&state.file_id);
            crate::spring_meta::annotations::trace_captured_fields(owner, source, &syntax.fields, captures);
        }
        syntax
    } else {
        Default::default()
    };
    state.spring_capture = Some((applicable, fields));
}
