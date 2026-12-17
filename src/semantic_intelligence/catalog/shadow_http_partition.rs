//! Typed consultation receipts shared by shadow comparison and provenance.
use crate::{
    ir::csharp_resolution::evaluated_references::EvaluatedTarget, layers::meta::http::Method,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum CandidateScope<'a> {
    Artifact(&'a Path),
    #[cfg(feature = "java")]
    JvmTarget {
        workspace: &'a Path,
        file: &'a Path,
        target: &'a str,
        membership: &'a str,
    },
    Project {
        workspace: &'a Path,
        file: &'a Path,
        target: EvaluatedTarget<'a>,
    },
}

pub(super) type Key = (Method, Option<usize>);

pub(super) fn revision<T: Ord + Serialize>(mut members: Vec<T>) -> String {
    members.sort_unstable();
    crate::cache::content_hash(
        &serde_json::to_vec(&members).expect("native HTTP partition members serialize"),
    )
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub(super) struct ConsultedPartition<'a> {
    pub(super) scope: CandidateScope<'a>,
    pub(super) service: &'a str,
    pub(super) destination_owner: &'a Path,
    pub(super) domain_revision: u64,
    pub(super) key: Key,
}

/// The durable form is deliberately available only for an evaluated project.
/// The caller must still verify that the observed project inventory is complete.
pub(super) type ProjectPartitionRevision =
    crate::layers::meta::semantic_partition::PartitionRevision<ProjectPartitionKey>;

impl ProjectPartitionRevision {
    pub(super) fn include_registration_revision(&mut self, deployment: &str) {
        self.revision =
            crate::cache::content_hash(format!("{}:{deployment}", self.revision).as_bytes());
    }

    pub(super) fn route_key(&self) -> Key {
        (self.key.method, self.key.arity)
    }
    pub(super) fn subscription(&self) -> Result<(String, &str), serde_json::Error> {
        Ok((
            crate::layers::meta::semantic_partition::subscription_key("http", &self.key)?,
            &self.revision,
        ))
    }
}

/// Stable subscription identity. A candidate replacement changes the observed
/// revision while retaining the key, including when the bucket becomes empty.
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProjectPartitionKey {
    workspace: PathBuf,
    project_file: PathBuf,
    target_framework: String,
    configuration: Option<String>,
    runtime_identifier: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    jvm_target: Option<String>,
    service: String,
    domain_revision: u64,
    method: Method,
    arity: Option<usize>,
}

impl ConsultedPartition<'_> {
    pub(super) fn project_revision(self, revision: &str) -> Option<ProjectPartitionRevision> {
        let CandidateScope::Project {
            workspace,
            file,
            target,
        } = self.scope
        else {
            return None;
        };
        Some(ProjectPartitionRevision {
            key: ProjectPartitionKey {
                workspace: workspace.into(),
                project_file: file.into(),
                target_framework: target.framework.into(),
                configuration: target.configuration.map(str::to_owned),
                runtime_identifier: target.runtime_identifier.map(str::to_owned),
                jvm_target: None,
                service: self.service.into(),
                domain_revision: self.domain_revision,
                method: self.key.0,
                arity: self.key.1,
            },
            revision: revision.into(),
        })
    }

    #[cfg(feature = "java")]
    pub(super) fn jvm_project_revision(
        self,
        bucket_revision: &str,
        runtime_revision: &str,
    ) -> Option<ProjectPartitionRevision> {
        let CandidateScope::JvmTarget {
            workspace,
            file,
            target,
            ..
        } = self.scope
        else {
            return None;
        };
        let mut stamp = ProjectPartitionRevision {
            key: ProjectPartitionKey {
                workspace: workspace.into(),
                project_file: file.into(),
                target_framework: String::new(),
                configuration: None,
                runtime_identifier: None,
                jvm_target: Some(target.into()),
                service: self.service.into(),
                domain_revision: self.domain_revision,
                method: self.key.0,
                arity: self.key.1,
            },
            revision: bucket_revision.into(),
        };
        stamp.include_registration_revision(runtime_revision);
        Some(stamp)
    }
}
