// src/spring_meta/detect.rs
//
// Spring Boot detection heuristic.
//
// The Meta-Layer must run **only** on Spring Boot files. Plain Java
// files should pay **zero** overhead — no Φ markers, no extra parse,
// no newlines.
//
// # Strategy
//
// A-11 (Meta-layer detection hardening): We now use AST-based detection
// as the primary strategy to eliminate false positives from comments
// and string literals. We parse the source with tree-sitter and query
// for actual annotation AST nodes, then check if any match Spring-
// specific annotation names.
//
// Fallback: If AST parsing fails for any reason, we fall back to the
// original string-based detection to maintain backward compatibility.

use streaming_iterator::StreamingIterator;
use tree_sitter::{Parser, Query, QueryCursor};

use super::annotations::{annotation_pattern_candidates, weak_import_qualifier};
use crate::compression::language::safe_java_language;

/// Tree-sitter query to find annotation nodes in Java AST.
/// We capture the full annotation text to check against our list.
const SPRING_ANNOTATION_QUERY: &str = r#"
    (annotation) @annotation
"#;
static COMPILED_SPRING_ANNOTATION_QUERY: std::sync::OnceLock<
    Result<Query, tree_sitter::QueryError>,
> = std::sync::OnceLock::new();

/// Decide whether the given source code is from a Spring Boot file.
///
/// A-11 (Meta-layer detection hardening): We now use AST-based detection
/// as the primary strategy to eliminate false positives from comments
/// and string literals. We parse the source with tree-sitter and query
/// for actual annotation AST nodes, then check if any match Spring-
/// specific annotation names.
///
/// Fallback: If AST parsing fails for any reason, we fall back to the
/// original string-based detection to maintain backward compatibility.
///
/// A file is "Spring Boot" iff:
/// 1. It contains at least one **strong** annotation (`@RestController`,
///    `@Service`, `@Repository`, `@Configuration`, `@RequestMapping`, etc.), OR
/// 2. It imports from `org.springframework` AND has at least one
///    weak annotation (`@Autowired`, `@Value`, `@Bean`, etc.).
///
/// Plain `@Autowired` alone (no strong signal, no Spring import) returns
/// `false` — that annotation is also used in plain Spring Framework
/// contexts, and a false positive would inject meaningless `Φ` markers
/// into non-Spring output.
pub fn is_spring_file(source: &str) -> bool {
    #[cfg(test)]
    super::record_detection();

    let mut imported = None;
    source.contains('@')
        && (parse_and_detect(source, &mut imported) || string_based_spring_detect(source, &mut imported))
}

#[cfg(feature = "spring_boot")]
pub(crate) fn is_spring_java_capture(
    source: &str,
    language: &tree_sitter::Language,
    tree: &tree_sitter::Tree,
) -> bool {
    #[cfg(test)]
    super::record_detection();

    let mut imported = None;
    source.contains('@')
        && (has_spring_annotation(source, language, tree, &mut imported)
            || string_based_spring_detect(source, &mut imported))
}

fn parse_and_detect(source: &str, imported: &mut Option<bool>) -> bool {
    let mut parser = Parser::new();
    let language = match safe_java_language() {
        Some(lang) => lang,
        None => return false,
    };

    if parser.set_language(&language).is_err() {
        return false;
    }

    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| {
        counts.spring_detection_parses += 1;
        counts.spring_detection_parse_bytes += source.len();
    });
    parser
        .parse(source, None)
        .is_some_and(|tree| has_spring_annotation(source, &language, &tree, imported))
}

fn has_spring_annotation(
    source: &str,
    language: &tree_sitter::Language,
    tree: &tree_sitter::Tree,
    imported: &mut Option<bool>,
) -> bool {
    let query = match COMPILED_SPRING_ANNOTATION_QUERY
        .get_or_init(|| Query::new(language, SPRING_ANNOTATION_QUERY))
    {
        Ok(query) => query,
        Err(_) => return false,
    };

    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(query, tree.root_node(), source.as_bytes());

    while let Some(mat) = matches.next() {
        for capture in mat.captures.iter() {
            if let Ok(annotation_text) = capture.node.utf8_text(source.as_bytes()) {
                // The tree-sitter Java grammar's `annotation` node captures
                // the annotation name (with or without @ depending on grammar version).
                // Try matching with both formats.
                let text = annotation_text.trim();

                // Try direct match with @ prefix
                let written_name = text.strip_prefix('@').unwrap_or(text);
                for &(pattern, strong) in annotation_pattern_candidates(written_name) {
                    let name = pattern.trim_start_matches('@');
                    if strong && written_name.starts_with(name) {
                        return true;
                    }
                    if !strong
                        && (text.starts_with(pattern) || text.starts_with(name.trim_end_matches('(')))
                        && has_spring_import(source, imported)
                    {
                        return true;
                    }
                }
            }
        }
    }

    false
}

/// Original string-based Spring detection (fallback).
/// This is the pre-A-11 implementation kept for backward compatibility.
///
/// A-11 enhancement: We now check if the match is in a comment to avoid
/// false positives from commented-out code or documentation.
pub(super) fn string_based_spring_detect(source: &str, imported: &mut Option<bool>) -> bool {
    let mut patterns = std::collections::BTreeMap::<_, FallbackPattern>::new();
    #[cfg(test)]
    let (mut line_visits, mut candidate_checks) = (0, 0);
    for (line_index, line) in source.lines().enumerate() {
        #[cfg(test)]
        {
            line_visits += 1;
        }
        let mut cursor = 0;
        let mut quotes = 0;
        let mut comment = None;
        for (position, _) in line.match_indices('@') {
            let suffix = &line[position..];
            let mut veto = None;
            let candidates = annotation_pattern_candidates(&suffix[1..]);
            #[cfg(test)]
            {
                candidate_checks += candidates.len();
            }
            for &(prefix, strong) in candidates {
                if !suffix.starts_with(prefix) {
                    continue;
                }
                let pattern = patterns.entry(prefix).or_insert(FallbackPattern {
                    strong, last_line: None, vetoed: false,
                });
                if pattern.vetoed || pattern.last_line == Some(line_index) {
                    continue;
                }
                pattern.last_line = Some(line_index);
                pattern.vetoed = *veto.get_or_insert_with(|| {
                    for &byte in &line.as_bytes()[cursor..position] {
                        match byte {
                            b'"' => quotes ^= 1,
                            b'\'' => quotes ^= 2,
                            _ => {}
                        }
                    }
                    cursor = position;
                    let (line_comment, closed_block_start) = *comment.get_or_insert_with(|| {
                        let trimmed = line.trim();
                        (
                            trimmed.starts_with("//") || trimmed.starts_with("/*"),
                            line.contains("*/").then(|| line.find("/*")),
                        )
                    });
                    quotes != 0 || line_comment
                        || closed_block_start.is_some_and(|start| start < Some(position))
                });
            }
        }
    }
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| {
        counts.spring_detection_fallback_lines += line_visits;
        counts.spring_detection_fallback_candidates += candidate_checks;
    });
    patterns.values().any(|pattern| pattern.strong && pattern.usable())
        || patterns.values().any(|pattern| !pattern.strong && pattern.usable())
            && has_spring_import(source, imported)
}

struct FallbackPattern {
    strong: bool,
    last_line: Option<usize>,
    vetoed: bool,
}

impl FallbackPattern {
    fn usable(&self) -> bool {
        self.last_line.is_some() && !self.vetoed
    }
}

fn has_spring_import(source: &str, imported: &mut Option<bool>) -> bool {
    *imported.get_or_insert_with(|| {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| counts.spring_detection_import_scans += 1);
        source.contains(weak_import_qualifier())
    })
}
