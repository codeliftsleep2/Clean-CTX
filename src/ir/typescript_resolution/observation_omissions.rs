//! Predicate relevance for omitted written shapes in the current source snapshot.
use super::{key, reference};
use tree_sitter::Node;

#[derive(Clone, Copy)]
pub(crate) enum Predicate<'a> {
    RouteLiteral(&'a str),
    WrittenReference(&'a str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Relevance {
    Irrelevant,
    Potential,
    Direct,
}

#[derive(Default)]
struct Evidence {
    matching_path: bool,
    literal_path: bool,
    unknown_path: bool,
    unknown_fields: bool,
    written_mapping: bool,
    matching_reference: bool,
    unknown_reference: bool,
}

impl Predicate<'_> {
    pub(super) fn container(self, object: Node<'_>, source: &str) -> Relevance {
        let mut evidence = Evidence::default();
        let mut cursor = object.walk();
        for member in object.named_children(&mut cursor) {
            let name = match member.kind() {
                "comment" => continue,
                "pair" => member
                    .child_by_field_name("key")
                    .and_then(|n| key(n, source)),
                "method_definition" => member
                    .child_by_field_name("name")
                    .and_then(|n| key(n, source)),
                "shorthand_property_identifier" => member
                    .utf8_text(source.as_bytes())
                    .ok()
                    .filter(|name| !name.contains('\\'))
                    .map(str::to_owned),
                _ => None,
            };
            let value = member.child_by_field_name("value");
            match name.as_deref() {
                Some("path") => {
                    let literal = value
                        .filter(|node| node.kind() == "string")
                        .and_then(|node| key(node, source));
                    evidence.literal_path |= literal.is_some();
                    evidence.unknown_path |= literal.is_none();
                    if let Self::RouteLiteral(selector) = self {
                        evidence.matching_path |= literal.as_deref() == Some(selector);
                    }
                }
                Some("resolve") => self.resolve(value, source, &mut evidence),
                Some(_) => {}
                None => evidence.unknown_fields = true,
            }
        }
        self.classify(&evidence)
    }

    pub(super) fn route_mapping(self, path: &str, mapping: Node<'_>, source: &str) -> Relevance {
        if let Self::RouteLiteral(selector) = self {
            return if path == selector {
                Relevance::Direct
            } else {
                Relevance::Irrelevant
            };
        }
        let mut evidence = Evidence {
            literal_path: true,
            ..Evidence::default()
        };
        self.resolve(Some(mapping), source, &mut evidence);
        self.classify(&evidence)
    }

    pub(super) fn duplicate_mapping(
        self,
        path: &str,
        mappings: &[Node<'_>],
        source: &str,
    ) -> Relevance {
        let mut evidence = Evidence {
            literal_path: true,
            matching_path: matches!(self, Self::RouteLiteral(selector) if path == selector),
            ..Evidence::default()
        };
        for &member in mappings {
            self.mapping_member(member, source, &mut evidence);
        }
        self.classify(&evidence)
    }

    fn resolve(self, value: Option<Node<'_>>, source: &str, evidence: &mut Evidence) {
        if let Some(mapping) = value.filter(|node| node.kind() == "object") {
            let mut cursor = mapping.walk();
            for member in mapping.named_children(&mut cursor) {
                if member.kind() != "comment" {
                    self.mapping_member(member, source, evidence);
                }
            }
        } else {
            evidence.written_mapping = true;
            evidence.unknown_reference = true;
        }
    }

    fn mapping_member(self, member: Node<'_>, source: &str, evidence: &mut Evidence) {
        evidence.written_mapping = true;
        if let Self::WrittenReference(selector) = self {
            match member
                .child_by_field_name("value")
                .filter(|node| reference(*node))
            {
                Some(value) => {
                    evidence.matching_reference |=
                        value.utf8_text(source.as_bytes()) == Ok(selector);
                }
                None => evidence.unknown_reference = true,
            }
        }
    }

    fn classify(self, evidence: &Evidence) -> Relevance {
        // Unknown member keys can supply or compete with either route field.
        // An explicit match describes local syntax even when competitors exist.
        let (direct, possible) = match self {
            Self::RouteLiteral(_) => (
                evidence.matching_path && evidence.written_mapping,
                (evidence.matching_path || evidence.unknown_path || evidence.unknown_fields)
                    && (evidence.written_mapping || evidence.unknown_fields),
            ),
            Self::WrittenReference(_) => (
                evidence.literal_path && evidence.matching_reference,
                (evidence.literal_path || evidence.unknown_path || evidence.unknown_fields)
                    && (evidence.matching_reference
                        || evidence.unknown_reference
                        || evidence.unknown_fields),
            ),
        };
        if direct {
            Relevance::Direct
        } else if possible {
            Relevance::Potential
        } else {
            Relevance::Irrelevant
        }
    }
}
