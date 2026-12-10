// RxJS observable and subject declaration extraction.

use super::{ObservableDecl, RxShape, has_rx_context_imports};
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

    let evidence = match crate::ir::invocation_evidence::collect_typescript_source(source) {
        Ok(evidence) => evidence,
        Err(error) => {
            eprintln!("[clean-ctx] RxJS structural evidence unavailable: {error}");
            return None;
        }
    };
    let view = evidence
        .view("standalone-typescript", source)
        .expect("standalone evidence matches the parsed source");
    extract_rx_shape_with_evidence(source, lexical_regions, &view)
}

pub(crate) fn extract_rx_shape_with_evidence(
    source: &str,
    lexical_regions: &LexicalRegions,
    evidence: &crate::ir::invocation_evidence::InvocationEvidenceView<'_>,
) -> Option<RxShape> {
    if !has_rx_context_imports(source) {
        return None;
    }
    let mut shape = RxShape::default();
    let tree = crate::compression::language::safe_typescript_language().and_then(|language| {
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&language).ok()?;
        parser.parse(source, None)
    });

    // Extract observable field declarations
    extract_observables(source, &mut shape, lexical_regions);

    if let Some(tree) = &tree {
        super::initializers::extract(evidence.source_id(), source, tree.root_node(), &mut shape);
    }

    // Extract pipe chains
    super::pipes::extract_pipe_chains(
        source,
        &mut shape,
        lexical_regions,
        evidence,
        tree.as_ref().map(tree_sitter::Tree::root_node),
    );
    if let Some(tree) = &tree {
        super::pipes::extract_combinators(source, &mut shape, evidence, tree.root_node());
    }

    if shape.is_empty() {
        return None;
    }

    Some(shape)
}

/// Extract observable field declarations from the source.
///
/// Detects:
/// - `Observable<T>` type annotations
/// - `$`-suffixed field names
fn extract_observables(source: &str, shape: &mut RxShape, lexical_regions: &LexicalRegions) {
    // Scan line-by-line for observable patterns. Track the absolute byte
    // offset of each line so matches inside trailing comments or string
    // literals can be rejected (Round-11 audit: a `// users$ = of(1)`
    // trailing comment or a string containing `Observable<` must not
    // produce a phantom observable).
    let mut line_start = 0usize;
    for line in source.split('\n') {
        let trimmed = line.trim();

        // Skip comment-only lines
        if trimmed.starts_with("//") || trimmed.starts_with('*') {
            line_start += line.len() + 1;
            continue;
        }

        // Absolute offset of the trimmed line within `source`.
        let leading = line.len() - line.trim_start().len();
        let trimmed_abs = line_start + leading;

        // Pattern: `name$: Observable<T>` or `name$ = http.get(...)`
        // or `name$ = of(...)`, `name$ = from(...)`, etc.
        if let Some(obs) = extract_observable_from_line(trimmed_abs, trimmed, lexical_regions) {
            shape.observables.push(obs);
        }
        line_start += line.len() + 1;
    }
}

/// Try to extract an observable declaration from a single line.
///
/// `line_abs` is the absolute byte offset of `line` within `source`, used
/// to reject matches inside comments/strings (Round-11 audit).
fn extract_observable_from_line(
    line_abs: usize,
    line: &str,
    lexical_regions: &LexicalRegions,
) -> Option<ObservableDecl> {
    // Check for `Observable<T>` type annotation
    // Pattern: `name$: Observable<Type>` or `name: Observable<Type>`
    if let Some(idx) = line.find(": Observable<") {
        let before = &line[..idx];
        // A field declaration has no parameter list before its type
        // annotation. Method return annotations and typed parameters do.
        if !before.contains('(')
            && !before.contains(')')
            && !lexical_regions.contains(line_abs + idx)
        {
            let name = extract_field_name(before)?;
            let rest = &line[idx + ": Observable<".len()..];
            let type_param = rest.split('>').next().map(|s| s.trim().to_string());
            return Some(ObservableDecl {
                name,
                source: None,
                type_param,
            });
        }
    }

    // Check for `Observable<Type>` without field prefix (e.g. return type)
    if line.starts_with("Observable<") {
        // Not a field declaration — skip
        return None;
    }

    None
}

/// Extract field name from before a type annotation or assignment.
/// Handles: `name$`, `private name$`, `readonly name$`, `public name$`,
/// `protected name$`, `static name$`.
fn extract_field_name(before: &str) -> Option<String> {
    let trimmed = before.trim();
    // Split by whitespace and take the last word (the field name)
    let name = trimmed.split_whitespace().last()?;
    if name.is_empty() {
        return None;
    }
    // Filter out keywords and type names
    if name == "private"
        || name == "public"
        || name == "protected"
        || name == "readonly"
        || name == "static"
        || name == "const"
        || name == "let"
        || name == "var"
    {
        return None;
    }
    Some(name.to_string())
}
