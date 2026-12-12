//! Exact methods owned by each resolved C# source symbol.
use super::*;

pub(super) fn resolved_methods(
    symbol: &CSharpSourceSymbol,
    units: &[CSharpCompilationUnit],
    known_external: &[CSharpTypeIdentity],
    index: &CSharpSourceSymbolIndex,
) -> Vec<CSharpResolvedMethod> {
    let mut methods = Vec::new();
    for part in &symbol.parts {
        let Some(input) = units
            .iter()
            .flat_map(|unit| &unit.classes)
            .find(|input| input.part.file == part.file && input.part.span == part.span)
        else {
            continue;
        };
        for method in &input.methods {
            methods.push(CSharpResolvedMethod {
                name: method.name.clone(),
                file: part.file.clone(),
                span: method.span,
                attributes: method
                    .attributes
                    .iter()
                    .map(|attribute| resolve_attribute(attribute, input, known_external, index))
                    .collect(),
            });
        }
    }
    methods
}
