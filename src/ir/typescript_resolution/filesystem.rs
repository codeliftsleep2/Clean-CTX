//! Actual filesystem-call spans. Work-ledger estimates remain separate.
#[derive(Clone, Copy)]
pub(crate) enum Operation {
    Open,
    Metadata,
    SymlinkMetadata,
    Canonicalize,
    #[cfg(feature = "written_source_observations")]
    HandleMetadata,
    #[cfg(windows)]
    FinalPath,
    ReadDirectory,
    #[cfg(feature = "written_source_observations")]
    DirectoryNext,
    Read,
}

#[inline]
pub(crate) fn measure<T>(operation: Operation, call: impl FnOnce() -> T) -> T {
    #[cfg(feature = "resolver_evidence_v2")]
    let _span = super::source_observations::request_budget::telemetry::filesystem(operation);
    #[cfg(not(feature = "resolver_evidence_v2"))]
    let _ = operation;
    call()
}
