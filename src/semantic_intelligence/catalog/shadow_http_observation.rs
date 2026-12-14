//! Qualified HTTP observations and their protected persistence envelope.
use super::{Binding, DeploymentProof, ProjectPartitionRevision, byte_range};

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RelationshipObservation {
    pub(super) binding: Binding,
    pub(super) binding_revision: String,
    pub(super) consumer_claim: super::super::CatalogClaimReceipt,
    pub(super) consumer_client_type: super::super::CanonicalDeclaration,
    pub(super) consumer_framework_version: String,
    pub(super) consumer_manifest: std::path::PathBuf,
    pub(super) consumer_manifest_hash: String,
    pub(super) receiver: (usize, usize),
    pub(super) method_argument: Option<(usize, usize)>,
    pub(super) path_argument: (usize, usize),
    pub(super) deployment: DeploymentProof,
    pub(super) partitions: [ProjectPartitionRevision; 2],
}

impl RelationshipObservation {
    pub(super) fn capture(
        admitted: &super::super::AdmittedBinding,
        claim: &super::super::CatalogClaimReceipt,
        fact: &crate::angular_meta::rx::RequestFact,
        method: Option<super::super::SourceSpan>,
        path: super::super::SourceSpan,
        proof: &DeploymentProof,
        partitions: [&ProjectPartitionRevision; 2],
    ) -> Self {
        Self {
            binding: admitted.binding.clone(),
            binding_revision: admitted.revision.clone(),
            consumer_claim: claim.clone(),
            consumer_client_type: fact.client_type.clone(),
            consumer_framework_version: fact.framework_version.clone(),
            consumer_manifest: fact.package_manifest.clone(),
            consumer_manifest_hash: fact.package_manifest_hash.clone(),
            receiver: byte_range(fact.receiver_span),
            method_argument: method.map(byte_range),
            path_argument: byte_range(path),
            deployment: proof.clone(),
            partitions: partitions.map(Clone::clone),
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DurableHttpObservation {
    pub(super) authority: crate::pcg::documents::knowledge::ProtectedAuthority,
    pub(super) observation: RelationshipObservation,
}

impl DurableHttpObservation {
    pub(crate) fn owner(&self) -> &super::super::CanonicalInvocation {
        &self.observation.binding.consumer
    }

    pub(crate) fn slot_key(&self) -> (&super::super::CanonicalInvocation, &str, u64) {
        (
            self.owner(),
            self.observation.consumer_claim.slot(),
            self.observation.binding.domain_revision,
        )
    }

    pub(crate) fn partition_subscriptions(
        &self,
    ) -> impl Iterator<Item = Result<(String, &str), serde_json::Error>> {
        self.observation
            .partitions
            .iter()
            .map(ProjectPartitionRevision::subscription)
    }

    /// Compare a formerly observed receipt with an independently repeated
    /// production comparison under current native and catalog evidence.
    pub(crate) fn reproved_by(&self, current: &Self) -> bool {
        self.authority.same_contract(&current.authority)
            && self.observation_reproved_by(&current.observation)
    }

    pub(super) fn observation_reproved_by(&self, now: &RelationshipObservation) -> bool {
        let old = &self.observation;
        old.binding == now.binding
            && old.binding_revision == now.binding_revision
            && old.consumer_claim.reproved_by(&now.consumer_claim)
            && old.consumer_client_type == now.consumer_client_type
            && old.consumer_framework_version == now.consumer_framework_version
            && old.consumer_manifest == now.consumer_manifest
            && old.consumer_manifest_hash == now.consumer_manifest_hash
            && old.receiver == now.receiver
            && old.method_argument == now.method_argument
            && old.path_argument == now.path_argument
            && old.partitions == now.partitions
            && old.deployment.reproved_by(&now.deployment)
    }

    pub(crate) fn source_witnesses(&self) -> Option<Vec<(&str, Option<&str>)>> {
        let observation = &self.observation;
        let paths = [
            (
                &observation.binding.consumer.source,
                observation.binding.consumer.source_hash.as_str(),
            ),
            (
                &observation.binding.destination.source,
                observation.binding.destination.source_hash.as_str(),
            ),
            (
                &observation.consumer_manifest,
                observation.consumer_manifest_hash.as_str(),
            ),
            (
                &observation.consumer_client_type.source,
                observation.consumer_client_type.source_hash.as_str(),
            ),
        ];
        let mut paths = paths
            .into_iter()
            .map(|(path, hash)| Some((path.to_str()?, Some(hash))))
            .collect::<Option<Vec<_>>>()?;
        observation.deployment.append_source_witnesses(&mut paths)?;
        Some(paths)
    }
}
