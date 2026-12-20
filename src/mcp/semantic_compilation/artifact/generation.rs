use super::ProducerGenerationFingerprint;

impl ProducerGenerationFingerprint {
    pub(crate) fn current(
        source: &str,
        path: &std::path::Path,
        config: &crate::config::CleanCtxConfig,
    ) -> Result<Self, crate::mcp::compatibility::IdentityDerivationError> {
        let identities = crate::mcp::compatibility::derive_identities(source, path, config)?;
        Ok(Self {
            canonical: identities.canonical_producers.relevant_producers,
            semantic: identities.semantic_producers.relevant_producers,
        })
    }
}
