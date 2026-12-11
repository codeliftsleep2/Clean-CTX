//! Finite recognition expressions. Native adapters supply each atom's evidence.
use std::num::NonZeroUsize;

use super::Refusal;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Evidence {
    Proved,
    Disproved,
    Unknown,
}

pub(crate) struct Term<Atom> {
    pub(crate) atom: Atom,
    pub(crate) negated: bool,
}

/// Alternatives of conjunctions. A term can negate an established result.
/// A compiled expression has at least one alternative.
pub(crate) struct Recognition<Atom> {
    alternatives: Vec<Vec<Term<Atom>>>,
}

impl<Atom> Recognition<Atom> {
    pub(crate) fn compile(
        alternatives: Vec<Vec<Term<Atom>>>,
        bound: NonZeroUsize,
    ) -> Result<Self, Refusal> {
        let nodes = alternatives.iter().fold(alternatives.len(), |count, clause| {
            count.saturating_add(clause.len())
        });
        if alternatives.is_empty() || nodes > bound.get() {
            return Err(Refusal::RecognitionLimit);
        }
        Ok(Self { alternatives })
    }

    pub(crate) fn evaluate(&self, mut evidence: impl FnMut(&Atom) -> Evidence) -> Evidence {
        let mut unknown_alternative = false;
        for clause in &self.alternatives {
            let mut outcome = Evidence::Proved;
            for term in clause {
                let observed = match (evidence(&term.atom), term.negated) {
                    (Evidence::Proved, true) => Evidence::Disproved,
                    (Evidence::Disproved, true) => Evidence::Proved,
                    (observed, _) => observed,
                };
                match observed {
                    Evidence::Disproved => {
                        outcome = Evidence::Disproved;
                        break;
                    }
                    Evidence::Unknown => outcome = Evidence::Unknown,
                    Evidence::Proved => {}
                }
            }
            match outcome {
                Evidence::Proved => return Evidence::Proved,
                Evidence::Unknown => unknown_alternative = true,
                Evidence::Disproved => {}
            }
        }
        if unknown_alternative {
            Evidence::Unknown
        } else {
            Evidence::Disproved
        }
    }
}
