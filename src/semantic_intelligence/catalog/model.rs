//! Declarative catalog wire model. Admission converts it to typed dispatch.
use serde::{Deserialize, Serialize};

pub(super) const SCHEMA: u32 = 1;
pub(super) const OPERATOR_ABI: u32 = 1;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Package {
    pub schema: u32,
    pub operator_abi: u32,
    pub namespace: String,
    pub revision: u64,
    pub descriptors: Vec<Descriptor>,
    pub rules: Vec<Definition>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Descriptor {
    pub name: String,
    pub revision: u64,
    pub output: Output,
    pub subject: Endpoint,
    pub cardinality: Cardinality,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Endpoint {
    Declaration,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Cardinality {
    UniquePerSlot,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Output {
    Classification,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Definition {
    pub id: String,
    pub native_package: String,
    pub export: String,
    pub descriptor: String,
    pub descriptor_revision: u64,
    pub claim: String,
    pub recognition: Vec<Vec<Condition>>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Condition {
    pub atom: Atom,
    pub negated: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub(crate) enum Atom {
    PackageExport,
    ExactVersion(String),
    WrittenBoolean { property: String, value: bool },
}
