//! Stable Angular metadata block rendering.

/// A single named section of a meta-layer block.
///
/// Each section has its own header (e.g. `// --- Φ Angular Meta ---`
/// or `// --- Φ RxJS Meta ---`) and a set of `Φ` marker lines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MetaSection {
    /// The header line (e.g. `"// --- Φ Angular Meta ---"`).
    pub header: String,
    /// The `Φ` marker lines for this section.
    pub lines: Vec<String>,
}

/// The Meta-Layer output for a single `.ts` file.
///
/// `None` means "not an Angular file" — the caller should not emit any
/// Φ block at all (zero overhead, byte-identical to non-Angular
/// output).
///
/// `Some(block)` means "Angular file" — the caller should append the
/// Φ block lines below the existing compacted class entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MetaBlock {
    /// One `Φ` line per Angular-bearing class, in document order.
    /// Each line is the fully-formatted marker line (e.g. `Φcmp:Foo sel=...`).
    /// Already newline-separated; caller is responsible for the
    /// surrounding `// --- Φ Angular Meta ---` header.
    ///
    /// **Backward-compat:** this is the Angular decorator section.
    /// New layers (RxJS, NgRx, Signals, Routing, Reactive Forms, Formly,
    /// Testing) use `sections`.
    pub lines: Vec<String>,
    /// Named sections for additional meta-layers (RxJS, NgRx, Formly, etc.).
    /// Each section carries its own header.
    pub sections: Vec<MetaSection>,
}

impl MetaBlock {
    /// Returns `true` if there are no Φ lines to emit (i.e. the
    /// caller should skip the entire `// --- Φ Angular Meta ---` block).
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.sections.iter().all(|s| s.lines.is_empty())
    }

    /// Render the full Φ block, including the header. Returns an
    /// empty string when the block is empty (so callers can `+=`
    /// blindly).
    pub fn render(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        let mut s = String::new();

        // Angular decorator section (backward-compat `lines` field).
        if !self.lines.is_empty() {
            s.push_str("// --- Φ Angular Meta ---\n");
            for line in &self.lines {
                s.push_str(line);
                s.push('\n');
            }
        }

        // Additional named sections (RxJS, NgRx, Signals, Routing).
        for section in &self.sections {
            if section.lines.is_empty() {
                continue;
            }
            s.push_str(&section.header);
            s.push('\n');
            for line in &section.lines {
                s.push_str(line);
                s.push('\n');
            }
        }

        s
    }
}

