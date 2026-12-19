//! Finite recognition expressions. Native adapters supply each atom's evidence.
use std::num::NonZeroUsize;

use super::Refusal;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Evidence {
    Proved,
    Disproved,
    Unknown,
}

impl Evidence {
    pub(crate) fn negate(self) -> Self {
        match self {
            Self::Proved => Self::Disproved,
            Self::Disproved => Self::Proved,
            Self::Unknown => Self::Unknown,
        }
    }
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
        validate_bound(&alternatives, bound)?;
        Ok(Self { alternatives })
    }

    pub(crate) fn evaluate<'a>(
        &'a self,
        mut evidence: impl FnMut(&'a Atom) -> Evidence,
    ) -> Evidence {
        let mut unknown_alternative = false;
        for clause in &self.alternatives {
            let mut outcome = Evidence::Proved;
            for term in clause {
                let observed = evidence(&term.atom);
                let observed = if term.negated {
                    observed.negate()
                } else {
                    observed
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

pub(super) fn validate_bound<T>(
    alternatives: &[Vec<T>],
    bound: NonZeroUsize,
) -> Result<(), Refusal> {
    let mut remaining = bound.get().checked_sub(alternatives.len())
        .filter(|_| !alternatives.is_empty())
        .ok_or(Refusal::RecognitionLimit)?;
    for clause in alternatives {
        remaining = remaining.checked_sub(clause.len()).ok_or(Refusal::RecognitionLimit)?;
    }
    Ok(())
}
