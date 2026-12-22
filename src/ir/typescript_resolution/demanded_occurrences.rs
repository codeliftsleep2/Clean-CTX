//! Exact demanded value occurrences; owner-only reference_sites stays unchanged.
use super::{DeclarationId, Resolution, TypeScriptAuthority, Witness};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum DemandedValue {
    Reference(Resolution),
    TypeReference(Resolution),
    Declaration {
        id: DeclarationId,
        is_const: bool,
        annotation: Option<(usize, usize)>,
        initializer: Option<(usize, usize)>,
        decorators: Vec<(usize, usize)>,
    },
    Literal {
        kind: String,
        text: String,
    },
    Structure {
        kind: String,
        children: Vec<(String, usize, usize)>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct DemandedOccurrence {
    pub source: PathBuf,
    pub source_hash: String,
    pub start: usize,
    pub end: usize,
    pub value: DemandedValue,
}

pub(crate) type DemandedSelection<'a> =
    Result<&'a DemandedOccurrence, crate::semantic_intelligence::Refusal>;

#[cfg(feature = "angular")]
pub(crate) type DemandedSpanSelections<'a> =
    std::collections::HashMap<(usize, usize), DemandedSelection<'a>>;

fn record_demanded_occurrence<'a>(selection: &mut DemandedSelection<'a>, site: &'a DemandedOccurrence) {
    use crate::semantic_intelligence::Refusal;
    *selection = match selection {
        Err(Refusal::MissingProof) => Ok(site),
        _ => Err(Refusal::CompetingProof),
    };
}

impl TypeScriptAuthority {
    pub(crate) fn demanded_at(
        &self,
        source: &Path,
        hash: &str,
        start: usize,
        end: usize,
    ) -> Option<&DemandedValue> {
        self.select_demanded_occurrence(source, hash, start, end)
            .ok()
            .map(|occurrence| &occurrence.value)
    }

    /// Coverage for one exact occurrence inside this snapshot. An absent
    /// receipt cannot certify absence of a construct or completeness of capture.
    pub(crate) fn select_demanded_occurrence(
        &self,
        source: &Path,
        hash: &str,
        start: usize,
        end: usize,
    ) -> Result<&DemandedOccurrence, crate::semantic_intelligence::Refusal> {
        use crate::semantic_intelligence::{Refusal, select_unique};

        if start >= end {
            return Err(Refusal::MissingProof);
        }
        self.check_demanded_scope(source, hash)?;
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| {
            counts.typescript_demanded_selection_scans += 1;
        });
        select_unique(self.demanded_occurrences.iter().filter(|site| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| {
                counts.typescript_demanded_selection_visits += 1;
            });
            site.source == source
                && site.source_hash == hash
                && site.start == start
                && site.end == end
        }))
    }

    /// Cover every supplied written occurrence in one native snapshot scan.
    /// Repeated demands share one result; repeated native records at a demanded
    /// span remain ambiguous under the existing exact occurrence contract.
    pub(crate) fn select_demanded_set<const N: usize>(
        &self,
        source: &Path,
        hash: &str,
        spans: [(usize, usize); N],
    ) -> Result<[&DemandedOccurrence; N], crate::semantic_intelligence::Refusal> {
        use crate::semantic_intelligence::Refusal;

        let results = self.select_demanded_slots(source, hash, spans)?;
        if results
            .iter()
            .any(|result| matches!(result, Err(Refusal::CompetingProof)))
        {
            return Err(Refusal::CompetingProof);
        }
        if results.iter().any(Result::is_err) {
            return Err(Refusal::MissingProof);
        }
        Ok(results.map(|site| site.expect("all demanded occurrences checked")))
    }

    /// Independent written operands share the exact snapshot scan without
    /// allowing an unavailable or competing occurrence to erase another slot.
    /// Scope failure invalidates the complete operation.
    pub(crate) fn select_demanded_slots<const N: usize>(
        &self,
        source: &Path,
        hash: &str,
        spans: [(usize, usize); N],
    ) -> Result<[DemandedSelection<'_>; N], crate::semantic_intelligence::Refusal> {
        use crate::semantic_intelligence::Refusal;

        self.check_demanded_scope(source, hash)?;
        let mut results = [Err(Refusal::MissingProof); N];
        if N == 0 {
            return Ok(results);
        }
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| {
            counts.typescript_demanded_selection_scans += 1;
        });
        for site in &self.demanded_occurrences {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| {
                counts.typescript_demanded_selection_visits += 1;
            });
            if site.source != source || site.source_hash != hash {
                continue;
            }
            for (index, &span) in spans.iter().enumerate() {
                if span.0 < span.1 && span == (site.start, site.end) {
                    record_demanded_occurrence(&mut results[index], site);
                }
            }
        }
        Ok(results)
    }

    /// Dynamic, operation-local selection for a set of already nominated spans.
    /// Compatible repeated demands share one read; duplicate evidence refuses.
    #[cfg(feature = "angular")]
    pub(crate) fn select_demanded_spans(
        &self,
        source: &Path,
        hash: &str,
        spans: impl IntoIterator<Item = (usize, usize)>,
    ) -> Result<DemandedSpanSelections<'_>, crate::semantic_intelligence::Refusal> {
        use crate::semantic_intelligence::Refusal;
        self.check_demanded_scope(source, hash)?;
        let mut selected: std::collections::HashMap<_, _> = spans.into_iter()
            .filter(|(start, end)| start < end)
            .map(|span| (span, Err(Refusal::MissingProof)))
            .collect();
        if selected.is_empty() {
            return Ok(selected);
        }
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| counts.typescript_demanded_selection_scans += 1);
        for site in &self.demanded_occurrences {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| counts.typescript_demanded_selection_visits += 1);
            if site.source == source && site.source_hash == hash
                && let Some(selection) = selected.get_mut(&(site.start, site.end))
            {
                record_demanded_occurrence(selection, site);
            }
        }
        Ok(selected)
    }

    fn check_demanded_scope(
        &self,
        source: &Path,
        hash: &str,
    ) -> Result<(), crate::semantic_intelligence::Refusal> {
        use crate::semantic_intelligence::Refusal;

        if !((source == self.source.as_path() && hash == self.source_hash)
            || self.witnesses.iter().any(|witness| {
                matches!(witness, Witness::Content { path, hash: actual }
                    if path.as_path() == source && actual == hash)
            }))
        {
            return Err(Refusal::DifferentIdentity);
        }
        Ok(())
    }

    pub(crate) fn admits_demanded_structure(
        &self,
        source: &Path,
        hash: &str,
        value: &super::declaration_facets::ExpressionFacet,
    ) -> bool {
        use super::declaration_facets::ExpressionValue;
        // Separately retained exact joins, never Unsupported text, grant admission.
        if source == self.source
            && hash == self.source_hash
            && matches!(&value.value, ExpressionValue::Unsupported(kind) if kind == "arrow_function")
        {
            return self.arrow_selection_at((value.start, value.end)).is_some();
        }
        let Ok(occurrence) = self.select_demanded_occurrence(source, hash, value.start, value.end)
        else {
            return false;
        };
        Self::matches_demanded_structure(value, occurrence)
    }

    /// Qualify a structure against a previously selected exact occurrence.
    /// The selector, not this comparison, establishes source and revision.
    pub(crate) fn matches_demanded_structure(
        value: &super::declaration_facets::ExpressionFacet,
        occurrence: &DemandedOccurrence,
    ) -> bool {
        use super::declaration_facets::ExpressionValue;

        if (value.start, value.end) != (occurrence.start, occurrence.end) {
            return false;
        }
        let DemandedValue::Structure { kind, children } = &occurrence.value else {
            return false;
        };
        let actual: Vec<_> = match &value.value {
            ExpressionValue::Call(callee, args) if kind == "call" => {
                std::iter::once(("callee".into(), callee.start, callee.end))
                    .chain(
                        args.iter()
                            .enumerate()
                            .map(|(i, a)| (format!("argument:{i}"), a.start, a.end)),
                    )
                    .collect()
            }
            ExpressionValue::Member(object, name) if kind == "member" => {
                vec![(name.clone(), object.start, object.end)]
            }
            ExpressionValue::Spread(child) if kind == "spread" => {
                vec![(String::new(), child.start, child.end)]
            }
            ExpressionValue::Array(values) if kind == "array" => values
                .iter()
                .map(|v| (String::new(), v.start, v.end))
                .collect(),
            ExpressionValue::Object(fields) if kind == "object" => fields
                .iter()
                .map(|(name, v)| (name.clone(), v.start, v.end))
                .collect(),
            _ => return false,
        };
        if &actual != children {
            return false;
        }
        let mut previous = value.start;
        actual.iter().all(|(_, start, end)| {
            let valid = previous <= *start && start < end && *end <= value.end;
            previous = *end;
            valid
        })
    }

    pub(crate) fn demanded_reference_at(
        &self,
        source: &Path,
        hash: &str,
        start: usize,
        end: usize,
    ) -> Option<&DeclarationId> {
        self.admit_mapping_joins(source, (start, end))?;
        match self.demanded_at(source, hash, start, end)? {
            DemandedValue::Reference(Resolution::Resolved(id)) => Some(id),
            _ => None,
        }
    }

    pub(super) fn admit_mapping_joins(&self, source: &Path, span: (usize, usize)) -> Option<()> {
        for mapping in self
            .resolve_mappings
            .iter()
            .filter(|p| p.source == source && p.value == span)
        {
            self.resolve_mapping_at(mapping.pair)?;
        }
        Some(())
    }
}
