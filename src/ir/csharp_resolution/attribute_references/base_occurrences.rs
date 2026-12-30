use super::{CompilationInputs, is_hash};
use serde::Deserialize;
use std::{collections::{BTreeMap, HashMap, HashSet}, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BaseOccurrence {
    source: String,
    source_hash: String,
    start: usize,
    end: usize,
    #[serde(rename = "type")]
    metadata_name: String,
    arity: usize,
    kind: BaseKind,
    assembly: String,
    assembly_identity: String,
    assembly_hash: String,
}

type SourceOccurrences = BTreeMap<(usize, usize), Option<BaseOccurrence>>;
pub(super) type BaseOccurrences = HashMap<String, SourceOccurrences>;

impl BaseOccurrence {
    pub(super) fn bind<'a>(
        &'a self,
        evaluated: &'a super::EvaluatedReferences,
        owner: &str,
        revision: &str,
        verified: &mut HashMap<&'a str, Option<String>>,
    ) -> Option<VerifiedBaseReference<'a>> {
        if self.source_hash != revision {
            return None;
        }
        let (target_framework, reference_owner) = super::bind_reference(
            evaluated, owner, Path::new(&self.assembly), &self.assembly_hash, verified,
        )?;
        Some(VerifiedBaseReference {
            occurrence: self,
            target_framework,
            reference_owner,
        })
    }
}

pub(super) struct VerifiedBaseReference<'a> {
    occurrence: &'a BaseOccurrence,
    pub(super) target_framework: &'a str,
    pub(super) reference_owner: &'a super::ReferenceOwner,
}

impl VerifiedBaseReference<'_> {
    pub(super) fn trace(self, owner: &str) {
        let base = self.occurrence;
        tracing::trace!(target: "clean_ctx::semantic_clr_bases",
            owner, start = base.start, end = base.end, identity = base.metadata_name.as_str(),
            assembly = base.assembly_identity.as_str(), kind = ?base.kind, arity = base.arity,
            target_framework = self.target_framework, reference_owner = ?self.reference_owner,
            "Qualified compiler base receipt");
    }
}

#[derive(Deserialize, Debug, Eq, PartialEq)]
enum BaseKind {
    Class,
    Interface,
}

pub(super) fn index(bases: Vec<BaseOccurrence>, compilation: &CompilationInputs) -> BaseOccurrences {
    let sources: HashSet<_> = compilation.sources.iter().map(|input| input.path.as_str()).collect();
    let references: HashMap<_, _> = compilation.references.iter()
        .map(|input| (input.path.as_str(), input.hash.as_str())).collect();
    let mut indexed = BaseOccurrences::new();
    for base in bases {
        let name = base.metadata_name.rsplit(['.', '+']).next().unwrap_or_default();
        let arity = match name.split_once('`') {
            Some((name, arity)) if !name.is_empty() => arity.parse::<usize>().ok().filter(|arity| *arity > 0),
            None if !name.is_empty() => Some(0),
            _ => None,
        };
        let valid = sources.contains(base.source.as_str())
            && Path::new(&base.source).is_absolute()
            && is_hash(&base.source_hash)
            && base.start < base.end
            && arity == Some(base.arity)
            && !base.assembly_identity.is_empty()
            && references.get(base.assembly.as_str()).copied() == Some(base.assembly_hash.as_str());
        indexed.entry(crate::dictionary::path::canonical_identity_key(&base.source))
            .or_default()
            .entry((base.start, base.end))
            .and_modify(|entry| *entry = None)
            .or_insert_with(|| valid.then_some(base));
    }
    indexed
}
