//! Source reading; legacy entry points retain their normalization boundary.
use super::filesystem::{Operation, measure};
use super::{Host, Witness};
use std::{io::Read, path::Path, sync::Arc};

impl Host {
    pub(crate) fn read(&mut self, path: &Path) -> Option<Arc<str>> {
        let scope = self.witnesses.begin();
        self.witnesses.roots();
        let normalized = self.normalized(path);
        let Some(path) = normalized else {
            self.witnesses.finish(scope);
            return None;
        };
        self.read_with_scope(&path, scope)
    }

    #[cfg(all(windows, feature = "written_source_observations"))]
    pub(super) fn read_normalized(&mut self, path: &Path) -> Option<Arc<str>> {
        let scope = self.witnesses.begin();
        self.witnesses.roots();
        self.read_with_scope(path, scope)
    }

    fn read_with_scope(&mut self, path: &Path, scope: usize) -> Option<Arc<str>> {
        use super::acquisition_inputs::{SourceInput, source_receipt};
        let path = path.to_path_buf();
        if let Some(source) = self.sources.get(&path).cloned() {
            if let Some(inputs) = self.source_receipts.get(&path) {
                self.witnesses.attribute(inputs);
            } else {
                self.witnesses.attribute(&Arc::from([]));
            }
            self.witnesses.finish(scope);
            return source;
        }
        let shared = self
            .shared_inputs
            .iter()
            .find_map(|bound| {
                bound
                    .sources
                    .get(&path)
                    .or_else(|| bound.proof.sources.get(&path))
            })
            .cloned();
        if let Some(input) = shared {
            self.witnesses.attribute(&source_receipt(&input));
            let source = Arc::clone(&input.bytes);
            self.source_inputs.insert(path.clone(), input);
            self.source_receipts
                .insert(path.clone(), source_receipt(&self.source_inputs[&path]));
            self.sources.insert(path, Some(Arc::clone(&source)));
            self.witnesses.finish(scope);
            return Some(source);
        }
        #[cfg(all(test, feature = "angular"))]
        crate::ops_r1_observation::record(8, 1);
        let source = match self.read_bytes(&path) {
            Ok(bytes) => {
                self.witnesses.push(Witness::Content {
                    path: path.clone(),
                    hash: crate::cache::content_hash(&bytes),
                });
                match String::from_utf8(bytes) {
                    Ok(source) => Some(Arc::<str>::from(source)),
                    Err(_) => {
                        self.witnesses
                            .push(Witness::Unreadable { path: path.clone() });
                        None
                    }
                }
            }
            Err(error) => {
                self.witnesses
                    .push(if error.kind() == std::io::ErrorKind::NotFound {
                        Witness::Missing { path: path.clone() }
                    } else {
                        Witness::Unreadable { path: path.clone() }
                    });
                None
            }
        };
        let backing = self.witnesses.finish(scope);
        self.source_receipts
            .insert(path.clone(), Arc::clone(&backing));
        if let Some(bytes) = source.as_ref() {
            let input = Arc::new(SourceInput {
                path: path.clone(),
                bytes: Arc::clone(bytes),
                supplied: false,
                accounted: scope != usize::MAX,
                backing,
            });
            self.witnesses.source(&input);
            self.source_inputs.insert(path.clone(), input);
            self.source_receipts
                .insert(path.clone(), source_receipt(&self.source_inputs[&path]));
        }
        self.sources.insert(path, source.clone());
        source
    }

    fn read_bytes(&mut self, path: &Path) -> std::io::Result<Vec<u8>> {
        #[cfg(feature = "written_source_observations")]
        self.direct_work(
            super::source_observations::request_budget::Work::Metadata,
            path,
        )?;
        #[cfg(feature = "resolver_evidence_v2")]
        let _read_time = super::source_observations::request_budget::telemetry::start(
            super::source_observations::request_budget::telemetry::Phase::SourceRead,
        );
        let mut file = measure(Operation::Open, || std::fs::File::open(path))?;
        #[cfg(windows)]
        {
            #[cfg(feature = "written_source_observations")]
            self.direct_work(
                super::source_observations::request_budget::Work::Physical,
                path,
            )?;
            let target = super::host_windows::opened_path(&file)?;
            if target.to_str().is_none() {
                self.witnesses.push(Witness::Unreadable { path: target });
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "Opened source has no lossless UTF-8 identity",
                ));
            }
            if !self.admits(&target) {
                self.witnesses.push(Witness::OutsideScope { path: target });
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "Opened source outside authorized roots",
                ));
            }
            self.witnesses.push(Witness::Physical {
                path: path.to_path_buf(),
                target,
            });
        }
        #[cfg(feature = "written_source_observations")]
        if self.direct_budget.is_some() {
            return self.read_direct_bytes(path, file);
        }
        let mut bytes = Vec::new();
        measure(Operation::Read, || file.read_to_end(&mut bytes))?;
        #[cfg(test)]
        super::e1_metrics::read(path, bytes.len(), false);
        #[cfg(feature = "resolver_evidence_v2")]
        super::source_observations::request_budget::telemetry::read(bytes.len(), false);
        Ok(bytes)
    }
}
