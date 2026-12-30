//! Acquisition obligations derived from the canonical class inputs and resolver.
use super::*;
use crate::ir::csharp_symbols::CSharpSymbolComposition;
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[path = "dependency_inputs.rs"]
mod dependency_inputs;
use dependency_inputs::OriginalInputs;

#[derive(Default)]
pub(crate) struct AncestryObligations {
    pub(crate) discovery_terms: BTreeSet<String>,
    pub(crate) owners: BTreeSet<String>,
    pub(crate) reasons: BTreeSet<&'static str>,
    pub(crate) requirements: Vec<CSharpAncestryObligation>,
}

pub(crate) struct ResolvedCompilation<Obligations> {
    pub(crate) classes: Vec<CSharpResolvedClass>,
    pub(crate) dependencies: Obligations,
    pub(crate) property_dependencies: Obligations,
}

/// Original canonical identity/scope and the current resolver disposition.
/// Acquisition attaches the existing production partition; names extracted
/// from this value are only candidate hints.
pub(crate) struct CSharpAncestryObligation {
    owner: CSharpSymbolKey,
    file: String,
    span: CSharpSourceSpan,
    written_base: String,
    scope: Scope,
    disposition: CSharpResolution<CSharpTypeIdentity>,
}

impl CSharpAncestryObligation {
    pub(crate) fn identity_material(&self) -> String {
        format!(
            "{:?}",
            (
                &self.owner,
                &self.file,
                self.span,
                &self.written_base,
                &self.scope,
                &self.disposition
            )
        )
    }
}

/// The file selects owners, never a bare type name. Every subsequent hop is
/// selected by the existing resolver with its original scope and symbol key.
pub(crate) fn ancestry_obligations(
    units: &[CSharpCompilationUnit],
    seed: &str,
    known_external: &[CSharpTypeIdentity],
) -> AncestryObligations {
    index_and_owner_obligations(units, seed, known_external, PropertyDemand::None).1
}

/// Independently qualify property dependency closure without rebuilding the
/// admitted source index or changing ancestry completeness semantics.
pub(crate) fn dependency_obligations(
    units: &[CSharpCompilationUnit],
    seed: &str,
    known_external: &[CSharpTypeIdentity],
    demand: PropertyDemand<'_>,
) -> (AncestryObligations, AncestryObligations) {
    let (_, ancestry, properties) = index_and_owner_obligations(units, seed, known_external, demand);
    (ancestry, properties)
}

pub(crate) fn resolve_units_and_owner_obligations<'a>(
    units: &[CSharpCompilationUnit],
    seed: &str,
    known_external: &[CSharpTypeIdentity],
    property_demand: impl Fn(&str) -> PropertyDemand<'a>,
) -> ResolvedCompilation<AncestryObligations> {
    let (index, obligations, _) = index_and_owner_obligations(units, seed, known_external, PropertyDemand::None);
    let mut property_obligations = AncestryObligations::default();
    let classes = resolve_indexed_units(units, known_external, &index, property_demand, |input, properties| {
        if input.part.file == seed {
            record_property_obligations(input, properties, &mut property_obligations);
        }
    });
    sort_property_obligations(&mut property_obligations);
    ResolvedCompilation { classes, dependencies: obligations, property_dependencies: property_obligations }
}

fn index_and_owner_obligations(
    units: &[CSharpCompilationUnit],
    seed: &str,
    known_external: &[CSharpTypeIdentity],
    demand: PropertyDemand<'_>,
) -> (CSharpSourceSymbolIndex, AncestryObligations, AncestryObligations) {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|c| c.a4.symbol_builds[0] += 1);
    let mut inputs = OriginalInputs::default();
    let index =
        CSharpSourceSymbolIndex::build(units.iter().flat_map(|unit| &unit.classes).map(|input| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|c| c.a4.symbol_part_visits[0] += 1);
            inputs.insert(input);
            input.part.clone()
        }).chain(units.iter().flat_map(|unit| unit.other_types.iter().cloned())));
    #[cfg(test)]
    inputs.observe_storage();
    let obligations = collect_obligations(&inputs, seed, known_external, &index);
    let mut properties = AncestryObligations::default();
    if !matches!(demand, PropertyDemand::None)
        && !matches!(demand, PropertyDemand::Selected(demands) if demands.is_empty())
    {
        for key in inputs.seeds(seed) {
            if !matches!(index.get(key), Some(CSharpSymbolComposition::Resolved(_))) {
                continue;
            }
            for input in inputs.family(key).iter().filter(|input| input.part.file == seed) {
                let resolved = property_inputs::resolve(input, known_external, &index, demand);
                record_property_obligations(input, &resolved, &mut properties);
            }
        }
    }
    sort_property_obligations(&mut properties);
    (index, obligations, properties)
}

pub(crate) fn resolve_units_and_obligations<'a>(
    units: &[CSharpCompilationUnit],
    files: &[&str],
    external: &[CSharpTypeIdentity],
    property_demand: impl Fn(&str) -> PropertyDemand<'a>,
) -> ResolvedCompilation<BTreeMap<String, AncestryObligations>> {
    let (index, obligations) = index_and_obligations(units, files, external);
    let mut property_obligations = BTreeMap::<String, AncestryObligations>::new();
    let classes = resolve_indexed_units(units, external, &index, property_demand, |input, properties| {
        if !properties.is_empty() {
            record_property_obligations(input, properties, property_obligations.entry(input.part.file.clone()).or_default());
        }
    });
    for obligations in property_obligations.values_mut() {
        sort_property_obligations(obligations);
    }
    ResolvedCompilation { classes, dependencies: obligations, property_dependencies: property_obligations }
}

fn sort_property_obligations(obligations: &mut AncestryObligations) {
    obligations.requirements.sort_by(|left, right| {
        (&left.owner, &left.file, left.span.start_byte, left.span.end_byte, &left.written_base)
            .cmp(&(&right.owner, &right.file, right.span.start_byte, right.span.end_byte, &right.written_base))
    });
}

/// Record only acquired property operands. The same obligation model is used
/// for base and attribute queries; the shadow caller owns publication gating.
fn record_property_obligations(input: &ClassInput, properties: &[ResolvedProperty], obligations: &mut AncestryObligations) {
    if properties.is_empty() {
        return;
    }
    let mut scope = input.scope.clone();
    scope.containing_type_path.push(input.part.key.name.clone());
    for property in properties {
        if property.type_requested {
            record_operand(input, &scope, &property.written_type, property.type_span, &property.type_resolution, obligations);
        }
        for argument in property.arguments.iter().filter(|argument| argument.requested) {
            record_operand(input, &scope, &argument.written, argument.span, &argument.resolution, obligations);
        }
    }
}

fn record_operand(
    input: &ClassInput,
    scope: &Scope,
    written: &str,
    span: CSharpSourceSpan,
    resolution: &CSharpResolution<CSharpTypeIdentity>,
    obligations: &mut AncestryObligations,
) {
    hint(written, &mut obligations.discovery_terms);
    for target in super::super::aliases::alias_dependency_targets(written, &scope.aliases) {
        hint(&target, &mut obligations.discovery_terms);
    }
    match resolution {
        CSharpResolution::Resolved { identity, evidence, .. } => {
            obligations.discovery_terms.insert(identity.terminal_name.clone());
            obligations.owners.extend(evidence.iter().map(|proof| proof.file.clone()));
        }
        CSharpResolution::Ambiguous(_) => { obligations.reasons.insert("dependency_ambiguous"); }
        CSharpResolution::Unsupported(_) => { obligations.reasons.insert("dependency_unsupported"); }
        CSharpResolution::Unresolved(_) => { obligations.reasons.insert("dependency_unresolved"); }
    }
    obligations.requirements.push(CSharpAncestryObligation {
        owner: input.part.key.clone(),
        file: input.part.file.clone(),
        span,
        written_base: written.to_owned(),
        scope: scope.clone(),
        disposition: resolution.clone(),
    });
}

#[cfg(test)]
fn ancestry_obligations_for_files(
    units: &[CSharpCompilationUnit],
    files: &[&str],
    external: &[CSharpTypeIdentity],
) -> BTreeMap<String, AncestryObligations> {
    index_and_obligations(units, files, external).1
}

fn index_and_obligations(
    units: &[CSharpCompilationUnit],
    files: &[&str],
    external: &[CSharpTypeIdentity],
) -> (
    CSharpSourceSymbolIndex,
    BTreeMap<String, AncestryObligations>,
) {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|c| c.a4.symbol_builds[1] += 1);
    let mut inputs = OriginalInputs::default();
    let index =
        CSharpSourceSymbolIndex::build(units.iter().flat_map(|unit| &unit.classes).map(|input| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|c| c.a4.symbol_part_visits[1] += 1);
            inputs.insert(input);
            input.part.clone()
        }).chain(units.iter().flat_map(|unit| unit.other_types.iter().cloned())));
    #[cfg(test)]
    inputs.observe_storage();
    let obligations = files
        .iter()
        .map(|file| {
            (
                (*file).to_string(),
                collect_obligations(&inputs, file, external, &index),
            )
        })
        .collect();
    (index, obligations)
}

fn collect_obligations(
    inputs: &OriginalInputs<'_>,
    seed: &str,
    known_external: &[CSharpTypeIdentity],
    index: &CSharpSourceSymbolIndex,
) -> AncestryObligations {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|c| c.a4.collect_calls += 1);
    let mut result = AncestryObligations::default();
    for key in inputs.seeds(seed) {
        visit(
            key,
            inputs,
            index,
            known_external,
            &mut HashSet::new(),
            &mut result,
        );
    }
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|c| {
        c.a4.returned_terms += result.discovery_terms.len();
        c.a4.returned_requirements += result.requirements.len();
    });
    result
}

fn visit(
    key: &CSharpSymbolKey,
    inputs: &OriginalInputs<'_>,
    index: &CSharpSourceSymbolIndex,
    external: &[CSharpTypeIdentity],
    active: &mut HashSet<CSharpSymbolKey>,
    result: &mut AncestryObligations,
) {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|c| c.a4.ancestry_visits += 1);
    if !active.insert(key.clone()) {
        result.reasons.insert("dependency_cycle");
        return;
    }
    // Establish the complete declaration family, including duplicate non-partial
    // declarations. Otherwise a later same-name admission could retract truth.
    result.discovery_terms.insert(key.name.clone());
    let Some(CSharpSymbolComposition::Resolved(symbol)) = index.get(key) else {
        result.reasons.insert("dependency_ambiguous");
        active.remove(key);
        return;
    };
    for part in &symbol.parts {
        result.owners.insert(part.file.clone());
    }
    for input in inputs.family(key) {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|c| c.a4.matching_family_visits += 1);
        for attribute in input
            .attributes
            .iter()
            .chain(input.methods.iter().flat_map(|method| &method.attributes))
        {
            hint(&attribute.written, &mut result.discovery_terms);
            hint(
                &format!("{}Attribute", attribute.written),
                &mut result.discovery_terms,
            );
            for alias in &input.scope.aliases.directives {
                hint(&alias.target, &mut result.discovery_terms);
            }
            let resolved = resolve_attribute(attribute, input, external, index);
            let potential = resolve_attribute(
                attribute,
                input,
                external,
                &CSharpSourceSymbolIndex::default(),
            );
            if matches!(potential.resolution, CSharpResolution::Resolved { .. }) {
                match &resolved.resolution {
                    CSharpResolution::Ambiguous(_) => {
                        result.reasons.insert("dependency_ambiguous");
                    }
                    CSharpResolution::Unresolved(_) => {
                        result.reasons.insert("dependency_unresolved");
                    }
                    CSharpResolution::Unsupported(_) => {
                        result.reasons.insert("dependency_unsupported");
                    }
                    CSharpResolution::Resolved { .. } => {}
                }
            }
            result.requirements.push(CSharpAncestryObligation {
                owner: key.clone(),
                file: input.part.file.clone(),
                span: attribute.span,
                written_base: attribute.written.clone(),
                scope: input.scope.clone(),
                disposition: resolved.resolution,
            });
        }
    }
    if let Some(written) = &symbol.base_reference {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|c| c.a4.lookup_calls[2] += 1);
        let input = inputs.family(key).iter().copied().find(|input| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|c| c.a4.base_family_prefix_visits += 1);
            input.part.base_references.contains(written)
        });
        if let Some(input) = input {
            // These are conservative discovery hints, never resolution evidence.
            hint(written, &mut result.discovery_terms);
            for alias in &input.scope.aliases.directives {
                hint(&alias.target, &mut result.discovery_terms);
            }
            let disposition = resolve_direct_base(written, &input.scope, external, index);
            result.requirements.push(CSharpAncestryObligation {
                owner: key.clone(),
                file: input.part.file.clone(),
                span: input.part.span,
                written_base: written.clone(),
                scope: input.scope.clone(),
                disposition: disposition.clone(),
            });
            match disposition {
                CSharpResolution::Resolved { identity, .. }
                    if identity.origin
                        == super::super::CSharpTypeIdentityOrigin::AdmittedSource =>
                {
                    let next = CSharpSymbolKey {
                        namespace_path: identity.namespace_path,
                        containing_type_path: identity.containing_type_path,
                        name: identity.terminal_name,
                        generic_arity: identity.generic_arity,
                    };
                    visit(&next, inputs, index, external, active, result);
                }
                CSharpResolution::Resolved { .. } => {}
                CSharpResolution::Ambiguous(_) => {
                    result.reasons.insert("dependency_ambiguous");
                }
                CSharpResolution::Unsupported(_) => {
                    result.reasons.insert("dependency_unsupported");
                }
                CSharpResolution::Unresolved(_) => {
                    result.reasons.insert("dependency_unresolved");
                }
            }
        } else {
            result.reasons.insert("dependency_unresolved");
        }
    }
    active.remove(key);
}

fn hint(written: &str, terms: &mut BTreeSet<String>) {
    let head = written.split('<').next().unwrap_or(written).trim();
    let terminal = head
        .rsplit(['.', ':'])
        .next()
        .unwrap_or(head)
        .trim_start_matches('@');
    if !terminal.is_empty() {
        terms.insert(terminal.to_string());
    }
}

#[cfg(test)]
#[path = "../../../tests/ir/a4_lookup_budget_af_perf_002.rs"]
mod a4_lookup_tests;

#[cfg(test)]
#[path = "../../../tests/ir/a4_lookup_acceptance_af_perf_002.rs"]
mod a4_lookup_acceptance;
