//! Validate and pin operator-enrolled .NET compiler and service inputs.
use super::{
    AttributeReferences, EvaluatedReferences, Path, ReferenceEnrollment, ReferenceEvidence,
    deployment, reload,
};

fn read_pinned(
    path: &Path,
    sha256: [u8; 32],
    inputs: &mut Vec<crate::layers::meta::semantic::SemanticDependency>,
) -> Option<Vec<u8>> {
    use sha2::{Digest, Sha256};
    let bytes = reload::read_approval_bytes(path)?;
    let digest = Sha256::digest(&bytes);
    if digest[..] != sha256[..] {
        return None;
    }
    inputs.push(crate::layers::meta::semantic::SemanticDependency {
        file_path: path.to_str()?.into(),
        source_hash: Some(format!("{digest:x}")),
    });
    Some(bytes)
}

pub(crate) fn load_references(
    input: Option<ReferenceEnrollment>,
    candidates: std::num::NonZeroUsize,
) -> Option<Option<ReferenceEvidence>> {
    let Some(input) = input else {
        return Some(None);
    };
    let mut inputs = input.build_inputs;
    if inputs.iter().any(|dependency| {
        !Path::new(&dependency.file_path).is_absolute()
            || !dependency.source_hash.as_deref().is_some_and(|hash| {
                hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
    }) {
        return None;
    }
    let evaluated =
        EvaluatedReferences::decode(&read_pinned(&input.path, input.sha256, &mut inputs)?)?;
    let mut runtime_inputs = Vec::new();
    let symbols = input
        .symbols
        .and_then(|log| load_optional(log, &mut inputs, AttributeReferences::decode));
    let deployment = input.deployment.and_then(|log| {
        let deployment = load_optional(log, &mut runtime_inputs, |bytes| {
            deployment::Deployment::decode(bytes, candidates)
        })?;
        if let Some(image) = input.compiled_image {
            if evaluated.compilation_output() != Some(image.path.as_path()) {
                return None;
            }
            runtime_inputs.push(crate::layers::meta::semantic::SemanticDependency {
                file_path: image.path.to_str()?.into(),
                source_hash: Some(format!(
                    "{:x}",
                    sha2::digest::Output::<sha2::Sha256>::from(image.sha256)
                )),
            });
        }
        Some(deployment)
    });
    Some(Some(ReferenceEvidence {
        evaluated,
        symbols,
        deployment,
        inputs,
        runtime_inputs,
    }))
}

fn load_optional<T>(
    log: super::PinnedSymbolLog,
    inputs: &mut Vec<crate::layers::meta::semantic::SemanticDependency>,
    decode: impl FnOnce(&[u8]) -> Option<T>,
) -> Option<T> {
    let mut witness = Vec::new();
    let bytes = read_pinned(&log.path, log.sha256, &mut witness)?;
    let evidence = decode(&bytes)?;
    inputs.extend(witness);
    Some(evidence)
}

impl ReferenceEvidence {
    pub(super) fn runtime_current<'a>(
        &'a self,
        verified: &mut std::collections::HashMap<&'a str, Option<String>>,
    ) -> bool {
        self.runtime_inputs.iter().all(|input| {
            verified
                .entry(input.file_path.as_str())
                .or_insert_with(|| {
                    crate::layers::meta::semantic::SemanticDependency::read_hash(&input.file_path)
                })
                .as_deref()
                == input.source_hash.as_deref()
        })
    }
}
