use super::{CandidateIndex, Evidence, Recognition, Refusal, Rule};
use crate::semantic_intelligence::recognition::Term;
use std::num::NonZeroUsize;

#[cfg(feature = "csharp")]
#[test]
fn reconciled_candidate_buckets_require_complete_unresolved_coverage() {
    use super::BoundedBuckets;
    let lookup = |rows: &[(u8, u8)]| {
        BoundedBuckets::compile_scoped(rows.iter().copied(), NonZeroUsize::MIN)
            .qualified_bucket(&1, &0)
            .map(<[u8]>::to_vec)
    };
    assert_eq!(lookup(&[(1, 9), (2, 8), (2, 7)]), Ok(vec![9]));
    assert_eq!(lookup(&[]), Err(Refusal::MissingProof));
    assert_eq!(
        lookup(&[(1, 9), (0, 8)]),
        Err(Refusal::UndeterminedApplicability)
    );
    assert_eq!(lookup(&[(1, 9), (1, 8)]), Err(Refusal::CandidateLimit));
    assert_eq!(
        lookup(&[(1, 9), (0, 8), (0, 7)]),
        Err(Refusal::CandidateLimit)
    );
}

fn row(
    key: &'static str,
    slot: &'static str,
    claim: &'static str,
    origin: &'static str,
) -> (&'static str, Rule<&'static str, &'static str, &'static str>) {
    (
        key,
        Rule {
            slot,
            claim,
            origin,
            recognition: Recognition::compile(
                vec![vec![Term {
                    atom: origin,
                    negated: false,
                }]],
                NonZeroUsize::new(2).unwrap(),
            )
            .unwrap(),
        },
    )
}

#[test]
fn semantic_rule_candidates_reconcile_claims_without_hiding_independent_slots() {
    let rules = [
        row("api", "role", "component", "base"),
        row("api", "tag", "exported", "independent"),
        row("api", "role", "component", "alias"),
        row("api", "role", "service", "competing"),
        row("other", "role", "service", "irrelevant"),
    ];
    let plan = CandidateIndex::compile(rules, NonZeroUsize::new(4).unwrap()).unwrap();
    let mut authorizations = 0;
    let missing = plan.resolve_unique("api", &"missing", || {
        authorizations += 1;
        Ok(|_: &&str| Evidence::Proved)
    });
    assert_eq!(missing.err(), Some(Refusal::MissingProof));
    assert_eq!(authorizations, 0);
    assert_eq!(
        plan.resolve_unique("api", &"z", || Ok(|_: &&str| Evidence::Proved)).err(),
        Some(Refusal::MissingProof),
    );
    let (claim, origins) = plan
        .resolve_unique("api", &"role", || {
            authorizations += 1;
            Ok(|origin: &&str| match *origin {
                "base" | "alias" => Evidence::Proved,
                "competing" => Evidence::Disproved,
                _ => panic!("an unrelated dispatch key or projection slot was evaluated"),
            })
        })
        .unwrap()
        .into_parts();
    assert_eq!(authorizations, 1);
    assert_eq!(*claim, "component");
    assert_eq!(origins.copied().collect::<Vec<_>>(), ["base", "alias"]);
    assert_eq!(
        plan.resolve_unique("api", &"role", || Ok(|_: &&str| Evidence::Proved))
            .err(),
        Some(Refusal::CompetingProof),
    );
    let (claim, _) = plan
        .resolve_unique("api", &"tag", || Ok(|_: &&str| Evidence::Proved))
        .unwrap()
        .into_parts();
    assert_eq!(*claim, "exported");
    assert_eq!(
        plan.resolve_unique("api", &"role", || Ok(|_: &&str| Evidence::Disproved))
            .err(),
        Some(Refusal::NoApplicableRule),
    );
}

#[test]
fn semantic_rule_candidates_reuse_atom_evidence_within_one_resolution() {
    let with_shared_conditions = || {
        let mut rule = row("api", "role", "component", "base");
        rule.1.recognition = Recognition::compile(
            vec![vec![
                Term {
                    atom: "identity",
                    negated: false,
                },
                Term {
                    atom: "operand",
                    negated: false,
                },
            ]],
            NonZeroUsize::new(3).unwrap(),
        )
        .unwrap();
        rule
    };
    let base = with_shared_conditions();
    let mut equivalent = with_shared_conditions();
    equivalent.1.origin = "extension";
    let plan = CandidateIndex::compile([base, equivalent], NonZeroUsize::new(2).unwrap())
        .unwrap();
    let mut observations = 0;
    for expected in [Evidence::Proved, Evidence::Unknown] {
        let result = plan.resolve_unique("api", &"role", || {
            Ok(|_: &&str| {
                observations += 1;
                expected
            })
        });
        match expected {
            Evidence::Proved => assert_eq!(result.unwrap().into_parts().1.count(), 2),
            _ => assert_eq!(result.err(), Some(Refusal::UndeterminedApplicability)),
        }
    }
    assert_eq!(observations, 4);
}

#[test]
fn semantic_rule_candidates_refuse_per_key_overflow() {
    let rules = [
        row("api", "role", "component", "base"),
        row("api", "role", "component", "extension"),
    ];
    assert_eq!(
        CandidateIndex::compile(rules, NonZeroUsize::MIN).err(),
        Some(Refusal::CandidateLimit),
    );
}

#[test]
fn semantic_rule_candidates_preserve_unknown_through_negation_and_composition() {
    let recognition = Recognition::compile(
        vec![
            vec![
                Term {
                    atom: "scope",
                    negated: false,
                },
                Term {
                    atom: "old_version",
                    negated: true,
                },
            ],
            vec![Term {
                atom: "alternate",
                negated: false,
            }],
        ],
        NonZeroUsize::new(5).unwrap(),
    )
    .unwrap();
    assert_eq!(
        recognition.evaluate(|atom| match *atom {
            "scope" => Evidence::Proved,
            "old_version" => Evidence::Unknown,
            _ => Evidence::Disproved,
        }),
        Evidence::Unknown
    );
    assert_eq!(
        recognition.evaluate(|atom| match *atom {
            "scope" | "alternate" => Evidence::Proved,
            _ => Evidence::Unknown,
        }),
        Evidence::Proved
    );
    assert_eq!(
        recognition.evaluate(|atom| match *atom {
            "old_version" => Evidence::Unknown,
            _ => Evidence::Disproved,
        }),
        Evidence::Disproved
    );
    assert_eq!(
        recognition.evaluate(|atom| match *atom {
            "scope" => Evidence::Proved,
            _ => Evidence::Disproved,
        }),
        Evidence::Proved
    );
    assert_eq!(
        Recognition::compile(
            vec![vec![Term {
                atom: "scope",
                negated: false
            }]],
            NonZeroUsize::MIN
        )
        .err(),
        Some(Refusal::RecognitionLimit),
    );
}

#[test]
fn semantic_rule_candidates_unknown_blocks_only_the_affected_slot() {
    let rules = [
        row("api", "role", "component", "base"),
        row("api", "role", "service", "uncertain"),
        row("api", "tag", "exported", "independent"),
    ];
    let plan = CandidateIndex::compile(rules, NonZeroUsize::new(3).unwrap()).unwrap();
    let evidence = |origin: &&str| {
        if *origin == "uncertain" {
            Evidence::Unknown
        } else {
            Evidence::Proved
        }
    };
    assert_eq!(
        plan.resolve_unique("api", &"role", || Ok(evidence)).err(),
        Some(Refusal::UndeterminedApplicability)
    );
    let (tag, _) = plan
        .resolve_unique("api", &"tag", || Ok(evidence))
        .unwrap()
        .into_parts();
    assert_eq!(*tag, "exported");
}
