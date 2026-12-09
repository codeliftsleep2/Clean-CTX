//! Bounded Angular selector patterns over written element facts.
use super::{SourceSpan, attribute_parts, is_reference_name, simple_attribute_name};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ElementFacts {
    attributes: BTreeMap<String, Attribute>,
    classes: BTreeSet<String>,
    unknown_classes: bool,
    pub(crate) bindings: Vec<WrittenBinding>,
    pub(crate) references: Vec<(String, SourceSpan)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WrittenBinding {
    pub(crate) name: String,
    pub(crate) input: bool,
    pub(crate) span: SourceSpan,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Attribute {
    span: SourceSpan,
    value: Option<String>,
    uncertain: bool,
}

impl ElementFacts {
    pub(crate) fn capture(tag: tree_sitter::Node<'_>, source: &str) -> Self {
        let mut facts = Self::default();
        let mut cursor = tag.walk();
        for node in tag
            .named_children(&mut cursor)
            .filter(|node| node.kind() == "attribute")
        {
            let Some((written, value)) = attribute_parts(node, source) else {
                continue;
            };
            let span = SourceSpan {
                start_byte: node.start_byte(),
                end_byte: node.end_byte(),
            };
            if value.as_ref().is_none_or(String::is_empty)
                && let Some(name) = written
                    .strip_prefix('#')
                    .or_else(|| written.strip_prefix("ref-"))
                    .filter(|name| is_reference_name(name))
            {
                facts.references.push((name.to_owned(), span));
            }
            if let Some(name) = written
                .strip_prefix("[(")
                .and_then(|name| name.strip_suffix(")]"))
                .or_else(|| written.strip_prefix("bindon-"))
                .filter(|name| simple_attribute_name(name))
            {
                facts.bindings.push(WrittenBinding {
                    name: name.to_owned(),
                    input: true,
                    span,
                });
                facts.bindings.push(WrittenBinding {
                    name: format!("{name}Change"),
                    input: false,
                    span,
                });
            } else if let Some(name) =
                binding_name(&written).filter(|name| simple_attribute_name(name))
            {
                facts.bindings.push(WrittenBinding {
                    name: name.to_owned(),
                    input: true,
                    span,
                });
            } else if let Some(name) = written
                .strip_prefix('(')
                .and_then(|name| name.strip_suffix(')'))
                .or_else(|| written.strip_prefix("on-"))
                .filter(|name| simple_attribute_name(name))
            {
                facts.bindings.push(WrittenBinding {
                    name: name.to_owned(),
                    input: false,
                    span,
                });
            }
            let (name, bound) =
                binding_name(&written).map_or((written.as_str(), false), |name| (name, true));
            if !simple_attribute_name(name)
                || matches!(name, "ngNonBindable" | "ngProjectAs" | "i18n")
                || ["on-", "ref-", "let-", "i18n-"]
                    .iter()
                    .any(|prefix| name.starts_with(prefix))
            {
                continue;
            }
            let value = value.as_deref().unwrap_or_default();
            let interpolated = !bound && value.contains("{{");
            let static_value = (!bound && !interpolated && !value.contains('&'))
                .then(|| value.to_ascii_lowercase());
            let attribute = Attribute {
                span,
                value: static_value,
                uncertain: interpolated,
            };
            facts
                .attributes
                .entry(name.to_owned())
                .and_modify(|old| old.uncertain = true)
                .or_insert(attribute);
        }
        if let Some(class) = facts
            .attributes
            .iter()
            .find_map(|(name, value)| name.eq_ignore_ascii_case("class").then_some(value))
        {
            if let Some(value) = class.value.as_ref().filter(|_| !class.uncertain) {
                facts
                    .classes
                    .extend(value.split_whitespace().map(str::to_owned));
            } else {
                facts.unknown_classes = true;
            }
        }
        facts
    }

    pub(crate) fn anchors(&self, tag: &str) -> impl Iterator<Item = String> + '_ {
        ["*".to_owned(), tag.to_owned()]
            .into_iter()
            .chain(self.attributes.keys().map(|name| format!("[{name}]")))
            .chain(self.classes.iter().map(|name| format!(".{name}")))
    }

    pub(crate) fn unknown_classes(&self) -> bool {
        self.unknown_classes
    }
}

fn binding_name(name: &str) -> Option<&str> {
    name.strip_prefix("[(")
        .and_then(|name| name.strip_suffix(")]"))
        .or_else(|| {
            name.strip_prefix('[')
                .and_then(|name| name.strip_suffix(']'))
        })
        .or_else(|| {
            name.strip_prefix("bindon-")
                .or_else(|| name.strip_prefix("bind-"))
        })
}

pub(crate) struct Pattern(Vec<Branch>);

struct Branch {
    positive: Vec<Term>,
    negative: Vec<Vec<Term>>,
}

enum Term {
    Tag(String),
    Class(String),
    Attribute(String, Option<String>),
}

impl Term {
    fn anchor(&self) -> String {
        match self {
            Self::Tag(name) => name.clone(),
            Self::Class(name) => format!(".{name}"),
            Self::Attribute(name, _) => format!("[{name}]"),
        }
    }

    fn matches(&self, tag: &str, facts: &ElementFacts) -> Option<bool> {
        match self {
            Self::Tag(name) => Some(tag == name),
            Self::Class(name) if facts.classes.contains(name) => Some(true),
            Self::Class(_) => (!facts.unknown_classes).then_some(false),
            Self::Attribute(name, expected) => match facts.attributes.get(name) {
                None => Some(false),
                Some(attribute) if attribute.uncertain => None,
                Some(_) if expected.is_none() => Some(true),
                Some(attribute) => attribute
                    .value
                    .as_ref()
                    .map(|value| Some(value) == expected.as_ref()),
            },
        }
    }
}

impl Pattern {
    pub(crate) fn parse(mut selector: &str) -> Option<Self> {
        let mut branches = Vec::new();
        loop {
            selector = selector.trim_start();
            let positive = terms(&mut selector)?;
            let mut negative = Vec::new();
            while let Some(rest) = selector.strip_prefix(":not(") {
                selector = rest.trim_start();
                let excluded = terms(&mut selector)?;
                if excluded.is_empty() {
                    return None;
                }
                negative.push(excluded);
                selector = selector.trim_start().strip_prefix(')')?;
            }
            if positive.is_empty() && negative.is_empty() {
                return None;
            }
            branches.push(Branch { positive, negative });
            selector = selector.trim_start();
            if selector.is_empty() {
                return Some(Self(branches));
            }
            selector = selector.strip_prefix(',')?;
        }
    }

    pub(crate) fn anchors(&self) -> impl Iterator<Item = String> + '_ {
        self.0.iter().map(|branch| {
            branch
                .positive
                .first()
                .map_or_else(|| "*".to_owned(), Term::anchor)
        })
    }

    pub(crate) fn matches(&self, tag: &str, facts: &ElementFacts) -> Option<bool> {
        let mut uncertain = false;
        for branch in &self.0 {
            let positive = conjunction(&branch.positive, tag, facts);
            if positive == Some(false) {
                continue;
            }
            let exclusions = branch
                .negative
                .iter()
                .map(|terms| conjunction(terms, tag, facts));
            let mut branch_uncertain = positive.is_none();
            let mut excluded = false;
            for exclusion in exclusions {
                excluded |= exclusion == Some(true);
                branch_uncertain |= exclusion.is_none();
            }
            if !excluded && !branch_uncertain {
                return Some(true);
            }
            uncertain |= !excluded && branch_uncertain;
        }
        (!uncertain).then_some(false)
    }

    pub(crate) fn span(&self, facts: &ElementFacts, tag: SourceSpan) -> SourceSpan {
        if let [branch] = self.0.as_slice()
            && branch.negative.is_empty()
            && let [Term::Attribute(name, _)] = branch.positive.as_slice()
            && let Some(attribute) = facts.attributes.get(name)
        {
            return attribute.span;
        }
        tag
    }
}

fn conjunction(terms: &[Term], tag: &str, facts: &ElementFacts) -> Option<bool> {
    let mut uncertain = false;
    for term in terms {
        match term.matches(tag, facts) {
            Some(false) => return Some(false),
            Some(true) => {}
            None => uncertain = true,
        }
    }
    (!uncertain).then_some(true)
}

fn terms(selector: &mut &str) -> Option<Vec<Term>> {
    let mut result = Vec::new();
    if selector
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphabetic)
    {
        result.push(Term::Tag(identifier(selector)?.to_owned()));
    }
    loop {
        if let Some(rest) = selector.strip_prefix('.') {
            *selector = rest;
            result.push(Term::Class(word(selector)?.to_ascii_lowercase()));
        } else if let Some(rest) = selector.strip_prefix('[') {
            *selector = rest.trim_start();
            let name = identifier(selector)?.to_owned();
            *selector = selector.trim_start();
            let value = if let Some(rest) = selector.strip_prefix('=') {
                *selector = rest.trim_start();
                Some(attribute_value(selector)?.to_ascii_lowercase())
            } else {
                None
            };
            *selector = selector.trim_start().strip_prefix(']')?;
            result.push(Term::Attribute(name, value));
        } else {
            break;
        }
    }
    Some(result)
}

fn identifier<'a>(selector: &mut &'a str) -> Option<&'a str> {
    let name = word(selector)?;
    simple_attribute_name(name).then_some(name)
}

fn word<'a>(selector: &mut &'a str) -> Option<&'a str> {
    let length = selector
        .bytes()
        .take_while(|&byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        .count();
    let name = &selector[..length];
    *selector = &selector[length..];
    (!name.is_empty()).then_some(name)
}

fn attribute_value<'a>(selector: &mut &'a str) -> Option<&'a str> {
    if let Some(quote @ ('\'' | '"')) = selector.chars().next() {
        let content = &selector[1..];
        let end = content.find(quote)?;
        let value = &content[..end];
        if value.is_empty() || value.contains('\\') || !value.is_ascii() {
            return None;
        }
        *selector = &content[end + 1..];
        Some(value)
    } else {
        word(selector)
    }
}
