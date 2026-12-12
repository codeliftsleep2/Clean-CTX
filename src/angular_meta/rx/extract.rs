// RxJS observable and subject declaration extraction.

use super::{RxShape, has_rx_context_imports};
use crate::compression::Fidelity;
use crate::meta_util::LexicalRegions;

/// Extract the RxJS shape from a source file.
///
/// Returns `None` when the file has no RxJS imports (zero overhead).
/// Returns `Some(RxShape)` with detected observables, subjects, pipes,
/// and combinators.
pub fn extract_rx_shape(source: &str, _fidelity: Fidelity) -> Option<RxShape> {
    let lexical_regions = LexicalRegions::new(source);
    extract_rx_shape_with_regions(source, _fidelity, &lexical_regions)
}

pub(crate) fn extract_rx_shape_with_regions(
    source: &str,
    _fidelity: Fidelity,
    lexical_regions: &LexicalRegions,
) -> Option<RxShape> {
    // Import gate: skip non-RxJS files
    if !has_rx_context_imports(source) {
        return None;
    }

    let (evidence, tree) =
        match crate::ir::invocation_evidence::collect_typescript_source_with_tree(source) {
            Ok(evidence) => evidence,
            Err(error) => {
                eprintln!("[clean-ctx] RxJS structural evidence unavailable: {error}");
                return None;
            }
        };
    let view = evidence
        .view("standalone-typescript", source)
        .expect("standalone evidence matches the parsed source");
    extract_rx_shape_with_evidence(
        source,
        lexical_regions,
        &view,
        Some(&tree),
        #[cfg(feature = "angular")]
        None,
        #[cfg(feature = "angular")]
        |_| {},
    )
}

pub(crate) fn extract_rx_shape_with_evidence(
    source: &str,
    lexical_regions: &LexicalRegions,
    evidence: &crate::ir::invocation_evidence::InvocationEvidenceView<'_>,
    captured_tree: Option<&tree_sitter::Tree>,
    #[cfg(feature = "angular")] authority: Option<
        &crate::ir::typescript_resolution::TypeScriptAuthority,
    >,
    #[cfg(feature = "angular")] observe: impl FnMut(super::http::RequestFact),
) -> Option<RxShape> {
    if !has_rx_context_imports(source) {
        return None;
    }
    let mut shape = RxShape::default();
    let standalone_tree = if captured_tree.is_none() {
        crate::compression::language::safe_typescript_language().and_then(|language| {
            let mut parser = tree_sitter::Parser::new();
            parser.set_language(&language).ok()?;
            parser.parse(source, None)
        })
    } else {
        None
    };
    let tree = captured_tree.or(standalone_tree.as_ref());

    if let Some(tree) = tree {
        #[cfg(feature = "angular")]
        let mut native =
            authority.and_then(|authority| super::http::HttpOperation::open(authority, source));
        super::initializers::extract(
            evidence.source_id(),
            source,
            tree.root_node(),
            &mut shape,
            #[cfg(feature = "angular")]
            native.as_mut(),
            #[cfg(feature = "angular")]
            observe,
        );
    }

    // Extract pipe chains
    super::pipes::extract_pipe_chains(
        source,
        &mut shape,
        lexical_regions,
        evidence,
        tree.map(tree_sitter::Tree::root_node),
    );
    if let Some(tree) = tree {
        super::pipes::extract_combinators(source, &mut shape, evidence, tree.root_node());
    }

    if shape.is_empty() {
        return None;
    }

    Some(shape)
}
