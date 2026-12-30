// src/spring_meta/mod.rs
//
// Spring Boot Meta-Layer — Tier 1 (Annotations) + Tier 2 (Layer Bundling).
//
// The Meta-Layer is **purely additive**: it never modifies the existing
// Java compaction output. It only appends a `Φ` block below the existing
// compacted class entry. Existing users see no change; Spring Boot users
// get enriched output with `@RestController` / `@Service` / `@Repository`
// / `@RequestMapping` context.
//
// # Module structure
//
// - `detect`     : Spring Boot detection heuristic
// - `annotations`: `@RestController` / `@Service` / `@Repository` /
//                  `@Controller` / `@Configuration` / `@RequestMapping` extractor
// - `markers`    : `Φ` marker construction & expansion
// - `properties` : application.properties / application.yml extractor
// - `semantic`   : Semantic edge extraction (extract_semantic_edges)
// - `footer`     : `§ΦMAP` workspace footer formatter
// - (this file)  : Public surface, `MetaBlock` struct, `run_meta_layer`

/// Increment marker and semantic generations independently when identical
/// Spring inputs change that producer's durable markers or semantic edges.
#[cfg(feature = "spring_boot")]
pub(crate) const MARKER_PRODUCER_GENERATION: u32 = 3;
#[cfg(feature = "spring_boot")]
pub(crate) const SEMANTIC_PRODUCER_GENERATION: u32 = 3;

pub(crate) mod annotations;
pub(crate) mod detect;
#[cfg(test)]
mod evaluation_metrics;
pub(crate) mod markers;
pub mod properties;
pub mod semantic;

#[cfg(test)]
pub(crate) use evaluation_metrics::record_detection;
#[cfg(all(test, feature = "spring_boot"))]
pub(crate) use evaluation_metrics::record_evaluation;
#[cfg(all(test, feature = "spring_boot"))]
pub(crate) use evaluation_metrics::{
    detection_count, evaluation_count, reset_detection_count, reset_evaluation_count,
};

use crate::compression::Fidelity;

#[cfg(feature = "spring_boot")]
pub(crate) fn evaluate_captures(
    marker_captures: &[String],
    semantic_captures: &[(String, String)],
    fidelity: Fidelity,
    field_parity: Option<&annotations::FieldParity<'_>>,
    source_regions: Option<(&crate::meta_util::LexicalRegions, &[usize])>,
) -> (MetaBlock, Vec<crate::layers::meta::semantic::SemanticEdge>) {
    let mut block = MetaBlock::default();
    let mut edges = Vec::new();
    if marker_captures
        .iter()
        .eq(semantic_captures.iter().map(|(_, text)| text))
    {
        for (ordinal, text) in marker_captures.iter().enumerate() {
            let regions = source_regions.and_then(|(regions, offsets)| {
                offsets.get(ordinal).copied().map(|start| (regions, start))
            });
            let Some(capture) = annotations::Capture::with_source_regions(text, regions) else { continue };
            if let Some(parity) = field_parity {
                parity.compare(ordinal, &capture);
            }
            if let Some(result) = annotations::project_annotations(&capture, fidelity) {
                block.lines.extend(result.lines);
            }
            edges.extend(semantic::project_edges(&capture, fidelity));
        }
    } else {
        // The two views may overlap without having identical membership or order.
        // Reuse written evidence by exact capture text while preserving both
        // output sequences and repeated occurrences.
        let mut captures = std::collections::HashMap::new();
        for text in marker_captures {
            let capture = captures
                .entry(text.as_str())
                .or_insert_with(|| annotations::Capture::new(text));
            if let Some(result) = capture
                .as_ref()
                .and_then(|capture| annotations::project_annotations(capture, fidelity))
            {
                block.lines.extend(result.lines);
            }
        }
        for (_, text) in semantic_captures {
            let capture = captures
                .entry(text.as_str())
                .or_insert_with(|| annotations::Capture::new(text));
            if let Some(capture) = capture.as_ref() {
                edges.extend(semantic::project_edges(capture, fidelity));
            }
        }
    }
    (block, edges)
}

/// The Meta-Layer output for a single Java file.
///
/// `None` means "not a Spring Boot file" — the caller should not emit any
/// Φ block at all (zero overhead, byte-identical to non-Spring output).
///
/// `Some(block)` means "Spring Boot file" — the caller should append the
/// Φ block lines below the existing compacted class entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MetaBlock {
    /// One `Φ` line per Spring-bearing class, in document order.
    /// Each line is the fully-formatted marker line (e.g. `Φrest:UserController map=[GET /api/users]`).
    /// Already newline-separated; caller is responsible for the
    /// surrounding `// --- Φ Spring Boot Meta ---` header.
    pub lines: Vec<String>,
}

impl MetaBlock {
    /// Returns `true` if there are no Φ lines to emit (i.e. the
    /// caller should skip the entire `// --- Φ Spring Boot Meta ---` block).
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Render the full Φ block, including the header. Returns an
    /// empty string when the block is empty (so callers can `+=`
    /// blindly).
    pub fn render(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        let mut s = String::new();
        s.push_str("// --- Φ Spring Boot Meta ---\n");
        for line in &self.lines {
            s.push_str(line);
            s.push('\n');
        }
        s
    }
}

/// Run the Spring Boot Meta-Layer pass on a single Java file's raw source
/// text. Returns `None` when the file is not a Spring Boot file (no
/// Spring annotations present), and `Some(MetaBlock)` when at least one
/// class carries a recognised Spring annotation.
///
/// The function is deliberately **string-based** for Phase 1 — it
/// does not re-parse the AST. The Java capture pipeline has already
/// given us `class.root` / `interface.root` / `record.root` captures;
/// we walk the raw text of each capture looking for annotations that
/// immediately precede it. This is the same strategy used by
/// `angular_meta::decorators` and is sufficient for the Phase 1
/// deliverable (no new dependencies, no AST changes).
///
/// # Arguments
///
/// - `source_code`    : the full source text of the file being compressed
/// - `class_captures` : the slice texts of each class/interface/record capture
///   (in document order, already sorted by `run_capture_pipeline`)
/// - `fidelity`       : fidelity level (controls verbosity):
///   - `Fidelity::Low`    → emit only class-level summaries (`@RestController`,
///     `@Service`, `@Repository`, `@Controller`). No field-level `@Autowired`,
///     no `@RequestMapping` details.
///   - `Fidelity::Medium` → add `@RequestMapping` method mappings; skip
///     field-level `@Autowired`.
///   - `Fidelity::High`   → emit everything including field-level `@Autowired`
///     and `@Value` / `@ConfigurationProperties` markers.
pub fn run_meta_layer(
    source_code: &str,
    class_captures: &[String],
    fidelity: Fidelity,
) -> Option<MetaBlock> {
    // Tier 0 (detection): is this a Spring Boot file at all?
    if !detect::is_spring_file(source_code) {
        return None;
    }

    run_meta_layer_for_applicable_source(class_captures, fidelity)
}

fn run_meta_layer_for_applicable_source(
    class_captures: &[String],
    fidelity: Fidelity,
) -> Option<MetaBlock> {
    // Tier 1 (extraction): walk each class capture and emit Φ lines.
    let mut block = MetaBlock::default();
    for raw_class in class_captures {
        if let Some(result) = annotations::extract_annotations(raw_class, fidelity) {
            block.lines.extend(result.lines);
        }
    }

    if block.is_empty() {
        // Spring Boot file but no Spring annotations on any class. Be
        // conservative — do not emit a Φ block header.
        return None;
    }

    Some(block)
}

#[cfg(all(test, feature = "spring_boot"))]
#[path = "../tests/spring_meta/mod.rs"]
mod tests;

#[cfg(all(test, feature = "spring_boot"))]
#[path = "../tests/spring_meta/work_af_perf_002.rs"]
mod work_af_perf_002;
