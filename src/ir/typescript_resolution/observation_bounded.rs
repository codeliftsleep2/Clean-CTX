//! Integrated-only source acquisition and capped witness validation. V1 is untouched.
use super::super::filesystem::{Operation, measure};
use super::request_budget::{Cost, Permit, Request, Reserved, Stop, Work};
use super::{Admitted, Candidate, Host, Witness};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
};

pub(crate) fn envelope(bytes: usize, factor: u64) -> Result<u64, Stop> {
    (bytes as u64)
        .checked_mul(factor)
        .and_then(|v| v.checked_add(16384))
        .ok_or(Stop::RetainedBytes)
}
pub(crate) fn proof_cost(witnesses: &[Witness]) -> Result<u64, Stop> {
    let mut total = 4096u64;
    for w in witnesses {
        let paths: &[PathBuf] = match w {
            Witness::Directory { entries, .. } => entries,
            _ => &[],
        };
        let path = match w {
            Witness::Directory { path, .. }
            | Witness::Content { path, .. }
            | Witness::Missing { path }
            | Witness::Kind { path, .. }
            | Witness::Physical { path, .. }
            | Witness::Unreadable { path }
            | Witness::OutsideScope { path } => path,
        };
        for p in std::iter::once(path).chain(paths) {
            total = total
                .checked_add(path_cost(p)?)
                .ok_or(Stop::RetainedBytes)?;
        }
        if let Witness::Physical { target, .. } = w {
            total = total
                .checked_add(path_cost(target)?)
                .ok_or(Stop::RetainedBytes)?;
        }
    }
    Ok(total)
}
pub(crate) fn path_cost(path: &Path) -> Result<u64, Stop> {
    (path.as_os_str().len() as u64)
        .checked_mul(8)
        .and_then(|v| v.checked_add(256))
        .ok_or(Stop::RetainedBytes)
}
pub(crate) fn dto_cost(source: &Admitted) -> Result<u64, Stop> {
    let candidate = super::capture_bounded::candidate_cost(&source.candidate)?;
    let proof = proof_cost(&source.candidate.witnesses)?;
    // The serving Boundary clones this proof once; witnesses are never rendered.
    // Only observation/omission/source data needs the existing JSON-copy envelope.
    let rendered = candidate
        .checked_sub(proof)
        .ok_or(Stop::RetainedBytes)?
        .checked_mul(16)
        .and_then(|n| n.checked_add(16384))
        .ok_or(Stop::RetainedBytes)?;
    let total = proof.checked_add(rendered).ok_or(Stop::RetainedBytes)?;
    #[cfg(feature = "resolver_evidence_v2")]
    super::request_budget::telemetry::source_retention(
        proof,
        rendered,
        candidate
            .checked_mul(16)
            .and_then(|n| n.checked_add(16384))
            .ok_or(Stop::RetainedBytes)?,
    );
    Ok(total)
}
pub(crate) fn candidate_scan_complete(candidate: &Candidate) -> bool {
    candidate.scan_stop.is_none()
}
#[cfg(test)]
pub(crate) use super::capture_bounded::e8_hooks;
pub(crate) use super::capture_bounded::{CaptureContext, capture_progress};

fn content(request: &Request, path: &Path, expected_hash: &str) -> Result<bool, Stop> {
    request.work(Work::Metadata, true)?;
    let Ok(mut file) = measure(Operation::Open, || std::fs::File::open(path)) else {
        return Ok(false);
    };
    #[cfg(feature = "resolver_evidence_v2")]
    super::request_budget::telemetry::opened(true);
    #[cfg(windows)]
    {
        request.work(Work::Physical, true)?;
        let Ok(opened) = super::super::host_windows::opened_path(&file) else {
            return Ok(false);
        };
        request.work(Work::Physical, true)?;
        let Ok(current) = measure(Operation::Canonicalize, || path.canonicalize()) else {
            return Ok(false);
        };
        if super::super::host::shape(&opened) != super::super::host::shape(&current) {
            return Ok(false);
        }
    }
    request.work(Work::Metadata, true)?;
    let Ok(metadata) = measure(Operation::HandleMetadata, || file.metadata()) else {
        return Ok(false);
    };
    let expected = metadata.len();
    #[cfg(test)]
    test_hooks::after_metadata(path);
    let limit = expected.checked_add(1).ok_or(Stop::ValidationBytes)?;
    let mut remaining = limit;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 4096];
    let mut read = 0u64;
    while remaining > 0 {
        request.checkpoint_final()?;
        let size = remaining.min(buffer.len() as u64) as usize;
        let _capacity = request.reserve_nested(
            Cost {
                validation_bytes: size as u64,
                ..Cost::default()
            },
            true,
        )?;
        let Ok(n) = measure(Operation::Read, || file.read(&mut buffer[..size])) else {
            return Ok(false);
        };
        if n == 0 {
            break;
        }
        #[cfg(test)]
        crate::ir::typescript_resolution::e1_metrics::read(path, n, true);
        #[cfg(feature = "resolver_evidence_v2")]
        super::request_budget::telemetry::read(n, true);
        read += n as u64;
        hash.update(&buffer[..n]);
        remaining -= n as u64;
    }
    Ok(read == expected && format!("{:x}", hash.finalize()) == expected_hash)
}
pub(crate) struct Boundary<'a> {
    request: &'a Request,
    seen: HashMap<Witness, bool>,
    retained: Vec<Permit>,
    elapsed: std::time::Duration,
}
impl<'a> Boundary<'a> {
    pub(crate) fn new(request: &'a Request) -> Self {
        Self {
            request,
            seen: HashMap::new(),
            retained: Vec::new(),
            elapsed: std::time::Duration::ZERO,
        }
    }
    pub(crate) fn validate(&mut self, witnesses: &[Witness]) -> Result<Reserved<bool>, Stop> {
        #[cfg(feature = "resolver_evidence_v2")]
        let _fs_phase = super::request_budget::telemetry::filesystem_phase(
            super::request_budget::telemetry::FilesystemPhase::Admission,
        );
        let start = std::time::Instant::now();
        #[cfg(feature = "resolver_evidence_v2")]
        let _timer = super::request_budget::telemetry::start(
            super::request_budget::telemetry::Phase::Admission,
        );
        let result = self.validate_inner(witnesses, false);
        self.elapsed += start.elapsed();
        result
    }
    /// The integrated Source/DTO owner holds the implementation-computed allocation
    /// envelope through this boundary and response lifetime, including cache clones.
    pub(crate) fn pre_reserved(&mut self, witnesses: &[Witness]) -> Result<Reserved<bool>, Stop> {
        #[cfg(feature = "resolver_evidence_v2")]
        let _fs_phase = super::request_budget::telemetry::filesystem_phase(
            super::request_budget::telemetry::FilesystemPhase::Serving,
        );
        let start = std::time::Instant::now();
        #[cfg(feature = "resolver_evidence_v2")]
        let _timer = super::request_budget::telemetry::start(
            super::request_budget::telemetry::Phase::Serving,
        );
        let result = self.validate_inner(witnesses, true);
        self.elapsed += start.elapsed();
        result
    }
    pub(crate) fn elapsed(&self) -> std::time::Duration {
        self.elapsed
    }
    fn validate_inner(
        &mut self,
        witnesses: &[Witness],
        credited: bool,
    ) -> Result<Reserved<bool>, Stop> {
        let request = self.request;
        let permit = request.reserve_finalization(Cost {
            retained_bytes: if credited {
                0
            } else {
                envelope(witnesses.len(), 64)?
            },
            ..Cost::default()
        })?;
        let mut valid = true;
        for witness in witnesses {
            if let Some(current) = self.seen.get(witness) {
                if !*current {
                    valid = false;
                    break;
                }
                continue;
            }
            if !credited {
                self.retained.push(request.reserve_nested(
                    Cost {
                        retained_bytes: proof_cost(std::slice::from_ref(witness))?,
                        ..Cost::default()
                    },
                    true,
                )?);
            }
            let _charge = request.reserve_nested(
                Cost {
                    validation_checks: 1,
                    ..Cost::default()
                },
                true,
            )?;
            #[cfg(test)]
            crate::work_observations_af_perf_002::witness(witness);
            #[cfg(feature = "resolver_evidence_v2")]
            super::request_budget::telemetry::witness();
            valid = match witness {
                Witness::Content { path, hash } => content(request, path, hash)?,
                Witness::Physical { path, target } => {
                    request.work(Work::Physical, true)?;
                    measure(Operation::Canonicalize, || path.canonicalize()).is_ok_and(|p| {
                        super::super::host::shape(&p) == super::super::host::shape(target)
                    })
                }
                Witness::Missing { path } => {
                    request.work(Work::Metadata, true)?;
                    measure(Operation::SymlinkMetadata, || {
                        std::fs::symlink_metadata(path)
                    })
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                }
                Witness::Kind {
                    path,
                    file,
                    directory,
                } => {
                    request.work(Work::Metadata, true)?;
                    measure(Operation::Metadata, || std::fs::metadata(path))
                        .is_ok_and(|m| m.is_file() == *file && m.is_dir() == *directory)
                }
                Witness::Directory { path, entries } => {
                    request.work(Work::Directory, true)?;
                    let mut current = Vec::new();
                    let mut retained: Vec<Permit> = Vec::new();
                    if let Ok(mut directory) =
                        measure(Operation::ReadDirectory, || std::fs::read_dir(path))
                    {
                        let mut readable = true;
                        loop {
                            request.work(Work::DirectoryEntry, true)?;
                            let Some(item) = measure(Operation::DirectoryNext, || directory.next())
                            else {
                                break;
                            };
                            let Ok(item) = item else {
                                readable = false;
                                break;
                            };
                            let path = item.path();
                            if !credited {
                                retained.push(request.reserve_nested(
                                    Cost {
                                        retained_bytes: path_cost(&path)?,
                                        ..Cost::default()
                                    },
                                    true,
                                )?);
                            }
                            current.push(path);
                            if current.len() > entries.len() {
                                readable = false;
                                break;
                            }
                        }
                        current.sort();
                        readable && current == *entries
                    } else {
                        false
                    }
                }
                Witness::Unreadable { .. } | Witness::OutsideScope { .. } => false,
            };
            self.seen.insert(witness.clone(), valid);
            if !valid {
                break;
            }
        }
        let late = request.checkpoint_final().err();
        Ok(request.hold(valid, permit, late))
    }
}
pub(crate) fn validate(request: &Request, witnesses: &[Witness]) -> Result<Reserved<bool>, Stop> {
    Boundary::new(request).validate(witnesses)
}

pub(crate) fn source_bytes(source: &Admitted) -> usize {
    source.candidate.source_bytes
}
pub(crate) fn scan_complete(source: &Admitted) -> bool {
    source.candidate.scan_stop.is_none()
}
pub(crate) fn scan_stop(source: &Admitted) -> Option<Stop> {
    source.candidate.scan_stop
}
pub(crate) fn witnesses(source: &Admitted) -> &[Witness] {
    &source.candidate.witnesses
}
pub(crate) fn application_path(roots: &[PathBuf], path: &Path) -> bool {
    if path
        .components()
        .any(|p| p.as_os_str().eq_ignore_ascii_case("node_modules"))
    {
        return false;
    }
    let relative = roots
        .iter()
        .filter_map(|root| path.strip_prefix(root).ok())
        .min_by_key(|p| p.components().count())
        .unwrap_or(path);
    !relative.components().any(|p| {
        [
            ".git",
            "bin",
            "obj",
            "dist",
            "build",
            "target",
            ".venv",
            "venv",
            "__pycache__",
        ]
        .iter()
        .any(|v| p.as_os_str().eq_ignore_ascii_case(v))
    })
}
#[cfg(test)]
#[path = "../../tests/ir/resolver_evidence_e6b_hooks.rs"]
pub(crate) mod test_hooks;

/// Narrow inventory facade over the existing physical/source authority.
pub(crate) struct BoundedHost {
    host: Host,
}
impl BoundedHost {
    pub(crate) fn new(request: &Request, roots: &[PathBuf]) -> Result<Self, String> {
        if !request.is_integrated() {
            return Err("integrated ledger required".into());
        }
        for _ in roots {
            request
                .work(Work::Physical, false)
                .map_err(|e| format!("{e:?}"))?;
        }
        let mut host = Host::new(roots)?;
        host.direct_budget = Some(request.clone());
        Ok(Self { host })
    }
    pub(crate) fn roots(&self) -> &[PathBuf] {
        &self.host.roots
    }
    pub(crate) fn allows_path(&self, path: &Path) -> bool {
        self.host
            .boundary(&super::super::host::lexical(&super::super::host::shape(
                path,
            )))
            .is_some()
    }
    pub(crate) fn normalized(&mut self, path: &Path) -> Option<PathBuf> {
        self.host.normalized(path)
    }
    pub(crate) fn entries(&mut self, path: &Path) -> Result<Vec<PathBuf>, String> {
        self.host.entries(path)
    }
    pub(crate) fn failure(&self) -> Option<Stop> {
        self.host.direct_failure
    }
    pub(crate) fn into_parts(self) -> (Vec<Witness>, Vec<Permit>) {
        (
            self.host.witnesses.into_vec(),
            self.host.direct_reservations,
        )
    }
}
