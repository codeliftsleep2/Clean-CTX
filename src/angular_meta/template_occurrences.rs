//! Ordered Angular template selector occurrence authority.

#[cfg(feature = "angular")]
#[path = "template_selector_patterns.rs"]
pub(crate) mod patterns;
#[cfg(feature = "angular")]
#[path = "template_pipe_occurrences.rs"]
mod pipes;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub(crate) struct SourceSpan {
    pub(crate) start_byte: usize,
    pub(crate) end_byte: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub(crate) enum TemplateControlKind {
    #[cfg(feature = "angular")]
    If,
    #[cfg(feature = "angular")]
    ElseIf,
    #[cfg(feature = "angular")]
    Else,
    #[cfg(feature = "angular")]
    For,
    #[cfg(feature = "angular")]
    Empty,
    #[cfg(feature = "angular")]
    Switch,
    #[cfg(feature = "angular")]
    Case,
    #[cfg(feature = "angular")]
    Default,
    #[cfg(feature = "angular")]
    Defer,
    #[cfg(feature = "angular")]
    Placeholder,
    #[cfg(feature = "angular")]
    Loading,
    #[cfg(feature = "angular")]
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub(crate) enum TemplateControlSyntax {
    #[cfg(feature = "angular")]
    Legacy,
    #[cfg(feature = "angular")]
    Modern,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct TemplateControlFrame {
    pub(crate) kind: TemplateControlKind,
    pub(crate) syntax: TemplateControlSyntax,
    pub(crate) written_header: String,
    pub(crate) span: SourceSpan,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct SelectorOccurrence {
    pub(crate) written_selector: String,
    pub(crate) span: SourceSpan,
    pub(crate) control_ancestry: Vec<TemplateControlFrame>,
    #[serde(skip)]
    pub(crate) non_bindable: bool,
    #[cfg(feature = "angular")]
    #[serde(skip)]
    pub(crate) element: Option<patterns::ElementFacts>,
    #[cfg(feature = "angular")]
    #[serde(skip)]
    pub(crate) parent_element_start: Option<usize>,
}

#[cfg(feature = "angular")]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct PipeOccurrence {
    pub(crate) name: String,
    pub(crate) span: SourceSpan,
    pub(crate) control_ancestry: Vec<TemplateControlFrame>,
}

#[cfg(feature = "angular")]
pub(crate) fn reference_declarations(
    source: &str,
) -> Option<std::collections::BTreeMap<String, Vec<SourceSpan>>> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_html::LANGUAGE.into())
        .ok()?;
    let tree = parser
        .parse(source, None)
        .filter(|tree| !tree.root_node().has_error())?;
    let modern = modern_regions(source);
    let interpolations = interpolation_spans(source, tree.root_node());
    let mut references = std::collections::BTreeMap::<String, Vec<SourceSpan>>::new();
    let mut pending = vec![tree.root_node()];
    while let Some(node) = pending.pop() {
        let mut cursor = node.walk();
        // The host still declares references. Its non-bindable descendants
        // contain literal attributes that cannot compete with those references.
        if node.kind() == "element"
            && let Some(tag) = node.named_child(0).filter(|tag| tag.kind() == "start_tag")
            && is_non_bindable_tag(tag, source)
        {
            pending.push(tag);
            continue;
        }
        if node.kind() == "attribute"
            && node.parent().is_some_and(|tag| {
                matches!(tag.kind(), "start_tag" | "self_closing_tag")
                    && markup_position(tag.start_byte(), &modern, &interpolations)
            })
            && let Some(name) = node
                .named_children(&mut cursor)
                .find(|part| part.kind() == "attribute_name")
            && let Some(reference) = name
                .utf8_text(source.as_bytes())
                .ok()
                .and_then(|name| name.strip_prefix('#').or_else(|| name.strip_prefix("ref-")))
            && is_reference_name(reference)
        {
            references
                .entry(reference.to_owned())
                .or_default()
                .push(SourceSpan {
                    start_byte: name.start_byte(),
                    end_byte: name.end_byte(),
                });
        }
        pending.extend(node.named_children(&mut cursor));
    }
    for spans in references.values_mut() {
        spans.sort_by_key(|span| span.start_byte);
    }
    Some(references)
}

#[cfg(feature = "angular")]
fn is_non_bindable_tag(tag: tree_sitter::Node<'_>, source: &str) -> bool {
    let mut cursor = tag.walk();
    tag.named_children(&mut cursor)
        .filter(|node| node.kind() == "attribute")
        .filter_map(|attribute| attribute.named_child(0))
        .any(|name| {
            name.kind() == "attribute_name"
                && name.utf8_text(source.as_bytes()) == Ok("ngNonBindable")
        })
}

#[cfg(feature = "angular")]
pub(crate) fn is_reference_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$'))
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$'))
}

#[cfg(feature = "angular")]
#[derive(Clone)]
struct ModernRegion {
    frame: TemplateControlFrame,
    body_start: usize,
    body_end: usize,
}

#[cfg(feature = "angular")]
pub(crate) fn extract(source: &str) -> (Vec<SelectorOccurrence>, Vec<PipeOccurrence>) {
    let mut parser = tree_sitter::Parser::new();
    let language: tree_sitter::Language = tree_sitter_html::LANGUAGE.into();
    if parser.set_language(&language).is_err() {
        return Default::default();
    }
    let Some(tree) = parser.parse(source.as_bytes(), None) else {
        return Default::default();
    };
    let modern = modern_regions(source);
    let interpolations = interpolation_spans(source, tree.root_node());
    let mut occurrences = Vec::new();
    walk(
        tree.root_node(),
        source,
        (&modern, &interpolations),
        &mut Vec::new(),
        false,
        &mut occurrences,
    );
    occurrences.sort_by_key(|occurrence| occurrence.span.start_byte);
    let pipes = if tree.root_node().has_error() {
        Vec::new()
    } else {
        pipes::extract(source, tree.root_node(), &modern, &interpolations)
    };
    (occurrences, pipes)
}

#[cfg(feature = "angular")]
fn walk(
    node: tree_sitter::Node,
    source: &str,
    controls: (&[ModernRegion], &[SourceSpan]),
    legacy: &mut Vec<TemplateControlFrame>,
    non_bindable: bool,
    occurrences: &mut Vec<SelectorOccurrence>,
) {
    match node.kind() {
        "element" => walk_element(node, source, controls, legacy, non_bindable, occurrences),
        "self_closing_tag" => {
            capture_tag(node, source, controls, legacy, non_bindable, occurrences)
        }
        _ => {
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) {
                walk(child, source, controls, legacy, non_bindable, occurrences);
            }
        }
    }
}

#[cfg(feature = "angular")]
fn walk_element(
    node: tree_sitter::Node,
    source: &str,
    controls: (&[ModernRegion], &[SourceSpan]),
    legacy: &mut Vec<TemplateControlFrame>,
    non_bindable: bool,
    occurrences: &mut Vec<SelectorOccurrence>,
) {
    let mut cursor = node.walk();
    let children: Vec<_> = node.named_children(&mut cursor).collect();
    if let Some(tag) = children
        .iter()
        .copied()
        .find(|child| matches!(child.kind(), "start_tag" | "self_closing_tag"))
    {
        let added = push_legacy_frames(tag, node, source, legacy);
        capture_tag(tag, source, controls, legacy, non_bindable, occurrences);
        let descendants_non_bindable = non_bindable || is_non_bindable_tag(tag, source);
        for child in children {
            if !matches!(child.kind(), "start_tag" | "end_tag" | "self_closing_tag") {
                walk(
                    child,
                    source,
                    controls,
                    legacy,
                    descendants_non_bindable,
                    occurrences,
                );
            }
        }
        legacy.truncate(legacy.len().saturating_sub(added));
    }
}

#[cfg(feature = "angular")]
fn capture_tag(
    tag: tree_sitter::Node,
    source: &str,
    (modern, interpolations): (&[ModernRegion], &[SourceSpan]),
    legacy: &[TemplateControlFrame],
    non_bindable: bool,
    occurrences: &mut Vec<SelectorOccurrence>,
) {
    let Some(name) = tag_name(tag, source) else {
        return;
    };
    let span = SourceSpan {
        start_byte: tag.start_byte(),
        end_byte: tag.end_byte(),
    };
    let mut control_ancestry = legacy.to_vec();
    control_ancestry.extend(
        modern
            .iter()
            .filter(|region| {
                span.start_byte >= region.body_start && span.end_byte <= region.body_end
            })
            .map(|region| region.frame.clone()),
    );
    control_ancestry.sort_by(|left, right| {
        left.span
            .start_byte
            .cmp(&right.span.start_byte)
            .then_with(|| right.span.end_byte.cmp(&left.span.end_byte))
    });
    let element = (!matches!(name.as_str(), "ng-content" | "ng-template" | "ng-container")
        && markup_position(span.start_byte, modern, interpolations))
    .then(|| patterns::ElementFacts::capture(tag, source));
    let parent_element_start = tag.parent().and_then(|parent| {
        let parent = if parent.kind() == "element" && parent.named_child(0) == Some(tag) {
            parent.parent()?
        } else {
            parent
        };
        (parent.kind() == "element")
            .then_some(parent.named_child(0)?)
            .filter(|opening| opening.kind() == "start_tag")
            .map(|opening| opening.start_byte())
    });
    occurrences.push(SelectorOccurrence {
        written_selector: name,
        span,
        control_ancestry,
        non_bindable,
        element,
        parent_element_start,
    });
}

#[cfg(feature = "angular")]
fn markup_position(offset: usize, modern: &[ModernRegion], interpolations: &[SourceSpan]) -> bool {
    let interpolation = interpolations.partition_point(|range| range.end_byte <= offset);
    !interpolations
        .get(interpolation)
        .is_some_and(|range| range.start_byte < offset)
        && !modern
            .iter()
            .any(|region| (region.frame.span.start_byte..region.body_start).contains(&offset))
}

#[cfg(feature = "angular")]
pub(crate) fn simple_attribute_name(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

#[cfg(feature = "angular")]
fn interpolation_spans(source: &str, root: tree_sitter::Node<'_>) -> Vec<SourceSpan> {
    let mut spans = Vec::new();
    let mut cursor = 0;
    while let Some(relative) = source[cursor..].find("{{") {
        let start = cursor + relative;
        if root
            .named_descendant_for_byte_range(start, start + 2)
            .is_some_and(|node| {
                matches!(
                    node.kind(),
                    "comment" | "raw_text" | "attribute_value" | "quoted_attribute_value"
                )
            })
        {
            cursor = start + 2;
            continue;
        }
        cursor = matching_brace(source, start).map_or(source.len(), |end| end + 1);
        spans.push(SourceSpan {
            start_byte: start,
            end_byte: cursor,
        });
    }
    spans
}

#[cfg(feature = "angular")]
fn push_legacy_frames(
    tag: tree_sitter::Node,
    element: tree_sitter::Node,
    source: &str,
    legacy: &mut Vec<TemplateControlFrame>,
) -> usize {
    let before = legacy.len();
    let mut cursor = tag.walk();
    for attribute in tag
        .named_children(&mut cursor)
        .filter(|child| child.kind() == "attribute")
    {
        let Some((name, value)) = attribute_parts(attribute, source) else {
            continue;
        };
        let kind = match name.as_str() {
            "*ngIf" => Some(TemplateControlKind::If),
            "*ngFor" => Some(TemplateControlKind::For),
            "[ngSwitch]" => Some(TemplateControlKind::Switch),
            "*ngSwitchCase" => Some(TemplateControlKind::Case),
            "*ngSwitchDefault" => Some(TemplateControlKind::Default),
            _ => None,
        };
        if let Some(kind) = kind {
            legacy.push(TemplateControlFrame {
                kind,
                syntax: TemplateControlSyntax::Legacy,
                written_header: value
                    .map_or_else(|| name.clone(), |value| format!("{name}({value})")),
                span: SourceSpan {
                    start_byte: element.start_byte(),
                    end_byte: element.end_byte(),
                },
            });
        }
    }
    legacy.len() - before
}

#[cfg(feature = "angular")]
fn tag_name(node: tree_sitter::Node, source: &str) -> Option<String> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .find(|child| child.kind() == "tag_name")
        .and_then(|child| child.utf8_text(source.as_bytes()).ok())
        .map(str::to_string)
}

#[cfg(feature = "angular")]
pub(crate) fn attribute_parts(
    attribute: tree_sitter::Node,
    source: &str,
) -> Option<(String, Option<String>)> {
    let mut name = None;
    let mut value = None;
    let mut cursor = attribute.walk();
    for child in attribute.named_children(&mut cursor) {
        match child.kind() {
            "attribute_name" => {
                name = child.utf8_text(source.as_bytes()).ok().map(str::to_string);
            }
            "quoted_attribute_value" | "attribute_value" => {
                value = child
                    .utf8_text(source.as_bytes())
                    .ok()
                    .map(|raw| strip_quotes(raw.trim()).to_string());
            }
            _ => {}
        }
    }
    name.map(|name| (name, value))
}

#[cfg(feature = "angular")]
fn strip_quotes(raw: &str) -> &str {
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && matches!(bytes[0], b'"' | b'\'') && bytes.last() == Some(&bytes[0]) {
        &raw[1..raw.len() - 1]
    } else {
        raw
    }
}

#[cfg(feature = "angular")]
fn modern_regions(source: &str) -> Vec<ModernRegion> {
    let mut regions = Vec::new();
    let mut cursor = 0;
    while let Some(relative) = source[cursor..].find('@') {
        let start = cursor + relative;
        let Some((kind, token_len)) = modern_kind(&source[start..]) else {
            cursor = start + 1;
            continue;
        };
        if !control_boundary(source, start, token_len) {
            cursor = start + 1;
            continue;
        }
        let Some(open) = find_open_brace(source, start + token_len) else {
            cursor = start + token_len;
            continue;
        };
        let Some(close) = matching_brace(source, open) else {
            cursor = start + token_len;
            continue;
        };
        regions.push(ModernRegion {
            frame: TemplateControlFrame {
                kind,
                syntax: TemplateControlSyntax::Modern,
                written_header: collapse(&source[start..=open]),
                span: SourceSpan {
                    start_byte: start,
                    end_byte: close + 1,
                },
            },
            body_start: open + 1,
            body_end: close,
        });
        cursor = start + token_len;
    }
    regions
}

#[cfg(feature = "angular")]
fn modern_kind(text: &str) -> Option<(TemplateControlKind, usize)> {
    const TOKENS: &[(&str, TemplateControlKind)] = &[
        ("@else if", TemplateControlKind::ElseIf),
        ("@placeholder", TemplateControlKind::Placeholder),
        ("@loading", TemplateControlKind::Loading),
        ("@default", TemplateControlKind::Default),
        ("@switch", TemplateControlKind::Switch),
        ("@defer", TemplateControlKind::Defer),
        ("@empty", TemplateControlKind::Empty),
        ("@error", TemplateControlKind::Error),
        ("@case", TemplateControlKind::Case),
        ("@else", TemplateControlKind::Else),
        ("@for", TemplateControlKind::For),
        ("@if", TemplateControlKind::If),
    ];
    TOKENS
        .iter()
        .find_map(|(token, kind)| text.starts_with(token).then_some((*kind, token.len())))
}

#[cfg(feature = "angular")]
fn control_boundary(source: &str, start: usize, token_len: usize) -> bool {
    let bytes = source.as_bytes();
    let before = start == 0
        || (!bytes[start - 1].is_ascii_alphanumeric() && !matches!(bytes[start - 1], b'_' | b'$'));
    let after = start + token_len;
    before
        && (after >= bytes.len()
            || (!bytes[after].is_ascii_alphanumeric() && !matches!(bytes[after], b'_' | b'$')))
}
#[cfg(feature = "angular")]
fn find_open_brace(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut quote = None;
    let mut escaped = false;
    let mut parens = 0usize;
    for (index, byte) in bytes.iter().copied().enumerate().skip(start) {
        if escaped {
            escaped = false;
            continue;
        }
        if byte == b'\\' && quote.is_some() {
            escaped = true;
            continue;
        }
        if let Some(active) = quote {
            if byte == active {
                quote = None;
            }
            continue;
        }
        if matches!(byte, b'\'' | b'"') || byte == 96 {
            quote = Some(byte);
            continue;
        }
        match byte {
            b'(' => parens += 1,
            b')' => parens = parens.saturating_sub(1),
            b'{' if parens == 0 => return Some(index),
            b';' if parens == 0 => return None,
            _ => {}
        }
    }
    None
}

#[cfg(feature = "angular")]
fn matching_brace(source: &str, open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 0usize;
    let mut quote = None;
    let mut escaped = false;
    for (index, byte) in bytes.iter().copied().enumerate().skip(open) {
        if escaped {
            escaped = false;
            continue;
        }
        if byte == b'\\' && quote.is_some() {
            escaped = true;
            continue;
        }
        if let Some(active) = quote {
            if byte == active {
                quote = None;
            }
            continue;
        }
        if matches!(byte, b'\'' | b'"') || byte == 96 {
            quote = Some(byte);
            continue;
        }
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(feature = "angular")]
fn collapse(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}
