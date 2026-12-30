//! Bounded TypeScript object-field selection.
use super::Refusal;
use crate::ir::typescript_resolution::declaration_facets::{DeclarationFacet, ExpressionFacet};
use crate::ir::typescript_resolution::demanded_occurrences::DemandedValue;
use crate::ir::typescript_resolution::{DeclarationId, TypeScriptAuthority};

/// Qualify a package version consumed by this exact source. A local resolved
/// value or type occurrence, a direct public entry and its witnessed manifest
/// must agree. Multiple package origins cannot supply a unique source version.
#[cfg(feature = "angular")]
pub(crate) struct SourcePackageVersion<'a> {
    pub(crate) version: &'a str,
    manifest: (&'a std::path::Path, &'a str),
    entries: std::collections::BTreeSet<(&'a std::path::Path, &'a str)>,
}

#[cfg(feature = "angular")]
impl<'a> SourcePackageVersion<'a> {
    pub(crate) fn witnesses(&self) -> impl Iterator<Item = (&'a std::path::Path, &'a str)> + '_ {
        std::iter::once(self.manifest).chain(self.entries.iter().copied())
    }
}

#[cfg(feature = "angular")]
pub(crate) fn source_package_versions<'a>(
    operation: &super::typescript::Operation<'a>,
    packages: &[&str],
) -> std::collections::BTreeMap<&'a str, Option<SourcePackageVersion<'a>>> {
    use crate::ir::typescript_resolution::{Namespace, Resolution, Witness};
    use std::collections::{BTreeMap, BTreeSet, HashSet};
    let authority = operation.authority();
    let local_ids = |sites: &'a [(usize, usize, Resolution)]| -> BTreeSet<&'a DeclarationId> {
        sites.iter().filter_map(|(_, _, resolution)| match resolution {
            Resolution::Resolved(id) => Some(id),
            _ => None,
        }).collect()
    };
    let values = local_ids(&authority.reference_sites);
    let types = local_ids(&authority.type_reference_sites);
    let witnesses: HashSet<_> = authority.witnesses.iter().filter_map(|witness| match witness {
        Witness::Content { path, hash } => Some((path.as_path(), hash.as_str())),
        _ => None,
    }).collect();
    let mut selected = BTreeMap::<_, Option<SourcePackageVersion<'a>>>::new();
    for package in authority.package_exports.iter().filter(|package| packages.contains(&package.name.as_str())) {
        for proof in package.direct_entries(&authority.source).filter(|proof| {
            proof.export_name == package.declaration.name
                && match proof.namespace {
                    Namespace::Value => values.contains(&package.declaration),
                    Namespace::Type => types.contains(&package.declaration),
                }
        }) {
            let observation = (|| {
                let version = package.version.as_deref().filter(|version| !version.is_empty())?;
                let entry = proof.route.resolution.as_ref().ok()?;
                (proof.request_hash == authority.source_hash
                    && matches!(&proof.public_export, Resolution::Resolved(id) if id == &package.declaration)
                    && matches!(&package.public_export, Resolution::Resolved(id) if id == &package.declaration)
                    && witnesses.contains(&(entry.as_path(), proof.entry_hash.as_str()))
                    && witnesses.contains(&(package.declaration.source.as_path(), package.declaration.source_hash.as_str()))
                    && witnesses.contains(&(package.manifest.as_path(), package.manifest_hash.as_str())))
                    .then_some(SourcePackageVersion {
                        version,
                        manifest: (package.manifest.as_path(), package.manifest_hash.as_str()),
                        entries: BTreeSet::from([(entry.as_path(), proof.entry_hash.as_str()),
                            (package.declaration.source.as_path(), package.declaration.source_hash.as_str())]),
                    })
            })();
            use std::collections::btree_map::Entry;
            match selected.entry(package.name.as_str()) {
                Entry::Vacant(entry) => { entry.insert(observation); }
                Entry::Occupied(mut entry) => match (entry.get_mut(), observation) {
                    (Some(previous), Some(observation)) if previous.version == observation.version
                        && previous.manifest == observation.manifest => {
                        previous.entries.extend(observation.entries);
                    }
                    (previous, _) => { *previous = None; }
                },
            }
        }
    }
    selected
}

/// Check uniqueness even when retained declaration facets arrive out of order.
pub(crate) fn has_unique_declaration_facet(
    authority: &TypeScriptAuthority,
    id: &DeclarationId,
) -> bool {
    super::super::select_unique(
        authority
            .declaration_facets
            .iter()
            .filter(|facet| &facet.declaration == id),
    )
    .is_ok()
}

/// Qualify the written initializer and optional type span against its const declaration.
pub(crate) fn proves_const_initializer(
    authority: &TypeScriptAuthority,
    facet: &DeclarationFacet,
    initializer: &ExpressionFacet,
) -> bool {
    let id = &facet.declaration;
    let annotation_span = facet.type_annotation.as_ref().map(|site| (site.start, site.end));
    let first_byte = annotation_span.map_or(initializer.start, |(start, _)| start);
    id.kind == "variable_declarator"
        && id.start <= first_byte
        && annotation_span.is_none_or(|(start, end)| start < end && end <= initializer.start)
        && initializer.start < initializer.end
        && initializer.end <= id.end
        && has_unique_declaration_facet(authority, id)
        && matches!(authority.demanded_at(&id.source, &id.source_hash, id.start, id.end),
            Some(DemandedValue::Declaration { id: actual, is_const: true, annotation, initializer: Some(span), .. })
                if actual == id && *annotation == annotation_span && *span == (initializer.start, initializer.end))
}

pub(crate) fn proves_structure(
    authority: &TypeScriptAuthority,
    origin: &DeclarationId,
    value: &ExpressionFacet,
) -> bool {
    authority.admits_demanded_structure(&origin.source, &origin.source_hash, value)
}

pub(crate) fn proves_reference(
    authority: &TypeScriptAuthority,
    origin: &DeclarationId,
    value: &ExpressionFacet,
    target: &DeclarationId,
) -> bool {
    authority.demanded_reference_at(&origin.source, &origin.source_hash, value.start, value.end)
        == Some(target)
}

/// Qualify a Boolean literal through exact value references and immutable
/// initializer receipts. Unknown or cyclic evidence cannot supply a default.
#[cfg(feature = "angular")]
pub(crate) fn immutable_boolean<'a>(
    authority: &'a crate::ir::typescript_resolution::TypeScriptAuthority,
    owner: &'a crate::ir::typescript_resolution::DeclarationId,
    metadata: &'a ExpressionFacet,
    operand: &'a ExpressionFacet,
) -> Option<bool> {
    let (owner, _) = immutable_initializer(authority, owner, metadata)?;
    let (owner, operand) = immutable_initializer(authority, owner, operand)?;
    use crate::ir::typescript_resolution::{declaration_facets::ExpressionValue, demanded_occurrences::DemandedValue};
    let ExpressionValue::Boolean(value) = &operand.value else { return None };
    let spelling = if *value { "true" } else { "false" };
    matches!(
        authority.demanded_at(&owner.source, &owner.source_hash, operand.start, operand.end)?,
        DemandedValue::Literal { kind, text } if kind == spelling && text == spelling
    ).then_some(*value)
}

#[cfg(feature = "angular")]
pub(crate) fn immutable_initializer<'a>(
    authority: &'a crate::ir::typescript_resolution::TypeScriptAuthority,
    mut owner: &'a crate::ir::typescript_resolution::DeclarationId,
    mut operand: &'a ExpressionFacet,
) -> Option<(&'a crate::ir::typescript_resolution::DeclarationId, &'a ExpressionFacet)> {
    use crate::ir::typescript_resolution::{Resolution, declaration_facets::ExpressionValue};
    let mut visited = std::collections::BTreeSet::new();
    while let ExpressionValue::Reference(Resolution::Resolved(id)) = &operand.value {
        if !visited.insert(id) || !proves_reference(authority, owner, operand, id) {
            return None;
        }
        let next = declared_initializer(authority, id)?;
        owner = id;
        operand = next;
    }
    Some((owner, operand))
}

#[cfg(feature = "angular")]
pub(crate) fn declared_initializer<'a>(
    authority: &'a crate::ir::typescript_resolution::TypeScriptAuthority,
    id: &crate::ir::typescript_resolution::DeclarationId,
) -> Option<&'a ExpressionFacet> {
    use crate::ir::typescript_resolution::demanded_occurrences::DemandedValue;
    let next = authority.declaration_facet(id)?.initializer.as_ref()?;
    let DemandedValue::Declaration { id: owner, is_const: true, initializer: Some(span), .. } =
        authority.demanded_at(&id.source, &id.source_hash, id.start, id.end)?
    else {
        return None;
    };
    (owner == id && *span == (next.start, next.end)).then_some(next)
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
