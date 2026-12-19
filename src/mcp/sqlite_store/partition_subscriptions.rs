//! Reverse subscriptions to revisioned semantic partitions in the canonical checkpoint store.
use super::{SqliteStore, params};
use std::collections::{BTreeMap, BTreeSet};

pub(super) type PartitionRevisions<'a> = BTreeMap<String, &'a str>;

impl SqliteStore {
    pub(super) fn initialize_partition_subscriptions(&self) -> Result<(), rusqlite::Error> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS semantic_partition_subscriptions (
                partition_key TEXT NOT NULL,
                revision TEXT NOT NULL,
                context_id TEXT NOT NULL,
                semantic_version INTEGER NOT NULL,
                PRIMARY KEY (partition_key, revision, context_id, semantic_version),
                FOREIGN KEY (context_id, semantic_version) REFERENCES semantic_edge_snapshots
                    (context_id, semantic_version) ON DELETE CASCADE
            );
            CREATE INDEX IF NOT EXISTS semantic_partition_subscription_snapshot
                ON semantic_partition_subscriptions (context_id, semantic_version);",
        )
    }

    pub(super) fn stale_partition_checkpoints(
        &self,
        observed: &PartitionRevisions<'_>,
    ) -> Result<BTreeSet<(String, i64)>, rusqlite::Error> {
        let mut affected = BTreeSet::new();
        let mut subscribed = self.conn.prepare_cached(
            "SELECT d.context_id, d.semantic_version FROM semantic_partition_subscriptions d
             JOIN semantic_edge_snapshots s USING (context_id, semantic_version)
             JOIN contexts c ON c.id = d.context_id
             WHERE d.partition_key = ?1 AND d.revision <> ?2 AND s.source_hash = c.source_hash
              AND d.semantic_version = (SELECT MAX(v.semantic_version) FROM semantic_edge_snapshots v WHERE v.context_id = d.context_id)
              AND c.id = (SELECT newest.id FROM contexts newest WHERE newest.file_path = c.file_path ORDER BY newest.updated_at DESC LIMIT 1)",
        )?;
        for (key, revision) in observed {
            let rows = subscribed.query_map(params![key, revision], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })?;
            for row in rows {
                affected.insert(row?);
            }
        }
        Ok(affected)
    }

    pub(super) fn replace_partition_subscriptions<'a>(
        &self,
        context: &str,
        version: i64,
        domain: &str,
        subscriptions: impl IntoIterator<Item = Result<(String, &'a str), serde_json::Error>>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        use crate::layers::meta::semantic_partition::{record_revision, subscription_domain};
        let mut reconciled = PartitionRevisions::new();
        for subscription in subscriptions {
            let (key, revision) = subscription?;
            if subscription_domain(&key).as_deref() != Some(domain) {
                return Err("Partition subscription belongs to a different domain".into());
            }
            if !record_revision(&mut reconciled, key, revision) {
                return Err("Competing revisions for one partition subscription".into());
            }
        }
        self.conn.execute(
            "DELETE FROM semantic_partition_subscriptions
             WHERE context_id = ?1 AND semantic_version = ?2
               AND json_extract(partition_key, '$[0]') = ?3",
            params![context, version, domain],
        )?;
        let mut insert = self.conn.prepare_cached(
            "INSERT OR IGNORE INTO semantic_partition_subscriptions
                (partition_key, revision, context_id, semantic_version) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for (key, revision) in reconciled {
            insert.execute(params![key, revision, context, version])?;
        }
        Ok(())
    }
    pub(super) fn partition_transaction<T>(
        &self,
        current: &dyn Fn() -> bool,
        operation: impl FnOnce() -> Result<T, Box<dyn std::error::Error>>,
    ) -> Result<T, Box<dyn std::error::Error>> {
        self.begin_transaction()?;
        let result = operation().and_then(|value| {
            if !current() {
                return Err("Semantic partition authority changed before commit".into());
            }
            self.commit()?;
            Ok(value)
        });
        if result.is_err() {
            let _ = self.rollback();
        }
        result
    }
}
