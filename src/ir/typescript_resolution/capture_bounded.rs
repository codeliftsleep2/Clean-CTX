//! E8 request-local capture roots and isolated per-source evidence.
#[cfg(test)]
use super::bounded::test_hooks;
use super::bounded::{application_path, envelope, path_cost, proof_cost};
use super::request_budget::{Cost, Permit, Request, Reserved, Stop, Work};
use super::{Candidate, Host, Predicate, Refusal, Witness};
use std::path::{Path, PathBuf};

pub(super) fn candidate_cost(candidate: &Candidate) -> Result<u64, Stop> {
    let mut bytes = proof_cost(&candidate.witnesses)?
        .checked_add(path_cost(&candidate.source)?)
        .ok_or(Stop::RetainedBytes)?;
    bytes = bytes
        .checked_add(
            (candidate.observations.capacity() as u64)
                .checked_mul(std::mem::size_of::<super::MappingObservation>() as u64)
                .ok_or(Stop::RetainedBytes)?,
        )
        .ok_or(Stop::RetainedBytes)?;
    bytes = bytes
        .checked_add(
            (candidate.omissions.capacity() as u64)
                .checked_mul(std::mem::size_of::<super::Omission>() as u64)
                .ok_or(Stop::RetainedBytes)?,
        )
        .ok_or(Stop::RetainedBytes)?;
    for record in &candidate.observations {
        let text = match &record.expression {
            super::WrittenExpression::ReferenceText { text, .. } => text.capacity(),
            super::WrittenExpression::Unsupported {
                text, syntax_kind, ..
            } => text
                .capacity()
                .checked_add(syntax_kind.capacity())
                .ok_or(Stop::RetainedBytes)?,
        };
        let n = record
            .key
            .capacity()
            .checked_add(record.route_path.capacity())
            .and_then(|v| v.checked_add(text))
            .ok_or(Stop::RetainedBytes)?;
        bytes = bytes
            .checked_add((n as u64).checked_mul(2).ok_or(Stop::RetainedBytes)?)
            .ok_or(Stop::RetainedBytes)?;
    }
    Ok(bytes)
}
/// Immutable route/physical-root pairings; every source owns a fresh witness log.
/// Root witnesses are independently revalidated at admission and serving.
pub(crate) struct CaptureContext<'a> {
    aliases: Vec<(PathBuf, PathBuf)>,
    host_bytes: u64,
    _owner: Permit,
    predicate: Option<Predicate<'a>>,
}
impl<'a> CaptureContext<'a> {
    pub(crate) fn new(request: &Request, roots: &[PathBuf]) -> Result<Option<Self>, Stop> {
        let bytes = roots.iter().try_fold(4096u64, |n, p| {
            n.checked_add(path_cost(p)?.checked_mul(8).ok_or(Stop::RetainedBytes)?)
                .ok_or(Stop::RetainedBytes)
        })?;
        let initial_owner = request.reserve_optional(Cost {
            retained_bytes: bytes,
            ..Cost::default()
        })?;
        for _ in roots {
            request.work(Work::Physical, false)?;
        }
        let Ok(host) = Host::new(roots) else {
            return Ok(None);
        };
        let host_bytes = host.aliases.iter().try_fold(4096u64, |n, (a, b)| {
            n.checked_add(
                path_cost(a)?
                    .checked_add(path_cost(b)?)
                    .ok_or(Stop::RetainedBytes)?
                    .checked_mul(8)
                    .ok_or(Stop::RetainedBytes)?,
            )
            .ok_or(Stop::RetainedBytes)
        })?;
        let owner = request.reserve_input(Cost {
            retained_bytes: host_bytes,
            ..Cost::default()
        })?;
        drop(initial_owner);
        Ok(Some(Self {
            aliases: host.aliases,
            host_bytes,
            _owner: owner,
            predicate: None,
        }))
    }

    #[cfg(feature = "angular")]
    pub(crate) fn with_predicate(mut self, predicate: Predicate<'a>) -> Self {
        self.predicate = Some(predicate);
        self
    }
}
pub(crate) fn capture_progress(
    request: &Request,
    context: &CaptureContext<'_>,
    file: &Path,
    reads: &mut u64,
) -> Result<Reserved<Result<Candidate, Refusal>>, Stop> {
    assert!(request.is_integrated());
    let active = request.reserve_optional(Cost::default())?;
    #[cfg(test)]
    e8_hooks::event(e8_hooks::Event::Started, file);
    let _context_owner = request.reserve_input(Cost {
        retained_bytes: context.host_bytes,
        ..Cost::default()
    })?;
    let mut host = Host::from_aliases(context.aliases.clone());
    host.direct_budget = Some(request.clone());
    host.direct_source = true;
    let source = host.normalized(file);
    let bytes = source
        .as_ref()
        .filter(|p| application_path(&host.roots, p))
        .and_then(|p| {
            #[cfg(windows)]
            {
                // Windows proves the opened handle's final path before reading.
                host.direct_work(Work::Metadata, p).ok()?;
                if host.file_normalized(p) {
                    host.read_normalized(p)
                } else {
                    None
                }
            }
            #[cfg(not(windows))]
            {
                // Retain the existing checks until an equivalent opened-handle
                // containment boundary exists on this platform.
                if host.file(p) { host.read(p) } else { None }
            }
        });
    if host
        .witnesses
        .iter()
        .any(|w| matches!(w, Witness::Content { .. }))
    {
        *reads = reads.checked_add(1).ok_or(Stop::Units)?;
    }
    if let Some(stop) = host.direct_failure {
        return Err(stop);
    }
    let (Some(source), Some(bytes)) = (source, bytes) else {
        return Ok(request.hold(
            Err(Refusal::UnreadableOrUnauthorized),
            active,
            request.checkpoint().err(),
        ));
    };
    let parsed = request.reserve_input(Cost {
        units: 1,
        retained_bytes: envelope(bytes.len(), 64)?,
        ..Cost::default()
    })?;
    let language = if matches!(
        source.extension().and_then(|x| x.to_str()),
        Some("tsx" | "jsx")
    ) {
        tree_sitter_typescript::LANGUAGE_TSX.into()
    } else {
        crate::compression::language::safe_typescript_language().ok_or(Stop::Units)?
    };
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).map_err(|_| Stop::Units)?;
    #[cfg(test)]
    crate::ir::typescript_resolution::e1_metrics::parse(&source, bytes.len());
    #[cfg(feature = "resolver_evidence_v2")]
    super::request_budget::telemetry::parse(&source);
    let tree = {
        #[cfg(feature = "resolver_evidence_v2")]
        let _parse_time =
            super::request_budget::telemetry::start(super::request_budget::telemetry::Phase::Parse);
        super::super::syntax_frontend::parse(&mut parser, &bytes)
    };
    let result = tree
        .map(|(tree, _)| {
            #[cfg(feature = "resolver_evidence_v2")]
            let _extraction_time = super::request_budget::telemetry::start(
                super::request_budget::telemetry::Phase::Extraction,
            );
            let mut scan_stop = None;
            let (observations, omissions) = super::extract_for(
                tree.root_node(),
                &bytes,
                context.predicate,
                || match request.reserve_input(Cost {
                    units: 1,
                    ..Cost::default()
                }) {
                    Ok(_charge) => true,
                    Err(stop) => {
                        scan_stop = Some(stop);
                        false
                    }
                },
            );
            Candidate {
                source,
                source_hash: crate::cache::content_hash(bytes.as_bytes()),
                observations,
                omissions,
                witnesses: host.witnesses.into_vec(),
                source_bytes: bytes.len(),
                scan_stop,
            }
        })
        .ok_or(Refusal::MalformedSource);
    let retained = request.reserve_input(Cost {
        retained_bytes: result
            .as_ref()
            .ok()
            .map(candidate_cost)
            .transpose()?
            .unwrap_or(0),
        ..Cost::default()
    })?;
    drop(parsed);
    #[cfg(test)]
    test_hooks::after_capture(file);
    #[cfg(test)]
    e8_hooks::event(e8_hooks::Event::Captured, file);
    drop(active);
    Ok(request.hold(result, retained, request.checkpoint().err()))
}

#[cfg(all(test, feature = "resolver_evidence_v2"))]
#[path = "../../tests/ir/resolver_evidence_e8_capture.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/ir/resolver_evidence_e8_hooks.rs"]
pub(crate) mod e8_hooks;
