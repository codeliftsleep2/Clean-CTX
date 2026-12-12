//! SQLite catalog admission and activation.
//! The runtime opens the catalog read-only. Installation remains operator-owned.
use super::{Error as CompileError, Package, Plan};
use rusqlite::{Connection, params};
use rusqlite::{OptionalExtension, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroUsize,
    sync::Arc,
};

const DDL: &str = "
PRAGMA user_version = 1;
CREATE TABLE knowledge_package (
    namespace TEXT NOT NULL,
    revision INTEGER NOT NULL CHECK (revision > 0),
    bytes BLOB NOT NULL,
    PRIMARY KEY (namespace, revision)
) STRICT;
CREATE TABLE descriptor_revision (
    name TEXT NOT NULL,
    revision INTEGER NOT NULL CHECK (revision > 0),
    definition BLOB NOT NULL,
    PRIMARY KEY (name, revision)
) STRICT;
CREATE TABLE active_catalog (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    epoch INTEGER NOT NULL CHECK (epoch > 0),
    packages TEXT NOT NULL
) STRICT;";

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub(super) struct Revision {
    pub(super) namespace: String,
    pub(super) revision: u64,
}
use serde::{Deserialize, Serialize};

/// Trusted by the calling catalog owner. Package payloads cannot write these
/// grants. Revocation takes precedence over an exact pinned digest.
pub(super) struct Trust {
    pub(super) approved: BTreeMap<Revision, [u8; 32]>,
    pub(super) revoked: BTreeSet<Revision>,
    pub(super) delegated_packages: BTreeMap<Revision, Arc<BTreeSet<String>>>,
}

#[derive(Debug, thiserror::Error)]
pub(super) enum Error {
    #[error("sqlite catalog operation failed")]
    Sql(#[from] rusqlite::Error),
    #[error("invalid catalog payload")]
    Json(#[from] serde_json::Error),
    #[error("catalog revision is not trusted")]
    Untrusted,
    #[error("catalog schema is incompatible")]
    Schema,
    #[error("invalid package or active generation")]
    Invalid,
    #[error("package identity already contains different bytes")]
    RevisionCollision,
    #[error("active generation changed")]
    HeadChanged,
    #[error("compiled catalog rejected definitions: {0:?}")]
    Compile(CompileError),
}

#[derive(Clone, Copy)]
pub(super) struct Limits {
    pub(super) packages: NonZeroUsize,
    pub(super) package_bytes: NonZeroUsize,
    pub(super) candidates: NonZeroUsize,
    pub(super) expression: NonZeroUsize,
}

pub(super) struct Snapshot<Claim> {
    pub(super) epoch: u64,
    pub(super) revisions: Vec<Revision>,
    pub(super) plan: Arc<Plan<Claim>>,
}

pub(super) fn initialize(db: &mut Connection) -> Result<(), Error> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let count: u32 = tx.query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get(0))?;
    let version: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if count != 0 || version != 0 {
        return Err(Error::Schema);
    }
    tx.execute_batch(DDL)?;
    tx.commit()?;
    Ok(())
}

fn check_schema(db: &Connection) -> Result<(), Error> {
    let expected = Connection::open_in_memory()?;
    expected.execute_batch(DDL)?;
    let schema = |connection: &Connection| -> rusqlite::Result<Vec<(String, String, String)>> {
        let mut query = connection.prepare(
            "SELECT type, name, sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY type, name LIMIT 4",
        )?;
        query
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect()
    };
    let version: u32 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version != 1 || schema(db)? != schema(&expected)? {
        return Err(Error::Schema);
    }
    Ok(())
}

pub(super) fn admit(
    bytes: &[u8],
    trust: &Trust,
    limits: Limits,
) -> Result<(Revision, Package), Error> {
    if bytes.len() > limits.package_bytes.get() {
        return Err(Error::Invalid);
    }
    let package: Package = serde_json::from_slice(bytes)?;
    let revision = Revision {
        namespace: package.namespace.clone(),
        revision: package.revision,
    };
    if package.schema != super::model::SCHEMA
        || package.operator_abi != super::model::OPERATOR_ABI
        || package.revision == 0
        || package.revision > i64::MAX as u64
    {
        return Err(Error::Invalid);
    }
    let digest: [u8; 32] = Sha256::digest(bytes).into();
    if trust.revoked.contains(&revision) || trust.approved.get(&revision) != Some(&digest) {
        return Err(Error::Untrusted);
    }
    if let Some(allowed) = trust.delegated_packages.get(&revision)
        && (package.http_domain.is_some()
            || package
                .rules
                .iter()
                .any(|rule| !allowed.contains(&rule.native_package)))
    {
        return Err(Error::Untrusted);
    }
    Ok((revision, package))
}

pub(super) fn install(
    db: &mut Connection,
    bytes: &[u8],
    trust: &Trust,
    limits: Limits,
) -> Result<Revision, Error> {
    let (id, package) = admit(bytes, trust, limits)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    check_schema(&tx)?;
    let same: Option<bool> = tx
        .query_row(
            "SELECT bytes = ?3 FROM knowledge_package WHERE namespace = ?1 AND revision = ?2",
            params![id.namespace, id.revision, bytes],
            |row| row.get(0),
        )
        .optional()?;
    match same {
        Some(false) => return Err(Error::RevisionCollision),
        Some(true) => {}
        None => {
            tx.execute(
                "INSERT INTO knowledge_package VALUES (?1, ?2, ?3)",
                params![id.namespace, id.revision, bytes],
            )?;
        }
    }
    for descriptor in package.descriptors {
        if descriptor.revision == 0
            || descriptor.revision > i64::MAX as u64
            || !descriptor.name.starts_with(&format!("{}:", id.namespace))
        {
            return Err(Error::Invalid);
        }
        let definition = serde_json::to_vec(&descriptor)?;
        let existing: Option<bool> = tx
            .query_row(
                "SELECT definition = ?3 FROM descriptor_revision WHERE name = ?1 AND revision = ?2",
                params![descriptor.name, descriptor.revision, definition],
                |row| row.get(0),
            )
            .optional()?;
        match existing {
            Some(false) => return Err(Error::RevisionCollision),
            Some(true) => {}
            None => {
                tx.execute(
                    "INSERT INTO descriptor_revision VALUES (?1, ?2, ?3)",
                    params![descriptor.name, descriptor.revision, definition],
                )?;
            }
        }
    }
    tx.commit()?;
    Ok(id)
}

fn compile<Claim: Eq>(
    db: &Connection,
    revisions: &[Revision],
    trust: &Trust,
    limits: Limits,
    claim: impl Fn(&str) -> Option<Claim>,
) -> Result<Arc<Plan<Claim>>, Error> {
    if revisions.is_empty() || revisions.len() > limits.packages.get() {
        return Err(Error::Invalid);
    }
    let mut packages = Vec::with_capacity(revisions.len());
    for id in revisions {
        let bytes: Vec<u8> = db.query_row(
            "SELECT bytes FROM knowledge_package
             WHERE namespace = ?1 AND revision = ?2 AND length(bytes) <= ?3",
            params![id.namespace, id.revision, limits.package_bytes.get()],
            |row| row.get(0),
        )?;
        let (admitted, package) = admit(&bytes, trust, limits)?;
        if admitted != *id {
            return Err(Error::Invalid);
        }
        for descriptor in &package.descriptors {
            let definition = serde_json::to_vec(descriptor)?;
            let matches: bool = db.query_row(
                "SELECT definition = ?3 FROM descriptor_revision WHERE name = ?1 AND revision = ?2",
                params![descriptor.name, descriptor.revision, definition],
                |row| row.get(0),
            )?;
            if !matches {
                return Err(Error::RevisionCollision);
            }
        }
        packages.push(package);
    }
    Plan::compile(packages, limits.candidates, limits.expression, claim)
        .map(Arc::new)
        .map_err(Error::Compile)
}

pub(super) fn activate<Claim: Eq>(
    db: &mut Connection,
    expected_epoch: Option<u64>,
    revisions: &[Revision],
    trust: &Trust,
    limits: Limits,
    claim: impl Fn(&str) -> Option<Claim>,
) -> Result<Snapshot<Claim>, Error> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    check_schema(&tx)?;
    let current: Option<u64> = tx
        .query_row(
            "SELECT epoch FROM active_catalog WHERE singleton = 1",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if current != expected_epoch {
        return Err(Error::HeadChanged);
    }
    let plan = compile(&tx, revisions, trust, limits, claim)?;
    let epoch = current.unwrap_or(0).checked_add(1).ok_or(Error::Invalid)?;
    let head = serde_json::to_string(revisions)?;
    if head.len() > limits.package_bytes.get() {
        return Err(Error::Invalid);
    }
    tx.execute(
        "INSERT INTO active_catalog VALUES (1, ?1, ?2)
         ON CONFLICT(singleton) DO UPDATE SET epoch = excluded.epoch, packages = excluded.packages",
        params![epoch, head],
    )?;
    tx.commit()?;
    Ok(Snapshot {
        epoch,
        revisions: revisions.to_vec(),
        plan,
    })
}

pub(super) fn load<Claim: Eq>(
    db: &mut Connection,
    trust: &Trust,
    limits: Limits,
    claim: impl Fn(&str) -> Option<Claim>,
) -> Result<Snapshot<Claim>, Error> {
    let tx = db.transaction()?;
    check_schema(&tx)?;
    let (epoch, contents): (u64, String) = tx.query_row(
        "SELECT epoch, packages FROM active_catalog WHERE singleton = 1 AND length(packages) <= ?1",
        [limits.package_bytes.get()],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let revisions: Vec<Revision> = serde_json::from_str(&contents)?;
    let plan = compile(&tx, &revisions, trust, limits, claim)?;
    tx.commit()?;
    Ok(Snapshot {
        epoch,
        revisions: revisions.to_vec(),
        plan,
    })
}

#[cfg(test)]
#[path = "../../tests/semantic_intelligence/catalog.rs"]
mod tests;
