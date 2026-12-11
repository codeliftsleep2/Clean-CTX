use rusqlite::{Connection, params};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Capability {
    ExactAttachedMetadata,
    ExactCallable,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    revision: u32,
    scope: String,
    rules: Vec<Rule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    id: String,
    selector: String,
    capability: Capability,
    classification: String,
}

struct Catalog {
    scopes: HashMap<String, Scope>,
}

#[derive(Default)]
struct Scope {
    selectors: HashMap<String, (u32, Rule)>,
    demands: HashSet<Capability>,
}

impl Catalog {
    // This fixture catalog pins exact approved bytes supplied by the test.
    // Production trust and activation belong outside the evaluator.
    fn load(db: &Connection, trusted: &[(&str, &str)]) -> Result<Self, String> {
        let mut scopes = HashMap::<String, Scope>::new();
        let mut ids = HashSet::new();
        for (id, expected) in trusted {
            let bytes: String = db.query_row(
                "SELECT profile FROM definitions WHERE id = ?1", params![id],
                |row| row.get(0),
            ).map_err(|error| error.to_string())?;
            if bytes != *expected {
                return Err("profile bytes differ from trust input".into());
            }
            let profile: Profile = serde_json::from_str(&bytes).map_err(|error| error.to_string())?;
            if profile.scope.is_empty() || profile.revision == 0 || profile.rules.is_empty() {
                return Err("incomplete profile".into());
            }
            let scope = scopes.entry(profile.scope).or_default();
            for rule in profile.rules {
                scope.demands.insert(rule.capability);
                if rule.id.is_empty() || rule.selector.is_empty() || rule.classification.is_empty()
                    || !ids.insert((id.to_string(), rule.id.clone()))
                    || scope.selectors.insert(rule.selector.clone(), (profile.revision, rule)).is_some()
                {
                    return Err("incomplete or competing rule".into());
                }
            }
        }
        Ok(Self { scopes })
    }
}

enum Observation<Proof> {
    Exact { selector: String, proof: Proof },
    Unresolved(Proof),
}

trait Authority {
    type Proof;
    fn scope(&self) -> &str;
    fn supports(&self, capability: Capability) -> bool;
    fn acquire(&mut self) -> Result<Vec<Observation<Self::Proof>>, String>;
}

struct Claim<'a, Proof> {
    classification: &'a str,
    rule: &'a str,
    revision: u32,
    proof: Proof,
}

struct Evaluation<'a, Proof> {
    claims: Vec<Claim<'a, Proof>>,
    unsupported: Vec<Capability>,
    unresolved: Vec<Proof>,
}

fn evaluate<'a, A: Authority>(
    catalog: &'a Catalog, authority: &mut A,
) -> Result<Evaluation<'a, A::Proof>, String> {
    let mut out = Evaluation { claims: Vec::new(), unsupported: Vec::new(), unresolved: Vec::new() };
    let Some(scope) = catalog.scopes.get(authority.scope()) else { return Ok(out) };
    let demands = &scope.demands;
    out.unsupported.extend(demands.iter().copied().filter(|capability| !authority.supports(*capability)));
    // This pilot implements one operator. No other capability can enter this projection.
    if !authority.supports(Capability::ExactAttachedMetadata)
        || !demands.contains(&Capability::ExactAttachedMetadata)
    {
        return Ok(out);
    }
    for observation in authority.acquire()? {
        match observation {
            Observation::Unresolved(proof) => out.unresolved.push(proof),
            Observation::Exact { selector, proof } => {
                let Some((revision, rule)) = scope.selectors.get(&selector) else { continue };
                if rule.capability == Capability::ExactAttachedMetadata {
                    out.claims.push(Claim {
                        classification: &rule.classification, rule: &rule.id,
                        revision: *revision, proof,
                    });
                }
            }
        }
    }
    Ok(out)
}

mod adapters;

#[test]
fn issue_192_native_cross_language() {
    adapters::run();
}
