//! Exact referenced attribute occurrences emitted by the C# compiler observer.
use super::evaluated_references::{EvaluatedReferences, ReferenceOwner};
use serde::Deserialize;
use std::{collections::HashMap, path::PathBuf};

pub(crate) struct VerifiedAttributeReference<'a> {
    pub(crate) target_framework: &'a str,
    pub(crate) reference_owner: &'a ReferenceOwner,
    pub(crate) occurrence: &'a AttributeReference,
}

#[derive(Deserialize)]
struct Sarif {
    version: String,
    runs: Vec<Run>,
}

#[derive(Deserialize)]
struct Run {
    results: Vec<Diagnostic>,
}

#[derive(Deserialize)]
struct Diagnostic {
    #[serde(rename = "ruleId")]
    rule_id: Option<String>,
    message: Message,
}

#[derive(Deserialize)]
struct Message {
    text: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AttributeReference {
    source: PathBuf,
    source_hash: String,
    start: usize,
    end: usize,
    #[serde(rename = "type")]
    type_name: String,
    pub(crate) assembly: PathBuf,
    pub(crate) assembly_identity: String,
    pub(crate) assembly_hash: String,
    operation: Option<String>,
    action_start: Option<usize>,
    action_end: Option<usize>,
    application_assembly: Option<String>,
}

impl AttributeReference {
    pub(crate) fn type_name(&self) -> &str {
        &self.type_name
    }

    pub(crate) fn action_operation(&self, start: usize, end: usize) -> Option<(&str, &str)> {
        if self.action_start != Some(start) || self.action_end != Some(end) {
            return None;
        }
        Some((
            self.operation.as_deref()?,
            self.application_assembly.as_deref()?,
        ))
    }
}

type Occurrences = HashMap<(usize, usize), Option<AttributeReference>>;
pub(crate) struct AttributeReferences {
    occurrences: HashMap<String, Occurrences>,
    compilation: Option<CompilationInputs>,
    bases: base_occurrences::BaseOccurrences,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CompilationInputs {
    assembly: String,
    sources: Vec<Input>,
    references: Vec<Input>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    path: String,
    hash: String,
}

mod base_occurrences;

#[cfg(test)]
#[path = "../../tests/ir/csharp_attribute_references.rs"]
mod tests;

fn is_hash(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

impl AttributeReferences {
    pub(crate) fn bind_evaluated_reference<'a>(
        &'a self,
        evaluated: &'a EvaluatedReferences,
        owner: &str,
        revision: &str,
        span: super::CSharpSourceSpan,
        demands_type: impl FnOnce(&str) -> bool,
        verified: &mut HashMap<&'a str, Option<String>>,
    ) -> Option<VerifiedAttributeReference<'a>> {
        let occurrence = self.at_occurrence(owner, revision, span)?;
        if !demands_type(occurrence.type_name()) {
            return None;
        }
        let (target_framework, reference_owner) = bind_reference(
            evaluated, owner, &occurrence.assembly, &occurrence.assembly_hash, verified,
        )?;
        Some(VerifiedAttributeReference { target_framework, reference_owner, occurrence })
    }

    pub(crate) fn decode(bytes: &[u8]) -> Option<Self> {
        let sarif: Sarif = serde_json::from_slice(bytes).ok()?;
        if sarif.version != "2.1.0" || sarif.runs.len() != 1 {
            return None;
        }
        let mut by_source = HashMap::<String, Occurrences>::new();
        let mut compilation = None;
        let mut bases = Vec::new();
        for item in sarif.runs.into_iter().flat_map(|run| run.results) {
            if item.rule_id.as_deref() == Some("CCTX0194") {
                if let Some(base) = item.message.text.as_deref().and_then(|message| serde_json::from_str(message).ok()) {
                    bases.push(base);
                }
                continue;
            }
            if item.rule_id.as_deref() == Some("CCTX0193") {
                let snapshot: CompilationInputs = serde_json::from_str(&item.message.text?).ok()?;
                if compilation.is_some()
                    || snapshot.assembly.is_empty()
                    || snapshot.sources.is_empty()
                    || snapshot.references.is_empty()
                    || snapshot
                        .sources
                        .iter()
                        .chain(&snapshot.references)
                        .any(|input| {
                            !std::path::Path::new(&input.path).is_absolute()
                                || !is_hash(&input.hash)
                        })
                {
                    return None;
                }
                compilation = Some(snapshot);
                continue;
            }
            if item.rule_id.as_deref() != Some("CCTX0192") {
                continue;
            }
            let receipt: AttributeReference = serde_json::from_str(&item.message.text?).ok()?;
            if !receipt.source.is_absolute()
                || !receipt.assembly.is_absolute()
                || receipt.start >= receipt.end
                || receipt.type_name.is_empty()
                || receipt.assembly_identity.is_empty()
                || !is_hash(&receipt.source_hash)
                || !is_hash(&receipt.assembly_hash)
            {
                return None;
            }
            let source = crate::dictionary::path::canonical_identity_key(receipt.source.to_str()?);
            by_source
                .entry(source)
                .or_default()
                .entry((receipt.start, receipt.end))
                .and_modify(|item| *item = None)
                .or_insert(Some(receipt));
        }
        let bases = compilation.as_ref().filter(|_| !bases.is_empty())
            .map(|compilation| base_occurrences::index(bases, compilation)).unwrap_or_default();
        Some(Self {
            occurrences: by_source,
            compilation,
            bases,
        })
    }

    pub(crate) fn trace_current_base_references<'a>(
        &'a self,
        evaluated: &'a EvaluatedReferences,
        owner: &str,
        revision: &str,
        verified: &mut HashMap<&'a str, Option<String>>,
    ) {
        if tracing::enabled!(target: "clean_ctx::semantic_clr_bases", tracing::Level::TRACE) {
            for base in self.bases.get(owner).into_iter().flat_map(|rows| rows.values().flatten()) {
                if let Some(reference) = base.bind(evaluated, owner, revision, verified) {
                    reference.trace(owner);
                }
            }
        }
    }

    #[cfg(test)]
    fn get(
        &self,
        owner: &str,
        revision: &str,
        span: super::CSharpSourceSpan,
        type_name: &str,
    ) -> Option<&AttributeReference> {
        self.at_occurrence(owner, revision, span)
            .filter(|receipt| receipt.type_name() == type_name)
    }

    /// Find the compiler identity for a unique source-owned occurrence.
    /// Reference ownership and currentness are checked separately by binding.
    fn at_occurrence(
        &self,
        owner: &str,
        revision: &str,
        span: super::CSharpSourceSpan,
    ) -> Option<&AttributeReference> {
        let receipt = self
            .occurrences
            .get(owner)?
            .get(&(span.start_byte, span.end_byte))?
            .as_ref()?;
        (receipt.source_hash == revision).then_some(receipt)
    }

    pub(crate) fn compilation_current<'a>(
        &'a self,
        assembly: &str,
        project_sources: &std::collections::BTreeSet<String>,
        additional_inputs: impl Iterator<Item = &'a crate::layers::meta::semantic::SemanticDependency>,
        verified: &mut HashMap<&'a str, Option<String>>,
        checked: &mut Option<bool>,
    ) -> bool {
        self.compilation.as_ref().is_some_and(|compilation| {
            compilation.assembly == assembly
                && *checked.get_or_insert_with(|| {
                    let compiled_sources: std::collections::HashSet<_> = compilation
                        .sources
                        .iter()
                        .map(|input| crate::dictionary::path::canonical_identity_key(&input.path))
                        .collect();
                    if !project_sources
                        .iter()
                        .all(|path| compiled_sources.contains(path))
                    {
                        return false;
                    }
                    compilation
                        .sources
                        .iter()
                        .chain(&compilation.references)
                        .map(|input| (input.path.as_str(), Some(input.hash.as_str())))
                        .chain(
                            additional_inputs.map(|input| {
                                (input.file_path.as_str(), input.source_hash.as_deref())
                            }),
                        )
                        .all(|(path, expected)| {
                            verified
                                .entry(path)
                                .or_insert_with(|| {
                                    crate::layers::meta::semantic::SemanticDependency::read_hash(
                                        path,
                                    )
                                })
                                .as_deref()
                                == expected
                        })
                })
        })
    }

    pub(crate) fn compilation_dependencies(
        &self,
    ) -> impl Iterator<Item = crate::layers::meta::semantic::SemanticDependency> + '_ {
        self.compilation
            .iter()
            .flat_map(|compilation| compilation.sources.iter().chain(&compilation.references))
            .map(|input| crate::layers::meta::semantic::SemanticDependency {
                file_path: input.path.clone(),
                source_hash: Some(input.hash.clone()),
            })
    }

    pub(crate) fn compilation_identity(&self) -> Option<&str> {
        Some(self.compilation.as_ref()?.assembly.as_str())
    }
}

fn bind_reference<'a>(
    evaluated: &'a EvaluatedReferences,
    owner: &str,
    assembly: &'a std::path::Path,
    assembly_hash: &str,
    verified: &mut HashMap<&'a str, Option<String>>,
) -> Option<(&'a str, &'a ReferenceOwner)> {
    let name = assembly.file_stem()?.to_str()?;
    let (target_framework, reference) = evaluated.reference(owner, name)?;
    if assembly != reference.assembly {
        return None;
    }
    let path = assembly.to_str()?;
    let hash = verified
        .entry(path)
        .or_insert_with(|| crate::layers::meta::semantic::SemanticDependency::read_hash(path));
    (hash.as_deref() == Some(assembly_hash)).then_some((target_framework, &reference.owner))
}
