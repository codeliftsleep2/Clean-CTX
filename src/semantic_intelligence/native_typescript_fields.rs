//! Bounded TypeScript object-field selection.
use super::Refusal;
use crate::ir::typescript_resolution::declaration_facets::ExpressionFacet;

/// Follow only resolved declaration initializers. A missing or cyclic
/// initializer cannot qualify the requested terminal operand.
#[cfg(feature = "angular")]
pub(crate) fn initializer_terminal<'a>(
    authority: &'a crate::ir::typescript_resolution::TypeScriptAuthority,
    mut operand: &'a ExpressionFacet,
) -> Option<&'a ExpressionFacet> {
    use crate::ir::typescript_resolution::{Resolution, declaration_facets::ExpressionValue};

    let mut visited = std::collections::BTreeSet::new();
    while let ExpressionValue::Reference(Resolution::Resolved(id)) = &operand.value {
        if !visited.insert(id) {
            return None;
        }
        operand = authority.declaration_facet(id)?.initializer.as_ref()?;
    }
    Some(operand)
}

type SelectedField<'a> = Result<&'a ExpressionFacet, Refusal>;

/// Independently select a bounded set of written fields in one pass.
/// Competing occurrences cannot satisfy a slot, including when equivalent.
/// The flag marks an opaque field that may affect object-wide qualification.
pub(crate) fn select_fields<'a, const N: usize>(
    fields: &'a [(String, ExpressionFacet)],
    names: [&str; N],
) -> ([SelectedField<'a>; N], bool) {
    let mut selected = [Err(Refusal::MissingProof); N];
    let mut opaque_field = false;
    for (field, value) in fields {
        opaque_field |= field.is_empty();
        for (name, slot) in names.iter().zip(&mut selected) {
            if field == *name {
                *slot = match slot {
                    Err(Refusal::MissingProof) => Ok(value),
                    _ => Err(Refusal::CompetingProof),
                };
            }
        }
    }
    (selected, opaque_field)
}

/// Select compiled field demands in one pass.
#[cfg(feature = "angular")]
pub(crate) fn select_named_fields<'a, 'name>(
    fields: &'a [(String, ExpressionFacet)],
    names: impl IntoIterator<Item = &'name str>,
) -> std::collections::BTreeMap<&'name str, Result<&'a ExpressionFacet, Refusal>> {
    let mut selected: std::collections::BTreeMap<_, _> = names.into_iter()
        .map(|name| (name, Err(Refusal::MissingProof)))
        .collect();
    if selected.is_empty() { return selected; }
    for (field, value) in fields {
        if let Some(slot) = selected.get_mut(field.as_str()) {
            *slot = if matches!(slot, Err(Refusal::MissingProof)) {
                Ok(value)
            } else {
                Err(Refusal::CompetingProof)
            };
        }
    }
    selected
}
