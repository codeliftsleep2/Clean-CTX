//! Domain-qualified partition subscriptions at the durable lifecycle boundary.
use super::semantic::SemanticDependency;
use serde::Serialize;
use std::collections::{BTreeMap, btree_map::Entry};

pub(crate) fn subscription_key(
    domain: &str,
    key: &impl Serialize,
) -> Result<String, serde_json::Error> {
    serde_json::to_string(&(domain, key))
}

pub(crate) fn subscription_domain(key: &str) -> Option<String> {
    let (domain, _): (String, serde::de::IgnoredAny) = serde_json::from_str(key).ok()?;
    Some(domain)
}

/// Repeated observations of one revision agree. A competing observation
/// leaves the first revision intact so callers can refuse the whole batch.
pub(crate) fn record_revision<'a, Revision: AsRef<str> + From<&'a str>>(
    revisions: &mut BTreeMap<String, Revision>,
    key: String,
    revision: &'a str,
) -> bool {
    match revisions.entry(key) {
        Entry::Vacant(entry) => {
            entry.insert(Revision::from(revision));
            true
        }
        Entry::Occupied(entry) => entry.get().as_ref() == revision,
    }
}

/// A complete observed revision of a domain's typed candidate bucket.
#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PartitionRevision<Key> {
    pub(crate) key: Key,
    pub(crate) revision: String,
}

#[derive(Default)]
pub(crate) struct PartitionRefresh {
    pub(crate) revisions: BTreeMap<String, String>,
    pub(crate) witnesses: Vec<SemanticDependency>,
}

impl PartitionRefresh {
    pub(crate) fn belongs_to(&self, domain: &str) -> bool {
        self.revisions
            .keys()
            .all(|key| subscription_domain(key).as_deref() == Some(domain))
    }
}
