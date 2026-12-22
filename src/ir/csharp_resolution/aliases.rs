//! Lexically scoped C# namespace and type alias resolution.

use super::{
    CSharpResolution, CSharpResolutionBasis, CSharpResolutionEvidence, CSharpResolutionReason,
    CSharpSourceSpan, CSharpTypeIdentity, resolve_explicit_type_reference,
};
use crate::ir::csharp_symbols::CSharpSourceSymbolIndex;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CSharpAliasDirective {
    pub alias: String,
    pub target: String,
    pub scope_depth: usize,
    pub file: String,
    pub span: CSharpSourceSpan,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CSharpAliasContext {
    pub directives: Vec<CSharpAliasDirective>,
}

pub fn resolve_alias_type_reference(
    written: &str,
    aliases: &CSharpAliasContext,
    known_external: &[CSharpTypeIdentity],
    source_symbols: &CSharpSourceSymbolIndex,
) -> CSharpResolution<CSharpTypeIdentity> {
    let basis = if alias_suffix(written).is_some() {
        CSharpResolutionBasis::NamespaceAlias
    } else {
        CSharpResolutionBasis::TypeAlias
    };
    resolve_alias(
        written.trim(),
        aliases,
        known_external,
        source_symbols,
        basis,
        &mut HashSet::new(),
    )
}

fn resolve_alias(
    written: &str,
    aliases: &CSharpAliasContext,
    known_external: &[CSharpTypeIdentity],
    source_symbols: &CSharpSourceSymbolIndex,
    basis: CSharpResolutionBasis,
    visited: &mut HashSet<String>,
) -> CSharpResolution<CSharpTypeIdentity> {
    let (head, suffix) = alias_head_and_suffix(written);
    let selected = selected_aliases(aliases, head);
    if selected.is_empty() {
        return resolve_explicit_type_reference(written, known_external, source_symbols);
    }
    if selected.len() != 1 {
        return CSharpResolution::Ambiguous(CSharpResolutionReason::DuplicateAlias);
    }
    let directive = selected[0];
    if !visited.insert(directive.alias.clone()) {
        return CSharpResolution::Unsupported(CSharpResolutionReason::AliasCycle);
    }

    let substituted = format!("{}{}", directive.target.trim(), suffix.unwrap_or_default());
    let mut result = resolve_alias(
        &substituted,
        aliases,
        known_external,
        source_symbols,
        basis,
        visited,
    );
    visited.remove(&directive.alias);
    if let CSharpResolution::Resolved {
        basis: resolved_basis,
        evidence,
        ..
    } = &mut result
    {
        *resolved_basis = basis;
        evidence.insert(
            0,
            CSharpResolutionEvidence {
                file: directive.file.clone(),
                span: directive.span,
            },
        );
    }
    result
}

fn selected_aliases<'a>(aliases: &'a CSharpAliasContext, head: &str) -> Vec<&'a CSharpAliasDirective> {
    let mut selected = Vec::<&CSharpAliasDirective>::new();
    for directive in aliases.directives.iter().filter(|directive| directive.alias == head) {
        if selected.first().is_some_and(|previous| previous.scope_depth > directive.scope_depth) {
            continue;
        }
        if selected.first().is_some_and(|previous| previous.scope_depth < directive.scope_depth) {
            selected.clear();
        }
        selected.push(directive);
    }
    selected
}

/// Discover only alias targets reachable from a written operand. These remain
/// candidate hints even when the underlying alias or type resolution refuses.
pub(super) fn alias_dependency_targets(written: &str, aliases: &CSharpAliasContext) -> Vec<String> {
    let (head, _) = alias_head_and_suffix(written);
    if !aliases.directives.iter().any(|directive| directive.alias == head) {
        return Vec::new();
    }
    let mut pending = vec![written.to_owned()];
    let mut visited = HashSet::new();
    let mut targets = Vec::new();
    while let Some(reference) = pending.pop() {
        let (head, suffix) = alias_head_and_suffix(&reference);
        if !visited.insert(head.to_owned()) {
            continue;
        }
        for directive in selected_aliases(aliases, head) {
            let target = format!("{}{}", directive.target.trim(), suffix.unwrap_or_default());
            pending.push(target.clone());
            targets.push(target);
        }
    }
    targets
}

fn alias_head_and_suffix(written: &str) -> (&str, Option<&str>) {
    match alias_suffix(written) {
        Some(index) => (written[..index].trim(), Some(&written[index..])),
        None => (written.trim(), None),
    }
}

fn alias_suffix(written: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (index, character) in written.char_indices() {
        match character {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            '.' if depth == 0 => return Some(index),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
#[path = "../../tests/ir/csharp_alias_resolution_r4.rs"]
mod tests;
