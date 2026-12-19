//! Retain protected observations beside an existing source checkpoint.
//! Decoding a checkpoint does not grant these historical receipts live authority.
use super::partition_subscriptions::PartitionRevisions;
use super::{DurableSemanticSnapshot, OptionalExtension, SqliteStore, params};
use crate::{
    layers::meta::semantic::SemanticDependency, layers::meta::semantic_partition::PartitionRefresh,
    mcp::McpState, semantic_intelligence::catalog::shadow::http::DurableHttpObservation,
};
use std::collections::BTreeMap;

#[cfg(test)]
#[path = "../../tests/mcp/durable_http_observation.rs"]
mod tests;

impl McpState {
    pub(crate) fn record_http_observations(
        &self,
        owner: &str,
        observations: &[DurableHttpObservation],
        refresh: Option<&PartitionRefresh>,
        clr_generation: Option<u64>,
        current: &dyn Fn() -> bool,
    ) -> bool {
        let durable_path = self.durable_owner_path(owner);
        self.with_semantic_authority_update(owner, || {
            let publish = || {
                let Some(first) = observations.first() else {
                    return false;
                };
                let revision = &first.owner().source_hash;
                let native_current = || {
                    self.workspace_index_read()
                        .retained_typescript_authority(owner)
                        .is_some_and(|authority| &authority.source_hash == revision)
                };
                let current = || current() && native_current();
                let store = self.persistence_store_lock();
                let Some(sqlite) = store.as_ref().and_then(|store| store.sqlite()) else {
                    return false;
                };
                match sqlite.record_http_observations(
                    owner,
                    &durable_path,
                    observations,
                    refresh,
                    &current,
                ) {
                    Ok((recorded, retired)) => {
                        let mut index = self.workspace_index_lock();
                        index.retire_http_observations(&retired);
                        if recorded {
                            index.reconcile_http_observations(owner, revision, observations);
                            tracing::trace!(
                                target: "clean_ctx::semantic_http",
                                owner,
                                committed = observations.len(),
                                "Protected HTTP observations committed"
                            );
                        }
                        true
                    }
                    Err(error) => {
                        tracing::warn!(%error, "Could not persist protected HTTP observation");
                        false
                    }
                }
            };
            match clr_generation {
                Some(generation) => self
                    .csharp_call_authority
                    .with_current_generation(generation, publish)
                    .unwrap_or(false),
                None => publish(),
            }
        })
    }

    pub(crate) fn refresh_http_partitions(
        &self,
        refresh: &PartitionRefresh,
        current: &dyn Fn() -> bool,
    ) {
        let store = self.persistence_store_lock();
        if let Some(sqlite) = store.as_ref().and_then(|store| store.sqlite()) {
            match sqlite.apply_partition_refresh(refresh, current) {
                Ok(retired) => self
                    .workspace_index_lock()
                    .retire_http_observations(&retired),
                Err(error) => {
                    tracing::warn!(%error, "Could not retire protected HTTP observations")
                }
            }
        }
    }
}

impl SqliteStore {
    fn record_http_observations(
        &self,
        owner: &str,
        durable_path: &str,
        observations: &[DurableHttpObservation],
        refresh: Option<&PartitionRefresh>,
        current: &dyn Fn() -> bool,
    ) -> Result<(bool, Vec<DurableHttpObservation>), Box<dyn std::error::Error>> {
        let Some(first) = observations.first() else {
            return Ok((false, Vec::new()));
        };
        let revision = first.owner().source_hash.as_str();
        if observations.iter().any(|observation| {
            observation.owner().source.to_str() != Some(owner)
                || observation.owner().source_hash != revision
        }) {
            return Err("inconsistent source owners in HTTP observation batch".into());
        }
        self.partition_transaction(current, || {
            let mut partitions = observed_partition_revisions(observations)?;
            if let Some(refresh) = refresh {
                validate_http_refresh(refresh)?;
                for (key, revision) in &refresh.revisions {
                    if !crate::layers::meta::semantic_partition::record_revision(
                        &mut partitions,
                        key.clone(),
                        revision.as_str(),
                    ) {
                        return Err("competing current HTTP partition revisions".into());
                    }
                }
            }
            self.initialize_partition_subscriptions()?;
            let retired = self.retire_stale_http_partitions(&partitions)?;
            let recorded = self.update_http_observations(durable_path, revision, observations)?;
            let witnesses = observations
                .iter()
                .map(DurableHttpObservation::source_witnesses)
                .collect::<Option<Vec<_>>>()
                .ok_or("invalid HTTP source witness path")?;
            let partition_inputs = refresh
                .into_iter()
                .flat_map(|refresh| &refresh.witnesses)
                .map(|input| (input.file_path.as_str(), input.source_hash.as_deref()));
            if !SemanticDependency::revisions_current(
                witnesses.into_iter().flatten().chain(partition_inputs),
            ) {
                return Err(
                    "HTTP observation source witness changed before checkpoint commit".into(),
                );
            }
            Ok((recorded, retired))
        })
    }

    fn apply_partition_refresh(
        &self,
        refresh: &PartitionRefresh,
        current: &dyn Fn() -> bool,
    ) -> Result<Vec<DurableHttpObservation>, Box<dyn std::error::Error>> {
        validate_http_refresh(refresh)?;
        self.partition_transaction(current, || {
            self.initialize_partition_subscriptions()?;
            let partitions = refresh
                .revisions
                .iter()
                .map(|(key, revision)| (key.clone(), revision.as_str()))
                .collect();
            let retired = self.retire_stale_http_partitions(&partitions)?;
            if !SemanticDependency::all_current(&refresh.witnesses) {
                return Err("HTTP partition witnesses changed before retirement commit".into());
            }
            Ok(retired)
        })
    }

    fn update_http_observations(
        &self,
        owner: &str,
        revision: &str,
        observations: &[DurableHttpObservation],
    ) -> Result<bool, Box<dyn std::error::Error>> {
        let Some(context) = self.current_context_id(owner)? else {
            return Ok(false);
        };
        let row = self
            .conn
            .query_row(
                "SELECT s.semantic_version, s.edges_json FROM semantic_edge_snapshots s
             JOIN contexts c ON c.id = s.context_id
             WHERE c.id = ?1 AND c.source_hash = ?2 AND s.source_hash = ?2 AND s.file_path = ?3
               AND s.semantic_version = (
                   SELECT MAX(latest.semantic_version) FROM semantic_edge_snapshots latest
                   WHERE latest.context_id = s.context_id
               )",
                params![context, revision, owner],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?;
        let Some((version, json)) = row else {
            return Ok(false);
        };
        let mut snapshot: DurableSemanticSnapshot = serde_json::from_str(&json)?;
        if snapshot.file_path != owner
            || snapshot.source_hash != revision
            || i64::try_from(snapshot.version)? != version
        {
            return Err("inconsistent owner checkpoint for HTTP observation".into());
        }
        let mut replacements: std::collections::HashMap<_, _> = observations
            .iter()
            .map(|observation| (observation.slot_key(), observation))
            .collect();
        if replacements.len() != observations.len() {
            return Err("competing HTTP observations for one source slot".into());
        }
        let before = snapshot.http_observations.len();
        snapshot.http_observations.retain(|prior| {
            let key = prior.slot_key();
            match replacements.get(&key).copied() {
                None => true,
                Some(current) if prior.reproved_by(current) => {
                    replacements.remove(&current.slot_key());
                    true
                }
                Some(_) => false,
            }
        });
        if snapshot.http_observations.len() == before && replacements.is_empty() {
            return Ok(true);
        }
        snapshot.http_observations.extend(
            observations
                .iter()
                .filter(|observation| replacements.contains_key(&observation.slot_key()))
                .cloned(),
        );
        self.write_http_observations(&context, version, &snapshot)?;
        Ok(true)
    }

    fn retire_stale_http_partitions(
        &self,
        observed: &PartitionRevisions<'_>,
    ) -> Result<Vec<DurableHttpObservation>, Box<dyn std::error::Error>> {
        let mut retired = Vec::new();
        for (context, version) in self.stale_partition_checkpoints(observed)? {
            let (owner, revision, json): (String, String, String) = self.conn.query_row(
                "SELECT file_path, source_hash, edges_json FROM semantic_edge_snapshots
                 WHERE context_id = ?1 AND semantic_version = ?2",
                params![context, version],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
            let mut snapshot: DurableSemanticSnapshot = serde_json::from_str(&json)?;
            if snapshot.file_path != owner
                || snapshot.source_hash != revision
                || i64::try_from(snapshot.version)? != version
            {
                return Err("inconsistent owner checkpoint for partition retirement".into());
            }
            let previous = std::mem::take(&mut snapshot.http_observations);
            for receipt in previous {
                let mut current = true;
                for subscription in receipt.partition_subscriptions() {
                    let (key, revision) = subscription?;
                    if observed.get(&key).is_some_and(|now| *now != revision) {
                        current = false;
                        break;
                    }
                }
                if current {
                    snapshot.http_observations.push(receipt);
                } else {
                    retired.push(receipt);
                }
            }
            self.write_http_observations(&context, version, &snapshot)?;
        }
        Ok(retired)
    }

    fn write_http_observations(
        &self,
        context: &str,
        version: i64,
        snapshot: &DurableSemanticSnapshot,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.conn.execute(
            "UPDATE semantic_edge_snapshots SET edges_json = ?1
             WHERE context_id = ?2 AND semantic_version = ?3",
            params![serde_json::to_string(snapshot)?, context, version],
        )?;
        self.replace_partition_subscriptions(
            context,
            version,
            "http",
            snapshot
                .http_observations
                .iter()
                .flat_map(DurableHttpObservation::partition_subscriptions),
        )
    }
}

fn validate_http_refresh(refresh: &PartitionRefresh) -> Result<(), Box<dyn std::error::Error>> {
    if !refresh.belongs_to("http") {
        return Err("Partition refresh belongs to a different domain".into());
    }
    Ok(())
}

fn observed_partition_revisions(
    observations: &[DurableHttpObservation],
) -> Result<PartitionRevisions<'_>, Box<dyn std::error::Error>> {
    let mut partitions = BTreeMap::new();
    for observation in observations {
        for subscription in observation.partition_subscriptions() {
            let (key, revision) = subscription?;
            if !crate::layers::meta::semantic_partition::record_revision(
                &mut partitions,
                key,
                revision,
            ) {
                return Err("competing HTTP observations for one partition revision".into());
            }
        }
    }
    Ok(partitions)
}
