//! Optional direct base operand observations over the ordinary C# symbol index.
use super::{
    CSharpCompilationUnit, CSharpDeclarationPart, CSharpResolution, CSharpResolvedClass, CSharpSourceSpan,
    CSharpSourceSymbolIndex, CSharpTypeIdentity, PropertyDemand, resolve_direct_base,
    resolve_indexed_units, with_attribute_evidence,
};
use crate::ir::csharp_symbols::CSharpSymbolComposition;

pub(crate) struct DirectBaseObservation<'a> {
    pub(crate) owner: &'a CSharpDeclarationPart,
    pub(crate) occurrence: CSharpSourceSpan,
    pub(crate) resolution: CSharpResolution<CSharpTypeIdentity>,
}

pub(crate) fn resolve_compilation_class_ancestry<'a>(
    unit: &'a CSharpCompilationUnit,
    known_external: &[CSharpTypeIdentity],
    property_demand: PropertyDemand<'_>,
    observe_base: Option<impl FnMut(DirectBaseObservation<'a>)>,
) -> Vec<CSharpResolvedClass> {
    let units = std::slice::from_ref(unit);
    let index = CSharpSourceSymbolIndex::build(unit.declaration_parts().cloned());
    if let Some(mut observe) = observe_base {
        for input in &unit.classes {
            if !matches!(index.get(&input.part.key), Some(CSharpSymbolComposition::Resolved(_))) {
                continue;
            }
            for (span, written) in &input.written_bases {
                let resolution = resolve_direct_base(written, &input.scope, known_external, &index);
                observe(DirectBaseObservation {
                    owner: &input.part,
                    occurrence: *span,
                    resolution: with_attribute_evidence(resolution, &input.part.file, *span),
                });
            }
        }
    }
    resolve_indexed_units(units, known_external, &index, |_| property_demand, |_, _| {})
}
