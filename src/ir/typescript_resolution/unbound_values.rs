use super::TypeScriptAuthority;
use crate::ir::invocation_evidence::SourceSpan;

impl TypeScriptAuthority {
    /// Select a symbolic value site from the source-filtered resolver set.
    pub(crate) fn unbound_value_at(&self, span: SourceSpan) -> Option<&str> {
        let key = (span.start_byte(), span.end_byte());
        let index = self
            .unbound_value_sites
            .partition_point(|(start, end, _)| (*start, *end) < key);
        let (start, end, name) = self.unbound_value_sites.get(index)?;
        ((*start, *end) == key).then_some(name.as_str())
    }
}
