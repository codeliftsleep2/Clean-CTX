use rusqlite::{Connection, params};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Endpoint {
    domain: String,
    kind: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Descriptor {
    id: String,
    revision: u32,
    subject: Endpoint,
    object: Endpoint,
    evidence: EvidenceContract,
    lifecycle: Lifecycle,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum EvidenceContract { CurrentOwnedAttachment }

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Lifecycle { ReplaceBySourceRevision }

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    id: String,
    scope: String,
    selector: String,
    role: String,
    descriptor: String,
    descriptor_revision: u32,
}

struct Plan {
    scopes: HashMap<String, HashMap<String, Rule>>,
    descriptors: HashMap<(String, u32), Descriptor>,
}

impl Plan {
    fn compile(definitions: Vec<Descriptor>, rules: Vec<Rule>) -> Result<Self, &'static str> {
        let mut plan = Self { scopes: HashMap::new(), descriptors: HashMap::new() };
        for descriptor in definitions {
            if descriptor.revision == 0 || descriptor.id.is_empty()
                || descriptor.subject.domain.is_empty() || descriptor.subject.kind.is_empty()
                || descriptor.object.domain.is_empty() || descriptor.object.kind.is_empty()
                || plan.descriptors.insert((descriptor.id.clone(), descriptor.revision), descriptor).is_some()
            {
                return Err("invalid or competing descriptor");
            }
        }
        for rule in rules {
            if rule.scope.is_empty() || rule.selector.is_empty() || rule.role.is_empty() || rule.id.is_empty()
                || !plan.descriptors.contains_key(&(rule.descriptor.clone(), rule.descriptor_revision))
                || plan.scopes.entry(rule.scope.clone()).or_default().insert(rule.selector.clone(), rule).is_some()
            {
                return Err("invalid or competing rule");
            }
        }
        Ok(plan)
    }

    fn sqlite(db: &Connection, approved: &[(&str, &str)]) -> Self {
        let mut descriptors = Vec::new();
        let mut rules = Vec::new();
        for (id, expected) in approved {
            let bytes: String = db.query_row(
                "SELECT definition FROM profile WHERE id = ?1", params![id], |row| row.get(0),
            ).unwrap();
            assert_eq!(&bytes, expected, "unapproved fixture definition");
            let profile: Profile = serde_json::from_str(&bytes).unwrap();
            descriptors.extend(profile.descriptors);
            rules.extend(profile.rules);
        }
        Self::compile(descriptors, rules).unwrap()
    }

    fn project<'a, P: NativeAttachment>(
        &'a self, scope: &str, observations: Vec<super::super::Observation<P>>,
    ) -> Output<'a, P> {
        let mut output = Output { receipts: Vec::new(), dispatches: 0, unresolved: 0 };
        let Some(rules) = self.scopes.get(scope) else { return output };
        for observation in observations {
            let super::super::Observation::Exact { selector, proof } = observation else {
                output.unresolved += 1;
                continue;
            };
            let Some(rule) = rules.get(&selector) else { continue };
            output.dispatches += 1;
            let descriptor = &self.descriptors[&(rule.descriptor.clone(), rule.descriptor_revision)];
            let site = proof.owned_site();
            // The profile can select a descriptor. It cannot disable these operators.
            // Exact native target selection is followed by owner/span qualification,
            // endpoint constraint checks and source-owned relationship projection.
            if let Some(site) = site
                && !site.source.is_empty() && !site.revision.is_empty()
                && site.start < site.end
                && site.subject_kind == descriptor.subject.kind
                && site.object_kind == descriptor.object.kind
            {
                output.receipts.push(Receipt { rule: &rule.id, role: &rule.role, descriptor, proof });
            } else {
                output.unresolved += 1;
            }
        }
        output
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    descriptors: Vec<Descriptor>,
    rules: Vec<Rule>,
}

struct Site<'a> {
    source: &'a str,
    revision: &'a str,
    start: usize,
    end: usize,
    subject_kind: &'static str,
    object_kind: &'static str,
}

trait NativeAttachment {
    fn owned_site(&self) -> Option<Site<'_>>;
}

struct Output<'a, P> {
    receipts: Vec<Receipt<'a, P>>,
    dispatches: usize,
    unresolved: usize,
}

struct Receipt<'a, P> {
    rule: &'a str,
    role: &'a str,
    descriptor: &'a Descriptor,
    proof: P,
}

mod probe;

#[test]
fn issue_192_native_continuation() {
    probe::run();
}
