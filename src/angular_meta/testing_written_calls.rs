//! Written testing calls selected from a shared embedded compatibility profile.

use crate::ir::invocation_evidence::{InvocationEvidenceView, InvocationOccurrence};
use crate::meta_util::LexicalRegions;
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Role {
    Suite,
    Test,
    AssignedMock,
    MemberSpy,
    ModuleMock,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Row<'a> {
    callee: &'a str,
    role: Role,
    #[serde(default)]
    relevance: bool,
}

struct Profile {
    calls: BTreeMap<&'static str, Role>,
    relevance: Vec<String>,
}

fn profile() -> &'static Profile {
    static PROFILE: OnceLock<Profile> = OnceLock::new();
    PROFILE.get_or_init(|| {
        let rows = crate::semantic_intelligence::compile_reference(
            include_str!("testing-written-reference.json"),
            |row: Row<'static>| {
                (!row.callee.contains('$') && row.callee.split('.').all(super::identifier_like))
                    .then_some((row.callee, row))
            },
        ).expect("valid written testing call reference");
        let relevance = rows.iter().filter(|(_, row)| row.relevance)
            .map(|(callee, _)| format!("{callee}(")).collect();
        let calls = rows.into_iter().map(|(callee, row)| (callee, row.role)).collect();
        Profile { calls, relevance }
    })
}

pub(super) fn is_relevant(source: &str) -> bool {
    profile().relevance.iter().any(|needle| source.contains(needle))
}

#[derive(Clone, Copy)]
pub(super) struct Site {
    pub(super) start: usize,
    pub(super) open: usize,
}

#[derive(Default)]
pub(super) struct Calls(BTreeMap<Role, Vec<Site>>);

impl Calls {
    pub(super) fn collect(source: &str, regions: &LexicalRegions) -> Self {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| counts.angular_written_testing_call_scans += 1);
        let mut by_role = Calls::default();
        let profile = profile();
        for (open, _) in source.match_indices('(') {
            let start = source.as_bytes()[..open].iter().rposition(|byte| {
                !(byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.'))
            }).map_or(0, |previous| previous + 1);
            let Some(role) = source.get(start..open).and_then(|callee| profile.calls.get(callee)) else {
                continue;
            };
            if !regions.contains(start) {
                by_role.0.entry(*role).or_default().push(Site { start, open });
            }
        }
        by_role
    }

    pub(super) fn from_invocations(
        source: &str,
        regions: &LexicalRegions,
        view: &InvocationEvidenceView<'_>,
        mut inspect: impl FnMut(&InvocationOccurrence),
    ) -> Self {
        let mut calls = Calls::default();
        let profile = profile();
        let bytes = source.as_bytes();
        for call in view.occurrences() {
            inspect(call);
            let Some(callee) = call.callee().reference_span() else { continue };
            let (start, open) = (callee.start_byte(), callee.end_byte());
            if bytes.get(open) != Some(&b'(')
                || start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || matches!(bytes[start - 1], b'_' | b'.'))
            {
                continue;
            }
            let Some(role) = view.slice(callee).ok().and_then(|name| profile.calls.get(name)) else {
                continue;
            };
            if !regions.contains(start) {
                calls.0.entry(*role).or_default().push(Site { start, open });
            }
        }
        calls
    }

    pub(super) fn for_role(&self, role: Role) -> impl Iterator<Item = Site> + '_ {
        self.0.get(&role).into_iter().flatten().copied()
    }
}
