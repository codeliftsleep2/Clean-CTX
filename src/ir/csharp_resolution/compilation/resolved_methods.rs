//! Occurrence-specific attributes of a resolved C# source declaration.
use super::*;

pub(super) fn resolve_members<'a>(
    input: &'a ClassInput,
    known_external: &[CSharpTypeIdentity],
    index: &CSharpSourceSymbolIndex,
    class: &mut CSharpResolvedClass,
) {
    let mut identities = HashMap::new();
    let mut resolve = |attribute: &'a AttributeInput| {
        let resolution = identities.entry(attribute.written.as_str()).or_insert_with(|| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| {
                counts.csharp_declaration_attribute_resolutions += 1;
            });
            scoped_attribute_resolution(&attribute.written, &input.scope, known_external, index)
        });
        CSharpResolvedAttribute {
            written: attribute.written.clone(),
            file: input.part.file.clone(),
            owner_span: input.part.span,
            type_operand: attribute.type_operand,
            span: attribute.span,
            positional_string: attribute.positional_string,
            without_arguments: attribute.without_arguments,
            explicit_target: attribute.explicit_target,
            resolution: with_attribute_evidence(resolution.clone(), &input.part.file, attribute.span),
        }
    };
    class.methods.extend(input.methods.iter().map(|method| CSharpResolvedMethod {
        name: method.name.clone(),
        file: input.part.file.clone(),
        span: method.span,
        attributes: method
            .attributes
            .iter()
            .map(&mut resolve)
            .collect(),
    }));
    class.attributes.extend(input.attributes.iter().map(resolve));
}
