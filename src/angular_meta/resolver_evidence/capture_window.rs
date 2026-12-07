//! Bounded request-owned capture windows; only the caller admits evidence.
use super::Failure;
use crate::ir::source_observations::{
    Candidate, Refusal, bounded,
    request_budget::{Cost, Request, Reserved, Stop},
};
use std::path::{Path, PathBuf};

type Capture = Result<Reserved<Result<Candidate, Refusal>>, Stop>;
#[derive(Default, serde::Serialize)]
pub(super) struct Counts {
    submitted: u64,
    completed: u64,
    withheld: u64,
    pub completed_after_stop: u64,
    pub snapshots_read: u64,
    pub complete_scans: u64,
    capture_refusals: u64,
    capture_stops: u64,
    windows: u64,
    completed_window_peak: usize,
    spawn_fallbacks: u64,
    active_peak: usize,
}
const STACK_BYTES: usize = 2 << 20;

pub(super) fn run(
    request: &Request,
    context: &bounded::CaptureContext<'_>,
    files: &[PathBuf],
    mut admit: impl FnMut(&Path, Capture) -> Result<bool, Failure>,
) -> Result<Counts, Failure> {
    let mut counts = Counts::default();
    let limit = request.limits().active_tasks.min(files.len().max(1));
    // Exactly the existing caller-thread path at effective limit one: no worker,
    // window allocation, speculative submission or additional stack reservation.
    if limit == 1 {
        for file in files {
            counts.submitted += 1;
            let mut reads = 0;
            let capture = bounded::capture_progress(request, context, file, &mut reads);
            counts.snapshots_read += reads;
            counts.complete(&capture);
            if !admit(file, capture)? {
                break;
            }
        }
        counts.active_peak = request.snapshot().active_peak;
        return Ok(counts);
    }
    #[cfg(feature = "resolver_evidence_v2")]
    let telemetry = crate::ir::source_observations::request_budget::telemetry::context();
    #[cfg(test)]
    let hooks = bounded::e8_hooks::context();
    for files in files.chunks(limit) {
        // Accounts for explicit worker stacks, thread/join metadata and both
        // bounded vectors before allocation. Candidate owners carry their own
        // source/AST/evidence charges; this credit never replaces those charges.
        let bytes = (files.len() as u64)
            .checked_mul((STACK_BYTES + 8192) as u64)
            .ok_or(Stop::RetainedBytes)?;
        let _window_owner = match request.reserve_input(Cost {
            retained_bytes: bytes,
            ..Cost::default()
        }) {
            Ok(owner) => owner,
            Err(stop) => {
                admit(&files[0], Err(stop))?;
                break;
            }
        };
        counts.windows += 1;
        let captures = std::thread::scope(|scope| {
            let mut workers = Vec::with_capacity(files.len());
            for file in files {
                #[cfg(feature = "resolver_evidence_v2")]
                let telemetry = telemetry.clone();
                #[cfg(test)]
                let hooks = hooks.clone();
                let worker = std::thread::Builder::new()
                    .name("e8-capture".into())
                    .stack_size(STACK_BYTES)
                    .spawn_scoped(scope, move || {
                        #[cfg(feature = "resolver_evidence_v2")]
                        let _telemetry = telemetry.enter();
                        #[cfg(test)]
                        let _hooks = bounded::e8_hooks::enter(hooks);
                        let mut reads = 0;
                        let capture = bounded::capture_progress(request, context, file, &mut reads);
                        #[cfg(test)]
                        bounded::e8_hooks::event(bounded::e8_hooks::Event::Finished, file);
                        (capture, reads)
                    });
                // OS thread-allocation failure never invents a ledger stop.
                // Join all successful workers first, then capture fallbacks on
                // the caller. They still consume the same active-task permits.
                workers.push(worker.ok());
            }
            let mut captures = Vec::with_capacity(files.len());
            for worker in workers {
                captures.push(worker.map(|worker| {
                    worker
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                }));
            }
            for (file, result) in files.iter().zip(&mut captures) {
                if result.is_none() {
                    counts.spawn_fallbacks += 1;
                    let mut reads = 0;
                    *result = Some((
                        bounded::capture_progress(request, context, file, &mut reads),
                        reads,
                    ));
                }
            }
            captures
        });
        counts.submitted += files.len() as u64;
        counts.completed_window_peak = counts.completed_window_peak.max(captures.len());
        for result in &captures {
            let (capture, reads) = result.as_ref().expect("joined capture");
            counts.snapshots_read += reads;
            counts.complete(capture);
        }
        let mut remaining = captures.len() as u64;
        let mut stop = false;
        // All joins precede admission: worker permits are released and no late
        // worker can publish, write to progress, or outlive response finalization.
        for (file, result) in files.iter().zip(captures) {
            if let Err(reason) = request.checkpoint() {
                counts.withheld += remaining;
                admit(file, Err(reason))?;
                stop = true;
                break;
            }
            remaining -= 1;
            let (capture, _) = result.expect("joined capture");
            if !admit(file, capture)? {
                counts.withheld += remaining;
                stop = true;
                break;
            }
        }
        if stop {
            break;
        }
    }
    counts.active_peak = request.snapshot().active_peak;
    Ok(counts)
}
impl Counts {
    fn complete(&mut self, capture: &Capture) {
        self.completed += 1;
        match capture {
            Ok(result) => match result.value() {
                Ok(candidate) => {
                    self.complete_scans += u64::from(bounded::candidate_scan_complete(candidate))
                }
                Err(_) => self.capture_refusals += 1,
            },
            Err(_) => self.capture_stops += 1,
        }
        self.completed_after_stop += u64::from(
            capture
                .as_ref()
                .is_ok_and(|c| c.completed_after_stop.is_some()),
        );
    }
}

#[cfg(all(test, feature = "resolver_evidence_v2"))]
#[path = "../../tests/ir/resolver_evidence_e8_parallel.rs"]
mod tests;
