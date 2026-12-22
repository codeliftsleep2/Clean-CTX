//! Private, source-bound invocation occurrence evidence.
//!
//! This side channel is intentionally outside CompiledIR, canonical encodings,
//! persistence, semantic edges, and public MCP schemas. Language adapters populate
//! these records from the existing parse; consumers validate identity and hash.

use crate::cache::content_hash;

mod collect;
pub(crate) use collect::collect_invocations;
#[cfg(all(test, feature = "typescript"))]
pub(crate) use collect::collect_typescript_source;
pub(crate) use collect::collect_typescript_source_with_tree;

/// Select from ordered written arguments without collecting the prefix.
pub(crate) fn exact_positional_iter<T>(
    arguments: impl Iterator<Item = T>,
    index: usize,
    mut is_expanding: impl FnMut(&T) -> bool,
) -> Option<T> {
    arguments.take_while(|argument| !is_expanding(argument)).nth(index)
}

/// An expanding argument at or before the requested slot prevents an exact
/// positional join. Arguments after that slot do not affect the selection.
#[cfg(feature = "angular")]
pub(crate) fn exact_positional_argument<T>(
    arguments: &[T],
    index: usize,
    mut is_expanding: impl FnMut(&T) -> bool,
) -> Option<&T> {
    exact_positional_iter(arguments.iter(), index, |argument| is_expanding(argument))
}

/// Incrementally prove the written prefix shared by positional demands for
/// one invocation. The first expanding argument blocks later positions.
#[cfg(feature = "angular")]
pub(crate) struct PositionalArguments<'a, T, Expands> {
    arguments: &'a [T],
    expands: Expands,
    confirmed: usize,
    blocked: bool,
}

#[cfg(feature = "angular")]
impl<'a, T, Expands: FnMut(&T) -> bool> PositionalArguments<'a, T, Expands> {
    pub(crate) fn new(arguments: &'a [T], expands: Expands) -> Self {
        Self {
            arguments,
            expands,
            confirmed: 0,
            blocked: false,
        }
    }

    pub(crate) fn get(&mut self, index: usize) -> Option<&'a T> {
        let argument = self.arguments.get(index)?;
        while !self.blocked && self.confirmed <= index {
            if (self.expands)(&self.arguments[self.confirmed]) {
                self.blocked = true;
            } else {
                self.confirmed += 1;
            }
        }
        (index < self.confirmed).then_some(argument)
    }
}

/// A zero-based, half-open UTF-8 byte range: `[start_byte, end_byte)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SourceSpan {
    start_byte: usize,
    end_byte: usize,
}

impl SourceSpan {
    pub(crate) fn new(start_byte: usize, end_byte: usize) -> Result<Self, EvidenceSliceError> {
        if start_byte > end_byte {
            return Err(EvidenceSliceError::Reversed {
                start_byte,
                end_byte,
            });
        }
        Ok(Self {
            start_byte,
            end_byte,
        })
    }

    pub(crate) fn start_byte(self) -> usize {
        self.start_byte
    }

    pub(crate) fn end_byte(self) -> usize {
        self.end_byte
    }

    fn contains(self, inner: Self) -> bool {
        self.start_byte <= inner.start_byte && inner.end_byte <= self.end_byte
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ArgumentQualifier {
    Plain,
    Spread,
    Named { name: SourceSpan },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ArgumentOccurrence {
    span: SourceSpan,
    qualifier: ArgumentQualifier,
}

impl ArgumentOccurrence {
    pub(crate) fn new(span: SourceSpan, qualifier: ArgumentQualifier) -> Self {
        Self { span, qualifier }
    }

    pub(crate) fn span(&self) -> SourceSpan {
        self.span
    }

    pub(crate) fn qualifier(&self) -> &ArgumentQualifier {
        &self.qualifier
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WrittenCallee {
    Free {
        terminal: SourceSpan,
    },
    Member {
        receiver: SourceSpan,
        terminal: SourceSpan,
    },
    Unsupported {
        function: Option<SourceSpan>,
    },
}

impl WrittenCallee {
    /// Span of a supported free or qualified invocation target.
    pub(crate) fn reference_span(&self) -> Option<SourceSpan> {
        match self {
            Self::Free { terminal } => Some(*terminal),
            Self::Member { receiver, terminal } => {
                SourceSpan::new(receiver.start_byte(), terminal.end_byte()).ok()
            }
            Self::Unsupported { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeclarationContextKind {
    Callable,
    VariableInitializer,
    FieldInitializer,
    PropertyInitializer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeclarationContext {
    kind: DeclarationContextKind,
    declaration: SourceSpan,
    written_name: Option<SourceSpan>,
}

impl DeclarationContext {
    pub(crate) fn new(
        kind: DeclarationContextKind,
        declaration: SourceSpan,
        written_name: Option<SourceSpan>,
    ) -> Self {
        Self {
            kind,
            declaration,
            written_name,
        }
    }

    pub(crate) fn kind(&self) -> DeclarationContextKind {
        self.kind
    }

    pub(crate) fn declaration(&self) -> SourceSpan {
        self.declaration
    }

    pub(crate) fn written_name(&self) -> Option<SourceSpan> {
        self.written_name
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParentSite {
    Receiver,
    Argument { index: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InvocationParent {
    invocation: SourceSpan,
    site: ParentSite,
}

impl InvocationParent {
    pub(crate) fn new(invocation: SourceSpan, site: ParentSite) -> Self {
        Self { invocation, site }
    }

    pub(crate) fn invocation(&self) -> SourceSpan {
        self.invocation
    }

    pub(crate) fn site(&self) -> ParentSite {
        self.site
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InvocationOccurrence {
    span: SourceSpan,
    callee: WrittenCallee,
    arguments: Vec<ArgumentOccurrence>,
    type_arguments: Vec<SourceSpan>,
    declaration_context: Option<DeclarationContext>,
    parent: Option<InvocationParent>,
}

impl InvocationOccurrence {
    pub(crate) fn new(
        span: SourceSpan,
        callee: WrittenCallee,
        arguments: Vec<ArgumentOccurrence>,
        type_arguments: Vec<SourceSpan>,
        declaration_context: Option<DeclarationContext>,
        parent: Option<InvocationParent>,
    ) -> Self {
        Self {
            span,
            callee,
            arguments,
            type_arguments,
            declaration_context,
            parent,
        }
    }

    pub(crate) fn span(&self) -> SourceSpan {
        self.span
    }

    pub(crate) fn callee(&self) -> &WrittenCallee {
        &self.callee
    }

    pub(crate) fn arguments(&self) -> &[ArgumentOccurrence] {
        &self.arguments
    }

    pub(crate) fn type_arguments(&self) -> &[SourceSpan] {
        &self.type_arguments
    }

    pub(crate) fn declaration_context(&self) -> Option<&DeclarationContext> {
        self.declaration_context.as_ref()
    }

    pub(crate) fn parent(&self) -> Option<&InvocationParent> {
        self.parent.as_ref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InvocationEvidenceSet {
    source_id: String,
    source_hash: String,
    occurrences: Vec<InvocationOccurrence>,
}

impl InvocationEvidenceSet {
    pub(crate) fn new(
        source_id: String,
        source: &str,
        mut occurrences: Vec<InvocationOccurrence>,
    ) -> Self {
        occurrences.sort_by(|left, right| {
            left.span
                .start_byte
                .cmp(&right.span.start_byte)
                .then_with(|| right.span.end_byte.cmp(&left.span.end_byte))
        });
        Self {
            source_id,
            source_hash: content_hash(source.as_bytes()),
            occurrences,
        }
    }

    pub(crate) fn source_id(&self) -> &str {
        &self.source_id
    }

    pub(crate) fn source_hash(&self) -> &str {
        &self.source_hash
    }

    pub(crate) fn view<'a>(
        &'a self,
        expected_source_id: &str,
        source: &'a str,
    ) -> Result<InvocationEvidenceView<'a>, EvidenceMismatch> {
        if expected_source_id != self.source_id {
            return Err(EvidenceMismatch::SourceIdentityMismatch);
        }
        if content_hash(source.as_bytes()) != self.source_hash {
            return Err(EvidenceMismatch::SourceHashMismatch);
        }
        Ok(InvocationEvidenceView {
            evidence: self,
            source,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EvidenceMismatch {
    SourceIdentityMismatch,
    SourceHashMismatch,
}

impl std::fmt::Display for EvidenceMismatch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SourceIdentityMismatch => {
                formatter.write_str("invocation evidence source identity mismatch")
            }
            Self::SourceHashMismatch => {
                formatter.write_str("invocation evidence source hash mismatch")
            }
        }
    }
}

impl std::error::Error for EvidenceMismatch {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EvidenceSliceError {
    Reversed { start_byte: usize, end_byte: usize },
    OutOfBounds { span: SourceSpan, source_len: usize },
    NotUtf8Boundary { span: SourceSpan },
}

impl std::fmt::Display for EvidenceSliceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Reversed {
                start_byte,
                end_byte,
            } => write!(
                formatter,
                "reversed evidence span [{start_byte}, {end_byte})"
            ),
            Self::OutOfBounds { span, source_len } => write!(
                formatter,
                "evidence span [{}, {}) exceeds source length {source_len}",
                span.start_byte, span.end_byte
            ),
            Self::NotUtf8Boundary { span } => write!(
                formatter,
                "evidence span [{}, {}) is not on UTF-8 boundaries",
                span.start_byte, span.end_byte
            ),
        }
    }
}

impl std::error::Error for EvidenceSliceError {}

pub(crate) struct InvocationEvidenceView<'a> {
    evidence: &'a InvocationEvidenceSet,
    source: &'a str,
}

/// Validated written generic operands of one exact invocation. The type text
/// is syntax evidence; native type and target resolution remain independent.
#[cfg(any(feature = "csharp", test))]
pub(crate) struct WrittenTypeArguments<'a> {
    source: &'a str,
    spans: &'a [SourceSpan],
}

#[cfg(any(feature = "csharp", test))]
impl<'a> WrittenTypeArguments<'a> {
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.spans.len()
    }

    pub(crate) fn get(&self, index: usize) -> Option<(SourceSpan, &'a str)> {
        let span = *self.spans.get(index)?;
        Some((span, self.source.get(span.start_byte()..span.end_byte())?))
    }
}

impl<'a> InvocationEvidenceView<'a> {
    #[cfg(feature = "angular")]
    pub(crate) fn borrows_source(&self, source: &str) -> bool {
        std::ptr::eq(self.source, source)
    }

    #[cfg(feature = "angular")]
    pub(crate) fn source_hash(&self) -> &str {
        self.evidence.source_hash()
    }

    pub(crate) fn source_id(&self) -> &str {
        self.evidence.source_id()
    }

    pub(crate) fn occurrences(&self) -> &[InvocationOccurrence] {
        &self.evidence.occurrences
    }

    /// Occurrences are sorted by start, with enclosing calls first on ties.
    #[cfg(any(feature = "angular", test))]
    pub(crate) fn outermost_at_start(&self, start: usize) -> Option<&InvocationOccurrence> {
        let occurrences = self.occurrences();
        let index = occurrences.partition_point(|call| call.span().start_byte() < start);
        occurrences
            .get(index)
            .filter(|call| call.span().start_byte() == start)
    }

    pub(crate) fn occurrence_at_span(&self, span: SourceSpan) -> Option<&InvocationOccurrence> {
        self.occurrences_from_span(span)
            .first()
            .filter(|call| call.span() == span)
    }

    fn occurrences_from_span(&self, span: SourceSpan) -> &[InvocationOccurrence] {
        let key = |span: SourceSpan| (span.start_byte(), std::cmp::Reverse(span.end_byte()));
        let occurrences = self.occurrences();
        let index = occurrences.partition_point(|call| key(call.span()) < key(span));
        &occurrences[index..]
    }

    #[cfg(any(feature = "typescript", test))]
    pub(crate) fn unique_occurrence_at_span(&self, span: SourceSpan) -> Option<&InvocationOccurrence> {
        let (call, rest) = self.occurrences_from_span(span).split_first()?;
        (call.span() == span && rest.first().is_none_or(|next| next.span() != span))
            .then_some(call)
    }

    #[cfg(test)]
    pub(crate) fn written_type_arguments(&self, invocation: SourceSpan) -> Option<WrittenTypeArguments<'_>> {
        let call = self.unique_occurrence_at_span(invocation)?;
        self.validate_written_type_arguments(call)
    }

    /// For consumers already walking the retained occurrences in source order.
    #[cfg(feature = "csharp")]
    pub(crate) fn written_type_arguments_at(&self, index: usize) -> Option<WrittenTypeArguments<'_>> {
        let occurrences = self.occurrences();
        let call = occurrences.get(index)?;
        let span = call.span();
        if index.checked_sub(1).and_then(|previous| occurrences.get(previous)).is_some_and(|previous| previous.span() == span)
            || occurrences.get(index + 1).is_some_and(|next| next.span() == span)
        {
            return None;
        }
        self.validate_written_type_arguments(call)
    }

    #[cfg(any(feature = "csharp", test))]
    fn validate_written_type_arguments<'b>(&'b self, call: &'b InvocationOccurrence) -> Option<WrittenTypeArguments<'b>> {
        let invocation = call.span();
        let reference = call.callee().reference_span()?;
        if !invocation.contains(reference) {
            return None;
        }
        let end = call.arguments().first().map_or(invocation.end_byte(), |argument| argument.span().start_byte());
        let mut previous = reference.end_byte();
        for span in call.type_arguments() {
            if span.start_byte() < previous || span.start_byte() >= span.end_byte()
                || span.end_byte() > end || !invocation.contains(*span) || self.slice(*span).is_err()
            {
                return None;
            }
            previous = span.end_byte();
        }
        Some(WrittenTypeArguments { source: self.source, spans: call.type_arguments() })
    }

    pub(crate) fn slice(&self, span: SourceSpan) -> Result<&'a str, EvidenceSliceError> {
        if !SourceSpan::new(0, self.source.len())
            .expect("zero-to-length span is valid")
            .contains(span)
        {
            return Err(EvidenceSliceError::OutOfBounds {
                span,
                source_len: self.source.len(),
            });
        }
        if !self.source.is_char_boundary(span.start_byte)
            || !self.source.is_char_boundary(span.end_byte)
        {
            return Err(EvidenceSliceError::NotUtf8Boundary { span });
        }
        Ok(&self.source[span.start_byte..span.end_byte])
    }
}

#[cfg(test)]
#[path = "../tests/ir/invocation_evidence.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/ir/invocation_generic_consumer.rs"]
mod generic_consumer_tests;

#[cfg(test)]
#[path = "../tests/ir/invocation_evidence_lifecycle.rs"]
mod lifecycle_tests;
