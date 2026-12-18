// src/spring_meta/annotations.rs
//
// Spring annotation extraction — Tier 1 of the Meta-Layer.
//
// Extract Spring annotations and `Φ` markers from Java type captures without
// reparsing. Field-level declarations are delegated to `annotations::fields`.

use crate::compression::Fidelity;
use crate::layers::meta::http::{Method, compile_reference};
use crate::meta_util::{consume_call_expression, split_top_level};
use crate::spring_meta::markers::{
    RequestMappingMapping, build_autowired_line, build_bean_line, build_configuration_line,
    build_configuration_properties_line, build_controller_line, build_repository_line,
    build_request_mapping_line, build_rest_controller_line, build_service_line, build_value_line,
};

mod capture;
mod fields;
pub(crate) use capture::{Capture, MethodAnnotation};
use fields::{AnnotatedField, collect_field_annotations};

/// Result of [`extract_annotations`]: the Φ marker lines.
pub struct AnnotationsResult {
    /// Φ marker lines (Φrest:, Φsvc:, etc.).
    pub lines: Vec<String>,
}

/// Extract every Spring annotation on the given class capture and
/// emit the corresponding `Φ` marker lines. Returns `None` if no
/// Spring annotation is present.
///
/// `raw_class` is the text of a `class.root` / `interface.root` /
/// `record.root` capture as produced by the Java capture pipeline.
///
/// `fidelity` controls the verbosity of the output:
/// - `Low`    → only class-level summaries (`@RestController`,
///   `@Service`, `@Repository`, `@Controller`, `@Configuration`).
///   No field-level `@Autowired`, no `@RequestMapping` details.
/// - `Medium` → add `@RequestMapping` method mappings; skip
///   field-level `@Autowired`.
/// - `High`   → emit everything including field-level `@Autowired`
///   and `@Value` / `@ConfigurationProperties` markers.
pub fn extract_annotations(raw_class: &str, fidelity: Fidelity) -> Option<AnnotationsResult> {
    project_annotations(&Capture::new(raw_class)?, fidelity)
}

pub(crate) fn project_annotations(
    capture: &Capture<'_>,
    fidelity: Fidelity,
) -> Option<AnnotationsResult> {
    let class_name = capture.name.clone().unwrap_or_else(|| "?".to_string());

    let mut lines: Vec<String> = Vec::new();
    let mut request_mappings: Vec<RequestMappingMapping> = Vec::new();
    let mut autowired_fields = Vec::new();
    let mut value_fields = Vec::new();
    let mut bean_methods: Vec<String> = Vec::new();
    let mut config_props_class: Option<String> = None;
    let mut class_kind: Option<AnnotationKind> = None; // Track class-level annotation

    for anno in &capture.annotations {
        match anno.kind {
            AnnotationKind::RestController => {
                request_mappings.extend_from_slice(anno.request_mappings());
                class_kind = Some(AnnotationKind::RestController);
            }
            AnnotationKind::Controller => {
                request_mappings.extend_from_slice(anno.request_mappings());
                class_kind = Some(AnnotationKind::Controller);
            }
            AnnotationKind::Service => {
                lines.push(build_service_line(&class_name));
            }
            AnnotationKind::Repository => {
                lines.push(build_repository_line(&class_name));
            }
            AnnotationKind::Configuration => {
                lines.push(build_configuration_line(&class_name));
            }
            AnnotationKind::RequestMapping => {
                request_mappings.extend_from_slice(anno.request_mappings());
                // Don't set class_kind — @RequestMapping is supplementary to @RestController/@Controller
                if class_kind.is_none() {
                    class_kind = Some(AnnotationKind::RequestMapping);
                }
            }
            AnnotationKind::Verb(method) => {
                request_mappings.extend(decode_verb_mappings(method, &anno.arg));
            }
            AnnotationKind::Bean => {
                bean_methods.push(anno.arg.trim().to_string());
            }
            AnnotationKind::ConfigurationProperties => {
                config_props_class = Some(class_name.clone());
            }
            AnnotationKind::Autowired | AnnotationKind::Value | AnnotationKind::Other => {}
        }
    }

    // Method-level markers: scan the class body for @Bean, @GetMapping, etc.
    if fidelity != Fidelity::Low {
        for annotation in capture.methods() {
            match annotation {
                MethodAnnotation::Bean(name) => bean_methods.push(name.clone()),
                MethodAnnotation::Mapping { .. } => {
                    request_mappings.extend_from_slice(annotation.mappings())
                }
            }
        }
    }

    // Emit class-level lines now that all request_mappings are collected
    if let Some(kind) = class_kind {
        match kind {
            AnnotationKind::RestController => {
                lines.push(build_rest_controller_line(&class_name, &request_mappings));
            }
            AnnotationKind::Controller => {
                lines.push(build_controller_line(&class_name, &request_mappings));
            }
            AnnotationKind::RequestMapping => {
                lines.push(build_request_mapping_line(&class_name, &request_mappings));
            }
            _ => {}
        }
    }

    // Emit separate Φmap: line for request mappings
    if !request_mappings.is_empty() {
        // Only emit a Φmap: line if one hasn't already been emitted
        if !lines.iter().any(|l| l.starts_with("Φmap:")) {
            lines.push(build_request_mapping_line(&class_name, &request_mappings));
        }
    }

    // Field-level markers: scan the class body for @Autowired and @Value
    if fidelity == Fidelity::High {
        for field in capture.fields() {
            match field.kind {
                AnnotationKind::Autowired => {
                    autowired_fields.push(field.name);
                }
                AnnotationKind::Value => {
                    value_fields.push(field.name);
                }
                _ => {}
            }
        }
    }

    // Emit field-level @Autowired markers
    for field in autowired_fields {
        lines.push(build_autowired_line(field));
    }

    // Emit field-level @Value markers
    for field in value_fields {
        lines.push(build_value_line(field));
    }

    // Emit @Bean method markers
    for method in &bean_methods {
        lines.push(build_bean_line(method));
    }

    // Emit @ConfigurationProperties marker
    if let Some(class) = config_props_class {
        lines.push(build_configuration_properties_line(&class));
    }

    if lines.is_empty() {
        None
    } else {
        Some(AnnotationsResult { lines })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AnnotationKind {
    RestController,
    Controller,
    Service,
    Repository,
    Configuration,
    RequestMapping,
    Verb(Method),
    Autowired,
    Value,
    Bean,
    ConfigurationProperties,
    Other,
}

pub(crate) fn collect_annotations(head: &str) -> Vec<Annotation> {
    let mut annotations: Vec<Annotation> = Vec::new();
    let bytes = head.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while let Some(kind) = next_written_annotation(head, &mut i) {
        while i < len && (bytes[i] == b' ' || bytes[i] == b'\t' || bytes[i] == b'\n') {
            i += 1;
        }
        let mut arg = String::new();
        if i < len && bytes[i] == b'(' {
            if let Some((consumed, arg_str)) = consume_call_expression(head, i) {
                i += consumed;
                arg = arg_str;
            } else {
                i += 1;
            }
        }
        annotations.push(Annotation {
            arg,
            kind,
            request_mappings: Default::default(),
        });
    }

    annotations
}

#[derive(Debug, Clone)]
pub(crate) struct Annotation {
    pub(crate) arg: String,
    pub(crate) kind: AnnotationKind,
    request_mappings: std::cell::OnceCell<Vec<RequestMappingMapping>>,
}

impl Annotation {
    pub(crate) fn request_mappings(&self) -> &[RequestMappingMapping] {
        self.request_mappings.get_or_init(|| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| {
                counts.spring_class_route_decodes += 1;
            });
            parse_request_mappings(&self.arg)
        })
    }
}

fn next_written_annotation(source: &str, cursor: &mut usize) -> Option<AnnotationKind> {
    let bytes = source.as_bytes();
    while let Some(offset) = bytes.get(*cursor..)?.iter().position(|&byte| byte == b'@') {
        let start = *cursor + offset + 1;
        *cursor = start;
        while bytes
            .get(*cursor)
            .is_some_and(|&byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$'))
        {
            *cursor += 1;
        }
        if *cursor > start {
            return Some(classify_annotation(&source[start..*cursor]));
        }
    }
    None
}

pub(super) const STRONG_ANNOTATIONS: &[(&str, AnnotationKind)] = &[
    ("@RestController", AnnotationKind::RestController),
    ("@Controller", AnnotationKind::Controller),
    ("@Service", AnnotationKind::Service),
    ("@Repository", AnnotationKind::Repository),
    ("@Configuration", AnnotationKind::Configuration),
    ("@SpringBootApplication", AnnotationKind::Other),
    ("@EnableAutoConfiguration", AnnotationKind::Other),
    ("@ComponentScan", AnnotationKind::Other),
    ("@RequestMapping", AnnotationKind::RequestMapping),
];

pub(super) const WEAK_ANNOTATIONS: &[(&str, AnnotationKind)] = &[
    ("@Autowired", AnnotationKind::Autowired),
    ("@Value(", AnnotationKind::Value),
    ("@ConfigurationProperties", AnnotationKind::ConfigurationProperties),
    ("@Bean", AnnotationKind::Bean),
    ("@Primary", AnnotationKind::Other),
    ("@Qualifier", AnnotationKind::Other),
];

fn classify_annotation(name: &str) -> AnnotationKind {
    STRONG_ANNOTATIONS
        .iter()
        .chain(WEAK_ANNOTATIONS)
        .find_map(|&(pattern, kind)| {
            (pattern.trim_start_matches('@').trim_end_matches('(') == name).then_some(kind)
        })
        .or_else(|| written_verb(name).map(AnnotationKind::Verb))
        .unwrap_or(AnnotationKind::Other)
}

fn written_verb(name: &str) -> Option<Method> {
    written_http_verbs()
        .iter()
        .find_map(|&(annotation, method)| {
            (annotation.strip_prefix('@') == Some(name)).then_some(method)
        })
}

pub(super) fn written_http_verbs() -> &'static [(&'static str, Method)] {
    static VERBS: std::sync::OnceLock<Vec<(&'static str, Method)>> = std::sync::OnceLock::new();
    VERBS.get_or_init(|| {
        compile_reference(
            include_str!("annotations/http-reference.json"),
            |(name, method): (&'static str, &'static str)| {
                name.strip_prefix('@').filter(|name| !name.is_empty())?;
                Some((name, Method::from_token(method)?))
            },
        )
        .expect("valid written Spring HTTP reference profile")
    })
}

fn decode_verb_mappings(method: Method, arguments: &str) -> Vec<RequestMappingMapping> {
    parse_mapping_paths(arguments)
        .into_iter()
        .map(|path| RequestMappingMapping {
            method: Some(method.as_str().to_owned()),
            path,
        })
        .collect()
}

fn visit_mapping_fields(arguments: &str, mut visit: impl FnMut(&str, &str)) {
    let arguments = arguments.trim();
    let Some(body) = arguments
        .strip_prefix('{')
        .and_then(|body| body.strip_suffix('}'))
    else {
        return;
    };
    for part in split_top_level(body, ',') {
        if let Some((key, value)) = part.trim().split_once(':') {
            visit(key.trim(), unquote(value.trim()));
        }
    }
}

fn mapping_literal(arguments: &str) -> Option<&str> {
    let arguments = arguments.trim();
    arguments
        .starts_with(['"', '\''])
        .then(|| unquote(arguments))
}

fn parse_request_mappings(arguments: &str) -> Vec<RequestMappingMapping> {
    let mut path = mapping_literal(arguments).map(str::to_owned);
    let mut method = None;
    visit_mapping_fields(arguments, |key, value| match key {
        "value" | "path" => path = Some(value.to_owned()),
        "method" => method = Some(value.to_owned()),
        _ => {}
    });
    path.map(|path| RequestMappingMapping { method, path })
        .into_iter()
        .collect()
}

fn parse_mapping_paths(arguments: &str) -> Vec<String> {
    let mut paths: Vec<_> = mapping_literal(arguments)
        .map(str::to_owned)
        .into_iter()
        .collect();
    visit_mapping_fields(arguments, |key, value| {
        if matches!(key, "value" | "path") {
            paths.push(value.to_owned());
        }
    });
    paths
}

pub(crate) fn collect_method_annotations(body: &str) -> Vec<(String, AnnotationKind, String)> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| {
        counts.spring_method_scan_calls += 1;
        counts.spring_method_scan_bytes += body.len();
    });
    let mut out: Vec<(String, AnnotationKind, String)> = Vec::new();
    let bytes = body.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while let Some(kind) = next_written_annotation(body, &mut i) {
        if matches!(kind, AnnotationKind::Bean | AnnotationKind::Verb(_)) {
            // Extract annotation arguments
            let mut arg = String::new();
            if i < len && bytes[i] == b'(' {
                if let Some((consumed, arg_str)) = consume_call_expression(body, i) {
                    arg = arg_str;
                    i += consumed;
                } else {
                    i += 1;
                }
            }

            // Scan forward to find method parameter list '('
            // Skip everything until we hit '(' or ';' or '{'
            while i < len {
                match bytes[i] {
                    b' ' | b'\t' | b'\n' | b'\r' => {
                        i += 1;
                    }
                    b'"' | b'\'' => {
                        let quote = bytes[i];
                        i += 1;
                        while i < len && bytes[i] != quote {
                            if bytes[i] == b'\\' && i + 1 < len {
                                i += 2;
                            } else {
                                i += 1;
                            }
                        }
                        i += 1;
                    }
                    b'(' => {
                        // Found method params, backtrack to get method name
                        let mut j = i;
                        // Skip whitespace before '('
                        while j > 0 && (bytes[j - 1] == b' ' || bytes[j - 1] == b'\t') {
                            j -= 1;
                        }
                        // Find start of identifier
                        let name_end = j;
                        while j > 0
                            && (bytes[j - 1].is_ascii_alphanumeric()
                                || bytes[j - 1] == b'_'
                                || bytes[j - 1] == b'$')
                        {
                            j -= 1;
                        }
                        let method_name = body[j..name_end].trim().to_string();
                        if !method_name.is_empty() {
                            out.push((method_name, kind, arg));
                        }
                        break;
                    }
                    b';' | b'{' => {
                        // End of annotation/method signature without finding method name
                        break;
                    }
                    _ => {
                        // Skip other characters (identifiers, <, >, etc.)
                        i += 1;
                    }
                }
            }
        }
    }

    out
}

// F-ANG-09: `consume_call_expression` now comes from the shared
// layer-agnostic `meta_util` primitive set (Round-8 structural audit).
// It returns `None` if the call expression is unterminated (was
// returning `i-open_paren` and slicing to end of text — silent EOF
// behaviour).

pub(crate) fn find_class_head_end(raw: &str) -> Option<usize> {
    if let Some(pos) = raw.find("class ") {
        return Some(pos);
    }
    if let Some(pos) = raw.find("interface ") {
        return Some(pos);
    }
    if let Some(pos) = raw.find("record ") {
        return Some(pos);
    }
    if let Some(pos) = raw.find('{') {
        return Some(pos);
    }
    None
}

/// Find the byte offset of the `{` that opens the class body, not any `{`
/// inside an annotation object literal. Scans from the type declaration keyword
/// forward, tracking brace depth so that `@RequestMapping({...})` braces
/// are skipped.
///
/// Supports all type keywords: class, interface, enum, record, struct.
/// The brace-depth + string-literal scan delegates to the shared
/// `meta_util::find_first_top_level` primitive (Round-8 structural audit)
/// — no hand-rolled scanner remains in this file.
pub(crate) fn find_class_body_open(raw: &str) -> Option<usize> {
    const TYPE_KW: &[(&str, usize)] = &[
        ("class ", 6),
        ("interface ", 10),
        ("enum ", 5),
        ("record ", 7),
        ("struct ", 7),
    ];
    for (kw, kw_len) in TYPE_KW {
        if let Some(pos) = raw.find(kw) {
            return crate::meta_util::find_first_top_level(raw, '{', pos + kw_len);
        }
    }
    None
}

fn extract_class_name(raw: &str) -> Option<String> {
    for (keyword, delimiter) in [("class ", '<'), ("interface ", '<'), ("record ", '(')] {
        let Some((_, after)) = raw.split_once(keyword) else {
            continue;
        };
        let trimmed = after.trim_start();
        let end = trimmed
            .find(|c: char| c.is_whitespace() || c == delimiter || c == '{' || c == ',')
            .unwrap_or(trimmed.len());
        let name = &trimmed[..end];
        if !name.is_empty() {
            return Some(name.to_owned());
        }
    }
    None
}

fn unquote(s: &str) -> &str {
    let s = s.trim();
    if s.len() >= 2 {
        let bytes = s.as_bytes();
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return &s[1..s.len() - 1];
        }
    }
    s
}
