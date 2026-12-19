//! Exact methods owned by each resolved C# source symbol.
use super::*;

pub(super) fn resolved_methods<'a>(
    input: &'a ClassInput,
    known_external: &'a [CSharpTypeIdentity],
    index: &'a CSharpSourceSymbolIndex,
) -> impl Iterator<Item = CSharpResolvedMethod> + 'a {
    input.methods.iter().map(move |method| CSharpResolvedMethod {
        name: method.name.clone(),
        file: input.part.file.clone(),
        span: method.span,
        attributes: method
            .attributes
            .iter()
            .map(|attribute| resolve_attribute(attribute, input, known_external, index))
            .collect(),
    })
}
