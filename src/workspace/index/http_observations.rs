//! Scoped relationship evidence attached to the existing canonical source owner.
use super::WorkspaceIndex;
use crate::semantic_intelligence::catalog::shadow::http::DurableHttpObservation;
use std::collections::{HashMap, HashSet};

fn witness_paths(observations: &[DurableHttpObservation]) -> HashSet<String> {
    observations
        .iter()
        .filter_map(DurableHttpObservation::source_witnesses)
        .flatten()
        .map(|(path, _)| path.to_owned())
        .collect()
}

impl WorkspaceIndex {
    pub(super) fn remove_http_witness_subscriptions(
        &mut self,
        owner: &str,
        observations: &[DurableHttpObservation],
    ) {
        self.remove_http_witness_paths(owner, witness_paths(observations));
    }

    fn remove_http_witness_paths(&mut self, owner: &str, paths: HashSet<String>) {
        for path in paths {
            if let std::collections::hash_map::Entry::Occupied(mut entry) =
                self.http_witness_owners.entry(path)
            {
                entry.get_mut().remove(owner);
                if entry.get().is_empty() {
                    entry.remove();
                }
            }
        }
    }

    fn reindex_http_observations(&mut self, owner: &str, mut previous: HashSet<String>) {
        for path in witness_paths(&self.semantic_coverage[owner].http_observations) {
            if previous.remove(&path) {
                continue;
            }
            self.http_witness_owners
                .entry(path)
                .or_default()
                .insert(owner.to_owned());
        }
        self.remove_http_witness_paths(owner, previous);
    }

    pub(crate) fn retire_http_file_witness(&mut self, path: &str, revision: Option<&str>) {
        let Some(owners) = self.http_witness_owners.get(path).cloned() else {
            return;
        };
        for owner in owners {
            let observations = &mut self
                .semantic_coverage
                .get_mut(&owner)
                .expect("indexed HTTP witness owner")
                .http_observations;
            let previous = witness_paths(observations);
            observations.retain(|receipt| {
                receipt.source_witnesses().is_some_and(|witnesses| {
                    witnesses
                        .into_iter()
                        .all(|(witness, expected)| witness != path || expected == revision)
                })
            });
            self.reindex_http_observations(&owner, previous);
        }
    }

    pub(crate) fn retire_http_witnesses_in_root(&mut self, root: &str) {
        let mut affected = HashMap::<_, Vec<_>>::new();
        for (path, owners) in &self.http_witness_owners {
            if crate::workspace::path_identity::is_within_root(path, root) {
                for owner in owners {
                    affected
                        .entry(owner.clone())
                        .or_default()
                        .push(path.clone());
                }
            }
        }
        for (owner, paths) in affected {
            let paths: std::collections::HashSet<_> = paths.into_iter().collect();
            let observations = &mut self
                .semantic_coverage
                .get_mut(&owner)
                .expect("indexed HTTP witness owner")
                .http_observations;
            let previous = witness_paths(observations);
            observations.retain(|receipt| {
                receipt.source_witnesses().is_some_and(|witnesses| {
                    witnesses
                        .into_iter()
                        .all(|(witness, _)| !paths.contains(witness))
                })
            });
            self.reindex_http_observations(&owner, previous);
        }
    }
    #[cfg(test)]
    pub(crate) fn http_observation_count(&self, owner: &str) -> usize {
        self.semantic_coverage
            .get(owner)
            .map_or(0, |coverage| coverage.http_observations.len())
    }
    pub(crate) fn retire_http_observations(&mut self, retired: &[DurableHttpObservation]) {
        let mut by_owner = HashMap::<_, HashMap<_, _>>::new();
        for observation in retired {
            if let Some(owner) = observation.owner().source.to_str() {
                by_owner
                    .entry(owner)
                    .or_default()
                    .insert(observation.slot_key(), observation);
            }
        }
        for (owner, retired) in by_owner {
            if let Some(coverage) = self.semantic_coverage.get_mut(owner) {
                let previous = witness_paths(&coverage.http_observations);
                coverage.http_observations.retain(|observation| {
                    !retired
                        .get(&observation.slot_key())
                        .is_some_and(|old| old.reproved_by(observation))
                });
                self.reindex_http_observations(owner, previous);
            }
        }
    }

    pub(crate) fn reconcile_http_observations(
        &mut self,
        owner: &str,
        source_hash: &str,
        observations: &[DurableHttpObservation],
    ) {
        let Some(coverage) = self.semantic_coverage.get_mut(owner) else {
            return;
        };
        if coverage.source_hash != source_hash {
            return;
        }
        let previous = witness_paths(&coverage.http_observations);
        let mut current: HashMap<_, _> = observations
            .iter()
            .map(|observation| (observation.slot_key(), observation))
            .collect();
        coverage.http_observations.retain(|prior| {
            let key = prior.slot_key();
            match current.get(&key).copied() {
                None => true,
                Some(observation) if prior.reproved_by(observation) => {
                    current.remove(&observation.slot_key());
                    true
                }
                Some(_) => false,
            }
        });
        coverage.http_observations.extend(
            observations
                .iter()
                .filter(|observation| current.contains_key(&observation.slot_key()))
                .cloned(),
        );
        self.reindex_http_observations(owner, previous);
    }
}
