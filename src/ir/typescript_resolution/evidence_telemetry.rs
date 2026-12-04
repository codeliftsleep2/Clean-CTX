//! Fixed-size request-local counters for the explicitly enabled public adapter.
//! Diagnostic observations only; never authority, publication or cache inputs.
use std::{
    cell::{Cell, RefCell},
    sync::{Arc, Mutex},
};
#[derive(Clone, Copy, Default, serde::Serialize)]
pub(crate) struct Counts {
    filesystem: FilesystemCounts,
    bytes_read: u64,
    validation_bytes: u64,
    read_events: u64,
    source_dto_bytes: u64,
    source_validation_lookup_bytes: u64,
    source_predecessor_dto_estimate: u64,
    source_read_opens: u64,
    validation_read_opens: u64,
    source_read_us: u64,
    parse_us: u64,
    extraction_us: u64,
    admission_validation_us: u64,
    serving_validation_us: u64,
    inventory_metadata_us: u64,
    directory_acquisition_us: u64,
    parses: u64,
    dependency_parses: u64,
    program_attempts: u64,
    program_results: u64,
    program_successes: u64,
    automatic_type_calls: u64,
    compiler_library_calls: u64,
    witness_checks: u64,
}
thread_local! {static CURRENT:RefCell<Option<Arc<Mutex<Counts>>>>=const{RefCell::new(None)};}
pub(crate) struct Scope {
    previous: Option<Arc<Mutex<Counts>>>,
}
pub(crate) fn begin() -> Scope {
    Scope {
        previous: CURRENT.with(|c| c.replace(Some(Arc::new(Mutex::new(Counts::default()))))),
    }
}
impl Scope {
    pub(crate) fn snapshot(&self) -> Counts {
        CURRENT.with(|c| {
            c.borrow()
                .as_ref()
                .map(|v| *v.lock().expect("telemetry lock"))
                .unwrap_or_default()
        })
    }
}
impl Drop for Scope {
    fn drop(&mut self) {
        CURRENT.with(|c| {
            c.replace(self.previous.take());
        });
    }
}
fn event(f: impl FnOnce(&mut Counts)) {
    CURRENT.with(|c| {
        if let Some(c) = c.borrow().as_ref() {
            f(&mut c.lock().expect("telemetry lock"));
        }
    });
}
pub(crate) fn read(bytes: usize, validation: bool) {
    event(|c| {
        c.bytes_read = c.bytes_read.saturating_add(bytes as u64);
        c.read_events = c.read_events.saturating_add(1);
        if validation {
            c.validation_bytes = c.validation_bytes.saturating_add(bytes as u64);
        }
    });
}
pub(crate) fn parse(path: &std::path::Path) {
    event(|c| {
        c.parses = c.parses.saturating_add(1);
        c.dependency_parses = c.dependency_parses.saturating_add(u64::from(
            path.components().any(|p| p.as_os_str() == "node_modules"),
        ));
    });
}
pub(crate) fn program_attempt() {
    event(|c| c.program_attempts = c.program_attempts.saturating_add(1));
}
pub(crate) fn program_result(success: bool) {
    event(|c| {
        c.program_results = c.program_results.saturating_add(1);
        c.program_successes = c.program_successes.saturating_add(u64::from(success));
    });
}
pub(crate) fn automatic() {
    event(|c| c.automatic_type_calls = c.automatic_type_calls.saturating_add(1));
}
pub(crate) fn library() {
    event(|c| c.compiler_library_calls = c.compiler_library_calls.saturating_add(1));
}
pub(crate) fn witness() {
    event(|c| c.witness_checks = c.witness_checks.saturating_add(1));
}

#[cfg(test)]
#[path = "../../tests/ir/e6c_legacy_probe.rs"]
pub(crate) mod legacy_probe;

/// Nested timings are attribution spans, not additive wall-clock partitions.
#[derive(Clone, Copy)]
pub(crate) enum Phase {
    SourceRead,
    Parse,
    Extraction,
    Admission,
    Serving,
    InventoryMetadata,
    Directory,
}
pub(crate) struct Timer {
    phase: Phase,
    start: Option<std::time::Instant>,
}
pub(crate) fn start(phase: Phase) -> Timer {
    Timer {
        phase,
        start: CURRENT.with(|c| c.borrow().is_some().then(std::time::Instant::now)),
    }
}
impl Drop for Timer {
    fn drop(&mut self) {
        let Some(start) = self.start else {
            return;
        };
        let us = u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX);
        event(|c| {
            let slot = match self.phase {
                Phase::SourceRead => &mut c.source_read_us,
                Phase::Parse => &mut c.parse_us,
                Phase::Extraction => &mut c.extraction_us,
                Phase::Admission => &mut c.admission_validation_us,
                Phase::Serving => &mut c.serving_validation_us,
                Phase::InventoryMetadata => &mut c.inventory_metadata_us,
                Phase::Directory => &mut c.directory_acquisition_us,
            };
            *slot = slot.saturating_add(us);
        });
    }
}
pub(crate) fn opened(validation: bool) {
    event(|c| {
        if validation {
            c.validation_read_opens += 1;
        } else {
            c.source_read_opens += 1;
        }
    });
}

pub(crate) fn source_retention(proof: u64, rendered: u64, predecessor: u64) {
    event(|c| {
        c.source_dto_bytes = c.source_dto_bytes.saturating_add(rendered);
        c.source_validation_lookup_bytes = c.source_validation_lookup_bytes.saturating_add(proof);
        c.source_predecessor_dto_estimate = c
            .source_predecessor_dto_estimate
            .saturating_add(predecessor);
    });
}

#[derive(Clone, Copy, Default, serde::Serialize)]
struct Measurement {
    invocations: u64,
    elapsed_ns: u64,
}
#[derive(Clone, Copy, Default, serde::Serialize)]
struct Operations {
    open: Measurement,
    metadata: Measurement,
    symlink_metadata: Measurement,
    canonicalize: Measurement,
    handle_metadata: Measurement,
    final_path: Measurement,
    read_directory: Measurement,
    directory_next: Measurement,
    read: Measurement,
}
#[derive(Clone, Copy, Default, serde::Serialize)]
struct FilesystemCounts {
    capture: Operations,
    admission: Operations,
    serving: Operations,
    inventory: Operations,
}
#[derive(Clone, Copy)]
pub(crate) enum FilesystemPhase {
    Capture,
    Admission,
    Serving,
    Inventory,
}
thread_local! {static FS_PHASE:Cell<FilesystemPhase>=const{Cell::new(FilesystemPhase::Capture)};}
pub(crate) struct FilesystemScope(FilesystemPhase);
pub(crate) fn filesystem_phase(phase: FilesystemPhase) -> FilesystemScope {
    FilesystemScope(FS_PHASE.with(|p| p.replace(phase)))
}
impl Drop for FilesystemScope {
    fn drop(&mut self) {
        FS_PHASE.with(|p| p.set(self.0));
    }
}
pub(crate) struct FilesystemTimer {
    operation: crate::ir::typescript_resolution::filesystem::Operation,
    phase: FilesystemPhase,
    start: Option<std::time::Instant>,
}
pub(crate) fn filesystem(
    operation: crate::ir::typescript_resolution::filesystem::Operation,
) -> FilesystemTimer {
    FilesystemTimer {
        operation,
        phase: FS_PHASE.with(Cell::get),
        start: CURRENT.with(|c| c.borrow().is_some().then(std::time::Instant::now)),
    }
}
impl Drop for FilesystemTimer {
    fn drop(&mut self) {
        let Some(start) = self.start else {
            return;
        };
        let ns = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
        event(|c| {
            let operations = match self.phase {
                FilesystemPhase::Capture => &mut c.filesystem.capture,
                FilesystemPhase::Admission => &mut c.filesystem.admission,
                FilesystemPhase::Serving => &mut c.filesystem.serving,
                FilesystemPhase::Inventory => &mut c.filesystem.inventory,
            };
            use crate::ir::typescript_resolution::filesystem::Operation;
            let measurement = match self.operation {
                Operation::Open => &mut operations.open,
                Operation::Metadata => &mut operations.metadata,
                Operation::SymlinkMetadata => &mut operations.symlink_metadata,
                Operation::Canonicalize => &mut operations.canonicalize,
                Operation::HandleMetadata => &mut operations.handle_metadata,
                #[cfg(windows)]
                Operation::FinalPath => &mut operations.final_path,
                Operation::ReadDirectory => &mut operations.read_directory,
                Operation::DirectoryNext => &mut operations.directory_next,
                Operation::Read => &mut operations.read,
            };
            measurement.invocations = measurement.invocations.saturating_add(1);
            measurement.elapsed_ns = measurement.elapsed_ns.saturating_add(ns);
        });
    }
}
/// Attach worker instrumentation to the parent's fixed-size request counters.
/// No source paths or per-file diagnostic records are retained.
#[derive(Clone)]
pub(crate) struct Context(Option<Arc<Mutex<Counts>>>);
pub(crate) fn context() -> Context {
    Context(CURRENT.with(|c| c.borrow().clone()))
}
impl Context {
    pub(crate) fn enter(&self) -> Scope {
        Scope {
            previous: CURRENT.with(|c| c.replace(self.0.clone())),
        }
    }
}
