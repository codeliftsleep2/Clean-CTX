// src/dotnet_meta/detect.rs
//
// .NET / C# detection heuristic.
//
// The Meta-Layer must run **only** on .NET framework files. Plain C#
// files (utility classes, POCOs, etc.) should pay **zero** overhead —
// no Φ markers, no extra parse, no newlines.
//
// # Strategy
//
// A-11 (Meta-layer detection hardening): We now use AST-based detection
// as the primary strategy to eliminate false positives from comments
// and string literals. We parse the source with tree-sitter and query
// for actual `attribute` AST nodes, then check if any match .NET-
// specific attribute names.
//
// Fallback: If AST parsing fails for any reason, we fall back to the
// original string-based detection to maintain backward compatibility.

use streaming_iterator::StreamingIterator;
use tree_sitter::{Parser, Query, QueryCursor};

use crate::compression::language::safe_csharp_language;
use super::semantic::aspnet_http_profile::detection_signals as aspnet_detection_signals;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DetectionReference<'a> {
    #[serde(borrow)]
    signals: Vec<&'a str>,
    #[serde(borrow)]
    registrations: Vec<&'a str>,
    #[serde(borrow)]
    mapping: WrittenMapping<'a>,
    pub(super) in_memory_cache: &'a str,
    pub(super) distributed_cache: &'a str,
    pub(super) response_cache: &'a str,
    #[serde(borrow)]
    pub(super) jobs: Vec<&'a str>,
    pub(super) logger_factory: &'a str,
    #[serde(borrow)]
    pub(super) jwt: RegistrationMarker<'a>,
    #[serde(borrow)]
    pub(super) telemetry: Vec<RegistrationMarker<'a>>,
    #[serde(borrow)]
    generic_markers: GenericMarkers<'a>,
    #[serde(borrow)]
    ef: WrittenEf<'a>,
    #[serde(borrow)]
    attributes: Vec<&'a str>,
    #[serde(borrow)]
    bases: Vec<&'a str>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RegistrationMarker<'a> {
    registration: &'a str,
    pub(super) marker: &'a str,
}

impl RegistrationMarker<'_> {
    pub(super) fn matches_written(&self, source: &str) -> bool {
        source.contains(self.marker) || source.contains(self.registration)
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GenericMarkers<'a> {
    pub(super) validator: &'a str,
    #[serde(borrow)]
    pub(super) identity: Vec<&'a str>,
    pub(super) logger: &'a str,
}

pub(super) fn generic_markers() -> &'static GenericMarkers<'static> {
    &reference().generic_markers
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WrittenMapping<'a> {
    pub(super) projection: &'a str,
    pub(super) member: &'a str,
    pub(super) ignore: &'a str,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WrittenEf<'a> {
    pub(super) model: &'a str,
    pub(super) entity: &'a str,
    pub(super) key: &'a str,
}

pub(super) fn written_ef() -> &'static WrittenEf<'static> {
    &reference().ef
}

pub(super) fn written_mapping() -> &'static WrittenMapping<'static> {
    &reference().mapping
}

/// Written compatibility scanners share the embedded rule spellings while
/// retaining their existing written-only qualification.
struct WrittenRoleSpellings {
    mapping: Vec<String>,
    entity_set: Vec<String>,
    mapping_bases: Vec<String>,
    entity_bases: Vec<String>,
    hub_bases: Vec<String>,
    test_classes: Vec<String>,
}

fn written_role_spellings() -> &'static WrittenRoleSpellings {
    static PREFIXES: std::sync::OnceLock<WrittenRoleSpellings> = std::sync::OnceLock::new();
    PREFIXES.get_or_init(|| {
        #[cfg(feature = "csharp")]
        let rules = &super::semantic::known_types::profile().rules;
        #[cfg(not(feature = "csharp"))]
        let reference = {
            #[derive(serde::Deserialize)]
            struct Rule {
                descriptor: String,
                export: String,
                claim: String,
            }
            #[derive(serde::Deserialize)]
            struct Reference {
                rules: Vec<Rule>,
            }
            serde_json::from_str::<Reference>(include_str!("semantic/native-type-reference.json"))
                .expect("valid embedded CLR role reference")
        };
        #[cfg(not(feature = "csharp"))]
        let rules = &reference.rules;
        let prefixes = |descriptor| {
            let mut prefixes: Vec<_> = rules.iter()
                .filter(|rule| rule.descriptor == descriptor)
                .filter_map(|rule| rule.export.rsplit('.').next().filter(|name| !name.is_empty()))
                .map(|name| format!("{name}<"))
                .collect();
            prefixes.sort_unstable();
            prefixes.dedup();
            prefixes
        };
        let bases = |claim| {
            let mut bases: Vec<_> = rules.iter()
                .filter(|rule| rule.descriptor == "dotnet:base-role" && rule.claim == claim)
                .filter_map(|rule| rule.export.rsplit('.').next().filter(|name| !name.is_empty()))
                .map(|name| format!(": {name}"))
                .collect();
            bases.sort_unstable();
            bases.dedup();
            bases
        };
        let mut test_classes: Vec<_> = rules.iter()
            .filter(|rule| rule.descriptor == "dotnet:attribute-role" && rule.claim == "test_class")
            .filter_map(|rule| rule.export.rsplit('.').next()?.strip_suffix("Attribute"))
            .filter(|name| !name.is_empty())
            .flat_map(|name| [format!("[{name}]"), format!("[{name}(")])
            .collect();
        test_classes.sort_unstable();
        test_classes.dedup();
        WrittenRoleSpellings {
            mapping: prefixes("dotnet:written-generic-invocation"),
            entity_set: prefixes("dotnet:entity-property"),
            mapping_bases: bases("mapping_profile"),
            entity_bases: bases("db_context"),
            hub_bases: bases("hub"),
            test_classes,
        }
    })
}

pub(super) fn written_mapping_prefixes() -> &'static [String] {
    &written_role_spellings().mapping
}

pub(super) fn written_entity_set_prefixes() -> &'static [String] {
    &written_role_spellings().entity_set
}

pub(super) fn written_hub_bases() -> &'static [String] {
    &written_role_spellings().hub_bases
}

pub(super) fn written_mapping_bases() -> &'static [String] {
    &written_role_spellings().mapping_bases
}

pub(super) fn written_entity_bases() -> &'static [String] {
    &written_role_spellings().entity_bases
}

pub(super) fn written_test_class_patterns() -> &'static [String] {
    &written_role_spellings().test_classes
}

pub(super) fn written_registration_prefixes() -> &'static [&'static str] {
    &reference().registrations
}

pub(super) fn reference() -> &'static DetectionReference<'static> {
    static REFERENCE: std::sync::OnceLock<DetectionReference<'static>> =
        std::sync::OnceLock::new();
    REFERENCE.get_or_init(|| {
        serde_json::from_str(include_str!("detection-reference.json"))
            .expect("valid .NET detection reference")
    })
}

struct AttributeDetection {
    names: std::collections::BTreeSet<&'static str>,
    #[cfg(feature = "dotnet")]
    written_patterns: Vec<String>,
}

fn attribute_detection() -> &'static AttributeDetection {
    static ATTRIBUTES: std::sync::OnceLock<AttributeDetection> = std::sync::OnceLock::new();
    ATTRIBUTES.get_or_init(|| {
        let names: std::collections::BTreeSet<_> = super::testing::detection_attributes()
            .filter_map(|pattern| pattern.strip_prefix('[')?.strip_suffix(']'))
            .chain(reference().attributes.iter().copied())
            .chain(aspnet_detection_signals().map(|(attribute, _)| attribute))
            .collect();
        AttributeDetection {
            #[cfg(feature = "dotnet")]
            written_patterns: names
                .iter()
                .flat_map(|attribute| [format!("[{attribute}]"), format!("[{attribute}(")])
                .collect(),
            names,
        }
    })
}

/// Tree-sitter query to find attribute nodes in C# AST.
/// In the C# tree-sitter grammar, attributes are represented as
/// `attribute` nodes containing an `attribute_name` and optional
/// `attribute_argument_list`.
const CS_ATTRIBUTE_QUERY: &str = r#"
    (attribute
        name: (identifier) @attr_name)
"#;
static COMPILED_CS_ATTRIBUTE_QUERY: std::sync::OnceLock<Result<Query, tree_sitter::QueryError>> =
    std::sync::OnceLock::new();

/// Tree-sitter query to find class declarations with base types in C# AST.
/// Captures only the base type's name (not the entire class declaration).
/// The `@class` capture was removed to avoid unnecessary node extraction.
const CS_BASE_CLASS_QUERY: &str = r#"
    (class_declaration
        (base_list
            (simple_base_type
                name: (identifier) @base_name)))
"#;
static COMPILED_CS_BASE_CLASS_QUERY: std::sync::OnceLock<Result<Query, tree_sitter::QueryError>> =
    std::sync::OnceLock::new();

/// Decide whether the given source code is from a .NET framework file.
///
/// A-11 (Meta-layer detection hardening): We now use AST-based detection
/// as the primary strategy to eliminate false positives from comments
/// and string literals. We parse the source with tree-sitter and query
/// for actual `attribute` AST nodes and `base_list` nodes, then check
/// if any match .NET-specific patterns.
///
/// Fallback: If AST parsing fails for any reason, we fall back to the
/// original string-based detection to maintain backward compatibility.
///
/// A file is ".NET framework" iff it contains at least one **strong**
/// signal from the list above, either detected via AST or string fallback.
///
/// Plain C# files (utility classes, POCOs, enums, etc.) return `false`
/// — they should not get any Φ markers.
pub fn is_dotnet_file(source: &str) -> bool {
    #[cfg(test)]
    super::detect_metrics::record_detection();

    // A-11: Try AST-based detection first (eliminates false positives
    // from comments and string literals).
    if ast_based_dotnet_detect(source) {
        return true;
    }

    // Fallback: string-based detection for backward compatibility
    // (used when AST parsing fails or for non-CS files).
    string_based_dotnet_detect(source)
}

/// Detect .NET framework evidence without reparsing a source file that is
/// already inside the compilation pipeline.
#[cfg(feature = "dotnet")]
pub(crate) fn is_dotnet_file_with_regions(
    source: &str,
    lexical_regions: &crate::meta_util::LexicalRegions,
) -> bool {
    #[cfg(test)]
    super::detect_metrics::record_detection();

    // Preserve the established fallback contract exactly, including signals
    // that do not correspond to an attribute or base-class AST node.
    if string_based_dotnet_detect(source) {
        return true;
    }

    // The AST detector additionally recognizes parameterless attributes such
    // as `[HttpGet]`; the fallback table contains only their argument forms.
    attribute_detection().written_patterns.iter().any(|signal| {
        source
            .match_indices(signal.as_str())
            .any(|(position, _)| !lexical_regions.contains(position))
    })
}

/// AST-based .NET detection using tree-sitter.
/// Parses the source as C# and queries for attribute and base class nodes.
/// Only actual AST nodes are considered — comments and string literals
/// are ignored by the parser.
fn ast_based_dotnet_detect(source: &str) -> bool {
    // Quick check: if source doesn't contain "[" or ":" at all, skip AST parsing
    if !source.contains('[') && !source.contains(": ") {
        return false;
    }

    #[cfg(test)]
    super::detect_metrics::record_ast_parse();

    let mut parser = Parser::new();
    let language = match safe_csharp_language() {
        Some(lang) => lang,
        None => return false, // C# feature not enabled
    };

    if parser.set_language(&language).is_err() {
        return false;
    }

    let tree = match parser.parse(source, None) {
        Some(tree) => tree,
        None => return false,
    };

    // Query 1: Check for .NET-specific attributes
    let query = match COMPILED_CS_ATTRIBUTE_QUERY
        .get_or_init(|| Query::new(&language, CS_ATTRIBUTE_QUERY))
    {
        Ok(query) => query,
        Err(_) => return false,
    };

    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(query, tree.root_node(), source.as_bytes());
    let attributes = &attribute_detection().names;

    while let Some(mat) = matches.next() {
        for capture in mat.captures.iter() {
            if let Ok(attr_text) = capture.node.utf8_text(source.as_bytes()) {
                if attributes.contains(attr_text) {
                    return true;
                }
            }
        }
    }

    // Query 2: Check for .NET-specific base classes
    let base_query = match COMPILED_CS_BASE_CLASS_QUERY
        .get_or_init(|| Query::new(&language, CS_BASE_CLASS_QUERY))
    {
        Ok(query) => query,
        Err(_) => return false, // If the query failed, rely on fallback
    };

    let mut cursor2 = QueryCursor::new();
    let mut base_matches = cursor2.matches(base_query, tree.root_node(), source.as_bytes());

    while let Some(mat) = base_matches.next() {
        for capture in mat.captures.iter() {
            if let Ok(base_text) = capture.node.utf8_text(source.as_bytes()) {
                if reference().bases.contains(&base_text) {
                    return true;
                }
            }
        }
    }

    false
}

/// Original string-based .NET detection (fallback).
/// This is the pre-A-11 implementation kept for backward compatibility.
fn string_based_dotnet_detect(source: &str) -> bool {
    let generic = generic_markers();
    let profile = reference();
    super::testing::detection_attributes()
        .chain(profile.signals.iter().copied())
        .chain([
            profile.in_memory_cache,
            profile.distributed_cache,
            profile.response_cache,
            profile.logger_factory,
        ])
        .chain(profile.jobs.iter().copied())
        .chain(
            std::iter::once(&profile.jwt)
                .chain(&profile.telemetry)
                .map(|entry| entry.registration),
        )
        .chain(written_registration_prefixes().iter().copied())
        .chain(aspnet_detection_signals().map(|(_, prefix)| prefix))
        .chain([generic.validator, generic.logger])
        .chain(generic.identity.iter().copied())
        .chain([written_ef().key])
        .chain(written_mapping_bases().iter().map(String::as_str))
        .chain(written_hub_bases().iter().map(String::as_str))
        .chain(written_entity_bases().iter().map(String::as_str))
        .chain(written_mapping_prefixes().iter().map(String::as_str))
        .chain(written_entity_set_prefixes().iter().map(String::as_str))
        .any(|signal| source.contains(signal))
}

#[cfg(all(test, feature = "dotnet"))]
#[path = "../tests/dotnet_meta/detect.rs"]
mod tests;
