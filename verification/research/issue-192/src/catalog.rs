use rusqlite::{Connection, OpenFlags, params};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::{BTreeSet, HashMap}, error::Error, path::Path};

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Form { Decorator, Call, Required }

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
pub enum Role { Component, Directive, Service, Module, Pipe }

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq)]
pub enum Relation { HasInput, HasOutput, HasViewQuery, HasContentQuery, ReferencesValue }

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Extract { String, Boolean, Reference }

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Property {
    pub key: String,
    pub extract: Extract,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "operator", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    Role { role: Role },
    Bindings { relations: Vec<Relation>, options: usize, alias: String, output_suffix: Option<String> },
    Query { relation: Relation, properties: Vec<Property> },
    ObjectReference { property: String },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub export: String,
    pub form: Form,
    #[serde(default)]
    pub owners: Vec<Role>,
    pub operation: Operation,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    engine: u32,
    id: String,
    revision: u32,
    package: String,
    version: String,
    authority: String,
    rules: Vec<Rule>,
}

const SCHEMA: &str = "
CREATE TABLE profile (
    id TEXT NOT NULL PRIMARY KEY,
    definition BLOB NOT NULL CHECK(length(definition) BETWEEN 1 AND 1048576)
) STRICT;
PRAGMA user_version = 1;";

pub struct Plan {
    packages: HashMap<String, Package>,
    pub demands: BTreeSet<(String, String)>,
}

struct Package {
    profile: Profile,
    digest: String,
    calls: HashMap<Form, HashMap<String, usize>>,
}

pub struct Matched<'a> {
    pub rule: &'a Rule,
    pub profile: &'a str,
    pub revision: u32,
    pub authority: &'a str,
    pub digest: &'a str,
}

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[derive(Deserialize)]
struct ProfileHeader { id: String }

pub fn package(path: &Path, definitions: &[&[u8]]) -> Result<()> {
    // Research packaging writes only a fresh path. Admission uses a separate trust input.
    let _file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    let mut db = Connection::open(path)?;
    let transaction = db.transaction()?;
    transaction.execute_batch(SCHEMA)?;
    for definition in definitions {
        let profile: ProfileHeader = serde_json::from_slice(definition)?;
        transaction.execute(
            "INSERT INTO profile(id, definition) VALUES (?1, ?2)",
            params![profile.id, definition],
        )?;
    }
    transaction.commit()?;
    Ok(())
}

impl Plan {
    pub fn load(path: &Path, trusted: &HashMap<String, String>) -> Result<Self> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let schema: Vec<(String, String)> = db
            .prepare("SELECT type, name FROM sqlite_schema ORDER BY type, name")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        if db.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))? != 1
            || schema != [("index".to_owned(), "sqlite_autoindex_profile_1".to_owned()),
                          ("table".to_owned(), "profile".to_owned())]
        {
            return Err("catalog schema".into());
        }

        let mut plan = Self { packages: HashMap::new(), demands: BTreeSet::new() };
        let count: usize = db.query_row("SELECT count(*) FROM profile", [], |row| row.get(0))?;
        if count != trusted.len() || count > 32 {
            return Err("profile set differs from trust input".into());
        }
        for (id, expected) in trusted {
            let bytes: Vec<u8> = db.query_row(
                "SELECT definition FROM profile WHERE id = ?1 AND length(definition) <= 1048576",
                [id],
                |row| row.get(0),
            )?;
            if digest(&bytes) != *expected {
                return Err("untrusted profile digest".into());
            }
            let profile: Profile = serde_json::from_slice(&bytes)?;
            if profile.engine != 1 || profile.id != *id || profile.revision == 0
                || profile.package.is_empty() || profile.version.is_empty()
                || profile.authority.is_empty() || profile.rules.is_empty()
                || profile.rules.len() > 2048
            {
                return Err("profile identity or compatibility".into());
            }
            let mut calls = HashMap::<Form, HashMap<String, usize>>::new();
            let mut ids = BTreeSet::new();
            for (index, rule) in profile.rules.iter().enumerate() {
                rule.validate()?;
                if !ids.insert(&rule.id)
                    || calls.entry(rule.form).or_default().insert(rule.export.clone(), index).is_some()
                {
                    return Err("competing rule identity or dispatch key".into());
                }
                plan.demands.insert((profile.package.clone(), rule.export.clone()));
            }
            if plan.packages.insert(profile.package.clone(), Package {
                profile, digest: expected.clone(), calls,
            }).is_some() {
                return Err("competing package profiles".into());
            }
        }
        Ok(plan)
    }

    pub fn find(&self, package: &str, version: &str, export: &str, form: Form) -> Option<Matched<'_>> {
        let compiled = self.packages.get(package)?;
        if compiled.profile.version != version {
            return None;
        }
        let index = *compiled.calls.get(&form)?.get(export)?;
        Some(Matched {
            rule: &compiled.profile.rules[index],
            profile: &compiled.profile.id,
            revision: compiled.profile.revision,
            authority: &compiled.profile.authority,
            digest: &compiled.digest,
        })
    }
}

impl Rule {
    fn validate(&self) -> Result<()> {
        let valid = match &self.operation {
            Operation::Role { .. } => self.form == Form::Decorator && self.owners.is_empty(),
            Operation::Bindings { relations, options, alias, output_suffix } => {
                self.form != Form::Decorator && !self.owners.is_empty() && *options <= 1
                    && !alias.is_empty() && matches!(relations.as_slice(),
                        [Relation::HasInput] | [Relation::HasOutput] |
                        [Relation::HasInput, Relation::HasOutput])
                    && output_suffix.as_ref().is_none_or(|suffix|
                        !suffix.is_empty() && relations.contains(&Relation::HasOutput))
            }
            Operation::Query { relation, properties } => {
                let keys: BTreeSet<_> = properties.iter().map(|property| &property.key).collect();
                self.form != Form::Decorator && !self.owners.is_empty()
                    && matches!(relation, Relation::HasViewQuery | Relation::HasContentQuery)
                    && keys.len() == properties.len() && properties.len() <= 8
                    && properties.iter().all(|property| !property.key.is_empty())
            }
            Operation::ObjectReference { property } =>
                self.form == Form::Call && self.owners.is_empty() && !property.is_empty(),
        };
        if !valid || self.id.is_empty() || self.export.is_empty() {
            return Err("invalid operator operands".into());
        }
        Ok(())
    }
}
