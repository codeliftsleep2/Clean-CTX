use super::{
    CSharpDeclarationInputs, CSharpDeclarationPart, CSharpSourceSpan, CSharpSymbolKey,
    CapEntry, ClassNesting, NamespaceInput, declaration_is_partial, scope_for, span,
};
use crate::ir::csharp_resolution::CSharpDeclarationKind;
use std::collections::{HashMap, HashSet};

pub(super) fn collect(
    captures: &[CapEntry],
    file: &str,
    declarations: &CSharpDeclarationInputs,
    nesting: &HashMap<CSharpSourceSpan, ClassNesting<'_>>,
    namespaces: &[NamespaceInput<'_>],
) -> Vec<CSharpDeclarationPart> {
    let mut seen = HashSet::new();
    captures.iter().filter_map(|owner| {
        let kind = match owner.name.as_str() {
            "interface.root" => CSharpDeclarationKind::Interface,
            "struct.root" => CSharpDeclarationKind::Struct,
            "enum.root" => CSharpDeclarationKind::Enum,
            "record.root" => CSharpDeclarationKind::Record,
            _ => return None,
        };
        let span = span(owner);
        if owner.text.is_empty() || !seen.insert((kind, span)) {
            return None;
        }
        let containing_type_path = nesting.get(&span).map(|entry| entry.parents.clone()).unwrap_or_default();
        let scope = scope_for(span, containing_type_path, namespaces, &[]);
        Some(CSharpDeclarationPart {
            key: CSharpSymbolKey {
                namespace_path: scope.namespace_path,
                containing_type_path: scope.containing_type_path,
                name: owner.text.clone(),
                generic_arity: declarations.type_arities.get(&(span.start_byte, span.end_byte)).copied().unwrap_or(0),
            },
            kind,
            is_partial: declaration_is_partial(&owner.raw_text),
            file: file.to_owned(),
            span,
            base_references: Vec::new(),
        })
    }).collect()
}
