// src/spring_meta/annotations.rs
//
// Spring annotation extraction — Tier 1 of the Meta-Layer.
//
// Extract Spring annotations and `Φ` markers from Java type captures without
// reparsing. Field-level declarations are delegated to `annotations::fields`.

use crate::compression::Fidelity;
use crate::layers::meta::http::{EndpointRecipe, Method};
use crate::semantic_intelligence::compile_reference_rows;
use crate::meta_util::{borrow_call_expression, split_top_level_borrowed};
use crate::spring_meta::markers::{
    RequestMappingMapping, build_autowired_line, build_bean_line, build_configuration_line,
    build_configuration_properties_line, build_repository_line, build_service_line,
    build_value_line, mapping_suffix, render_mapped_class,
};

mod capture;
mod fields;
mod recipe;
mod route_operands;
pub(crate) use recipe::{JvmProjection, JvmRoleRecipe};
pub(crate) use capture::Capture;
use fields::{FieldAnnotations, collect_field_annotations};
#[cfg(feature = "spring_boot")]
pub(crate) use fields::trace_captured_fields;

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
    let class_name = capture.class_name().unwrap_or("?");

    let class = &capture.class;
    let mut lines: Vec<_> = class
        .markers
        .iter()
        .map(|kind| match kind {
            AnnotationKind::Service => build_service_line(class_name),
            AnnotationKind::Repository => build_repository_line(class_name),
            AnnotationKind::Configuration => build_configuration_line(class_name),
            _ => unreachable!("only class stereotypes have immediate markers"),
        })
        .collect();
    let include_methods = fidelity != Fidelity::Low;
    let mappings = mapping_suffix(capture.mappings(true, include_methods));
    match class.mapping_kind {
        Some(AnnotationKind::RestController) => lines.push(render_mapped_class("Φrest", class_name, &mappings)),
        Some(AnnotationKind::Controller) => lines.push(render_mapped_class("Φctrl", class_name, &mappings)),
        _ => {}
    }
    if class.mapping_kind == Some(AnnotationKind::RequestMapping) || !mappings.is_empty() {
        lines.push(render_mapped_class("Φmap", class_name, &mappings));
    }

    // Field-level markers: scan the class body for @Autowired and @Value
    if fidelity == Fidelity::High {
        let fields = capture.fields();
        lines.extend(
            fields
                .autowired
                .iter()
                .map(|field| build_autowired_line(field.name)),
        );
        lines.extend(fields.values.iter().map(|name| build_value_line(name)));
    }

    // Emit @Bean method markers
    for method in class.bean_names().chain(capture.method_bean_names(include_methods)) {
        lines.push(build_bean_line(method));
    }

    // Emit @ConfigurationProperties marker
    if class.configuration_properties {
        lines.push(build_configuration_properties_line(class_name));
    }

    if lines.is_empty() {
        None
    } else {
        Some(AnnotationsResult { lines })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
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

pub(crate) fn collect_annotations(head: &str) -> Vec<Annotation<'_>> {
    let mut annotations = Vec::new();
    let bytes = head.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while let Some(name) = next_written_annotation(head, &mut i) {
        let (recipe, endpoint) = classify_annotation(name);
        while i < len && (bytes[i] == b' ' || bytes[i] == b'\t' || bytes[i] == b'\n') {
            i += 1;
        }
        let mut arg = "";
        if i < len && bytes[i] == b'(' {
            if let Some((consumed, arg_str)) = borrow_call_expression(head, i) {
                i += consumed;
                arg = arg_str;
            } else {
                i += 1;
            }
        }
        annotations.push(Annotation {
            arg,
            recipe,
            endpoint,
            request_mappings: Default::default(),
        });
    }

    annotations
}

#[derive(Debug, Clone)]
pub(crate) struct Annotation<'a> {
    pub(crate) arg: &'a str,
    recipe: JvmRoleRecipe,
    endpoint: Option<&'static EndpointRecipe>,
    request_mappings: std::cell::OnceCell<Vec<RequestMappingMapping>>,
}

impl Annotation<'_> {
    pub(crate) fn request_mappings(&self) -> &[RequestMappingMapping] {
        self.request_mappings.get_or_init(|| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| {
                counts.spring_class_route_decodes += 1;
            });
            match self.recipe.role {
                AnnotationKind::Verb(method) => decode_verb_mappings(method, self.arg, self.endpoint),
                _ => parse_request_mappings(self.arg),
            }
        })
    }
}

fn next_written_annotation<'a>(source: &'a str, cursor: &mut usize) -> Option<&'a str> {
    let bytes = source.as_bytes();
    while let Some(offset) = bytes.get(*cursor..)?.iter().position(|&byte| byte == b'@') {
        let start = *cursor + offset + 1;
        *cursor = start;
        while bytes
            .get(*cursor)
            .is_some_and(|&byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$' | b'.'))
        {
            *cursor += 1;
        }
        if *cursor > start {
            return Some(&source[start..*cursor]);
        }
    }
    None
}

fn classify_annotation(name: &str) -> (JvmRoleRecipe, Option<&'static EndpointRecipe>) {
    let terminal = name.rsplit('.').next().unwrap_or(name);
    annotation_profile().get(terminal).filter(|row| {
        name == terminal || row.native.as_ref().is_some_and(|native| native.annotation == name)
            || row.http_annotation == Some(name)
    }).map_or(
        (JvmRoleRecipe { role: AnnotationKind::Other, projection: None }, None),
        |row| {
            #[cfg(all(feature = "angular", feature = "spring_boot"))]
            if row.native.is_some() {
                return (native_profile::written_role(terminal)
                    .unwrap_or(JvmRoleRecipe { role: AnnotationKind::Other, projection: None }), None);
            }
            #[cfg(all(feature = "angular", feature = "spring_boot"))]
            if row.http_annotation.is_some() && matches!(row.kind, AnnotationKind::Verb(_)) {
                let endpoint = native_profile::written_http_recipe(terminal);
                return (JvmRoleRecipe {
                    role: endpoint.map_or(AnnotationKind::Other, |recipe| AnnotationKind::Verb(recipe.method)),
                    projection: None,
                }, endpoint);
            }
            (JvmRoleRecipe { role: row.kind, projection: row.native.as_ref().and_then(|native| native.projection) }, None)
        },
    )
}

pub(super) fn annotation_patterns(strong: bool) -> impl Iterator<Item = &'static str> {
    annotation_profile()
        .values()
        .filter_map(move |row| (row.strong == strong).then_some(row.pattern))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenAnnotation<'a> {
    pattern: &'a str,
    strong: bool,
    kind: AnnotationKind,
    #[serde(borrow)]
    native: Option<NativeAnnotation<'a>>,
    http_annotation: Option<&'a str>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct NativeAnnotation<'a> {
    artifact: &'a str,
    annotation: &'a str,
    target: crate::semantic_intelligence::JvmAnnotationTarget,
    projection: Option<JvmProjection>,
}

#[cfg(any(feature = "typescript", feature = "csharp"))]
pub(crate) fn native_role_slot(target: crate::semantic_intelligence::JvmAnnotationTarget) -> &'static str {
    use crate::semantic_intelligence::JvmAnnotationTarget;
    match target {
        JvmAnnotationTarget::Type => "spring:annotation-type",
        JvmAnnotationTarget::Method => "spring:annotation-method",
        JvmAnnotationTarget::Field => "spring:annotation-field",
    }
}

pub(crate) fn native_role_allowed(kind: AnnotationKind, target: crate::semantic_intelligence::JvmAnnotationTarget) -> bool {
    use crate::semantic_intelligence::JvmAnnotationTarget;
    match target {
        JvmAnnotationTarget::Type => matches!(kind, AnnotationKind::RestController | AnnotationKind::Controller | AnnotationKind::Service | AnnotationKind::Repository | AnnotationKind::Configuration | AnnotationKind::ConfigurationProperties),
        JvmAnnotationTarget::Method => kind == AnnotationKind::Bean,
        JvmAnnotationTarget::Field => matches!(kind, AnnotationKind::Autowired | AnnotationKind::Value),
    }
}

type AnnotationProfile = std::collections::BTreeMap<&'static str, WrittenAnnotation<'static>>;

fn annotation_profile() -> &'static AnnotationProfile {
    &written_profile().annotations
}

pub(super) fn weak_import_qualifier() -> &'static str {
    written_profile().weak_import_qualifier
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenProfileSource<'a> {
    weak_import_qualifier: &'a str,
    #[serde(borrow)]
    annotations: Vec<WrittenAnnotation<'a>>,
}

struct WrittenProfile {
    weak_import_qualifier: &'static str,
    annotations: AnnotationProfile,
}

fn written_profile() -> &'static WrittenProfile {
    static PROFILE: std::sync::OnceLock<WrittenProfile> = std::sync::OnceLock::new();
    PROFILE.get_or_init(|| {
        let source: WrittenProfileSource<'static> =
            serde_json::from_str(include_str!("annotations/written-reference.json"))
                .expect("valid written Spring annotation reference");
        assert!(!source.weak_import_qualifier.trim().is_empty());
        let annotations = compile_reference_rows(
            source.annotations,
            |row: WrittenAnnotation<'static>| {
                let name = row.pattern.strip_prefix('@')?;
                let name = name.strip_suffix('(').unwrap_or(name);
                if let Some(native) = &row.native
                    && (native.artifact.is_empty()
                        || native.annotation.rsplit('.').next() != Some(name)
                        || !(JvmRoleRecipe { role: row.kind, projection: native.projection }).valid_for(native.target))
                {
                    return None;
                }
                if let Some(annotation) = row.http_annotation
                    && (annotation.rsplit('.').next() != Some(name)
                        || !matches!(row.kind, AnnotationKind::Verb(_) | AnnotationKind::RequestMapping)
                        || row.native.is_some())
                {
                    return None;
                }
                Some((name, row))
            },
        )
        .expect("valid written Spring annotation reference profile")
        .into_iter()
        .collect();
        WrittenProfile { weak_import_qualifier: source.weak_import_qualifier, annotations }
    })
}

#[cfg(all(feature = "angular", feature = "spring_boot"))]
#[path = "annotations/native_profile.rs"]
mod native_profile;
#[cfg(all(feature = "angular", feature = "spring_boot"))]
pub(crate) use native_profile::native_role_plan;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenRouteOperands {
    path: Vec<String>,
    method: String,
    method_prefix: String,
    artifact: String,
    allow_equal_path_aliases: bool,
}

fn written_route_operands() -> &'static WrittenRouteOperands {
    static OPERANDS: std::sync::OnceLock<WrittenRouteOperands> = std::sync::OnceLock::new();
    OPERANDS.get_or_init(|| {
        let mut operands: WrittenRouteOperands = serde_json::from_str(include_str!("annotations/written-route-operands.json"))
            .expect("valid written route operand definitions");
        crate::layers::meta::http::normalize_path_members(&mut operands.path)
            .expect("valid written path aliases");
        assert!(!operands.method.trim().is_empty() && !operands.path.contains(&operands.method)
            && !operands.method_prefix.trim().is_empty() && !operands.artifact.trim().is_empty());
        operands
    })
}

fn decode_verb_mappings(method: Method, arguments: &str, endpoint: Option<&EndpointRecipe>) -> Vec<RequestMappingMapping> {
    if let Some(mappings) = route_operands::java_mappings(arguments, Some(method), endpoint) {
        return mappings;
    }
    let mut mappings = Vec::new();
    let mut push_mapping = |path: &str| {
        mappings.push(RequestMappingMapping {
            method: Some(method.as_str().to_owned()),
            path: path.to_owned(),
        });
    };
    if let Some(path) = mapping_literal(arguments)
        && route_operands::accepts_shorthand(endpoint.map_or(
            written_route_operands().path.as_slice(),
            |recipe| recipe.path_members.as_slice(),
        ))
    {
        push_mapping(path);
    }
    visit_mapping_fields(arguments, endpoint, |operand, value| {
        if matches!(operand, MappingOperand::Path) {
            push_mapping(value);
        }
    });
    mappings
}

enum MappingOperand {
    Path,
    Method,
}

fn visit_mapping_fields<'a>(arguments: &'a str, endpoint: Option<&EndpointRecipe>, mut visit: impl FnMut(MappingOperand, &'a str)) {
    let arguments = arguments.trim();
    let Some(body) = arguments
        .strip_prefix('{')
        .and_then(|body| body.strip_suffix('}'))
    else {
        return;
    };
    let operands = written_route_operands();
    let paths = endpoint.map_or(operands.path.as_slice(), |recipe| recipe.path_members.as_slice());
    for part in split_top_level_borrowed(body, ',') {
        let Some((key, value)) = part.trim().split_once(':') else { continue };
        let key = key.trim();
        let operand = if paths.binary_search_by(|name| name.as_str().cmp(key)).is_ok() {
            MappingOperand::Path
        } else if key == operands.method {
            MappingOperand::Method
        } else {
            continue;
        };
        visit(operand, unquote(value.trim()));
    }
}

fn mapping_literal(arguments: &str) -> Option<&str> {
    let arguments = arguments.trim();
    arguments
        .starts_with(['"', '\''])
        .then(|| unquote(arguments))
}

fn parse_request_mappings(arguments: &str) -> Vec<RequestMappingMapping> {
    if let Some(mappings) = route_operands::java_mappings(arguments, None, None) {
        return mappings;
    }
    let mut path = route_operands::accepts_shorthand(&written_route_operands().path)
        .then(|| mapping_literal(arguments))
        .flatten();
    let mut method = None;
    visit_mapping_fields(arguments, None, |operand, value| match operand {
        MappingOperand::Path => path = Some(value),
        MappingOperand::Method => method = Some(value),
    });
    path.map(|path| RequestMappingMapping {
        method: method.map(str::to_owned),
        path: path.to_owned(),
    })
        .into_iter()
        .collect()
}

fn visit_method_annotations<'a>(
    body: &'a str,
    mut visit: impl FnMut(&'a str, JvmRoleRecipe, Option<&'static EndpointRecipe>, &'a str),
) {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| {
        counts.spring_method_scan_calls += 1;
        counts.spring_method_scan_bytes += body.len();
    });
    let bytes = body.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while let Some(name) = next_written_annotation(body, &mut i) {
        let (recipe, endpoint) = classify_annotation(name);
        if recipe.projects_bean() || matches!(recipe.role, AnnotationKind::Verb(_) | AnnotationKind::RequestMapping) {
            // Extract annotation arguments
            let mut arg = "";
            if i < len && bytes[i] == b'(' {
                if let Some((consumed, arg_str)) = borrow_call_expression(body, i) {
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
                        let method_name = body[j..name_end].trim();
                        if !method_name.is_empty() {
                            visit(method_name, recipe, endpoint, arg);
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
}

// F-ANG-09: `consume_call_expression` now comes from the shared
// layer-agnostic `meta_util` primitive set (Round-8 structural audit).
// It returns `None` if the call expression is unterminated (was
// returning `i-open_paren` and slicing to end of text — silent EOF
// behaviour).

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

pub(crate) fn written_class_head(raw: &str) -> Option<(&str, Option<&str>)> {
    let mut annotation_head = None;
    for (keyword, delimiter) in [("class ", '<'), ("interface ", '<'), ("record ", '(')] {
        let Some((head, after)) = raw.split_once(keyword) else {
            continue;
        };
        let head = *annotation_head.get_or_insert(head);
        let trimmed = after.trim_start();
        let end = trimmed
            .find(|c: char| c.is_whitespace() || c == delimiter || c == '{' || c == ',')
            .unwrap_or(trimmed.len());
        let name = &trimmed[..end];
        if !name.is_empty() {
            return Some((head, Some(name)));
        }
    }
    annotation_head.or_else(|| raw.split_once('{').map(|(head, _)| head))
        .map(|head| (head, None))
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
