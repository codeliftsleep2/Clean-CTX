//! Request-local links from written view queries to exact template references.

use crate::angular_meta::{
    class_role_authority as roles,
    decorators::ClassKind,
    template_occurrences::{SourceSpan, is_reference_name, reference_declarations},
    template_ownership::resolve_template_path,
};
use crate::dictionary::path::canonical_identity_key;
use crate::ir::typescript_resolution::{
    TypeScriptAuthority, declaration_facets::ExpressionValue, string_value::decode,
};
use crate::layers::meta::semantic::{EntityRef, SemanticRelation};
use crate::workspace::{index::WorkspaceIndex, scope::WorkspaceScope};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tree_sitter::Node;

struct Snapshot {
    template: String,
    file: String,
    source_hash: String,
    offset: usize,
    references: BTreeMap<String, Vec<SourceSpan>>,
}

pub(super) fn refine(
    index: &WorkspaceIndex,
    authority: &TypeScriptAuthority,
    (source, root): (&str, Node<'_>),
    (owner, scope): (&EntityRef, Option<&WorkspaceScope>),
    edges: &mut [Value],
) {
    let mut snapshots = BTreeMap::new();
    for edge in edges {
        if edge["relation"] != "HasViewQuery"
            || edge["evidence"]["locator"]["kind"] != "template_reference_name"
        {
            continue;
        }
        let evidence = &mut edge["evidence"];
        let name = evidence["locator"]["name"].as_str().unwrap_or_default();
        let span = evidence
            .pointer("/inheritance/owner/span")
            .unwrap_or(&evidence["owner_span"]);
        let owner_span = span["start_byte"].as_u64().zip(span["end_byte"].as_u64());
        let result = if !is_reference_name(name) {
            unresolved("unsupported_locator")
        } else if let Some(owner_span) = owner_span {
            match snapshots.entry(owner_span).or_insert_with(|| {
                snapshot(index, authority, (source, root), (owner, scope), owner_span)
            }) {
                Ok(snapshot) => snapshot.resolve(name),
                Err(reason) => unresolved(reason),
            }
        } else {
            unresolved("template_ownership_unresolved")
        };
        evidence["template_reference"] = result;
    }
}

impl Snapshot {
    fn resolve(&self, name: &str) -> Value {
        match self.references.get(name).map(Vec::as_slice) {
            Some([span]) => json!({
                "state": "established",
                "template": self.template,
                "file": self.file,
                "source_hash": self.source_hash,
                "span": {
                    "start_byte": self.offset + span.start_byte,
                    "end_byte": self.offset + span.end_byte,
                },
            }),
            Some(_) => unresolved("competing_references"),
            None => unresolved("reference_not_observed"),
        }
    }
}

fn unresolved(reason: &str) -> Value {
    json!({"state": "unresolved", "reason": reason})
}

fn snapshot(
    index: &WorkspaceIndex,
    authority: &TypeScriptAuthority,
    (source, root): (&str, Node<'_>),
    (owner, scope): (&EntityRef, Option<&WorkspaceScope>),
    owner_span: (u64, u64),
) -> Result<Snapshot, &'static str> {
    const OWNERSHIP: &str = "template_ownership_unresolved";
    const UNAVAILABLE: &str = "template_unavailable";
    let mut links = index
        .forward_edges_by_identity("angular", "Component", &owner.name)
        .into_iter()
        .filter(|edge| {
            edge.relation == SemanticRelation::HasTemplate && edge.subject.file == owner.file
        });
    let link = links
        .next()
        .filter(|_| links.next().is_none())
        .ok_or(OWNERSHIP)?;
    let template = &link.object.name;
    let mut owners = authority.declaration_facets.iter().filter(|facet| {
        facet.declaration.name == owner.name
            && facet.declaration.source == authority.source
            && roles::declaration_role(authority, &facet.declaration) == Some(ClassKind::Component)
    });
    let facet = owners
        .next()
        .filter(|_| owners.next().is_none())
        .ok_or(OWNERSHIP)?;
    if (facet.declaration.start as u64, facet.declaration.end as u64) != owner_span {
        return Err(OWNERSHIP);
    }
    let mut decorators = facet.decorators.iter().filter(|decorator| {
        matches!(&decorator.callee.value, ExpressionValue::Reference(callee)
            if roles::decorator_role(authority, callee) == Some(ClassKind::Component))
    });
    let decorator = decorators
        .next()
        .filter(|_| decorators.next().is_none())
        .ok_or(OWNERSHIP)?;
    let [argument] = decorator.arguments.as_slice() else {
        return Err(OWNERSHIP);
    };
    let object = root
        .named_descendant_for_byte_range(argument.start, argument.end)
        .ok_or(OWNERSHIP)?;
    let (external, literal) = template_literal(object, source).ok_or(OWNERSHIP)?;
    let raw = literal
        .utf8_text(source.as_bytes())
        .map_err(|_| UNAVAILABLE)?;
    let (file, source_hash, offset, references) = if external {
        let written = decode(raw).ok_or(UNAVAILABLE)?;
        let path = resolve_template_path(&authority.source, &written).ok_or(OWNERSHIP)?;
        if canonical_identity_key(&path.to_string_lossy()) != *template {
            return Err(OWNERSHIP);
        }
        let physical = path.canonicalize().map_err(|_| UNAVAILABLE)?;
        let file = canonical_identity_key(&physical.to_string_lossy());
        if !scope.is_some_and(|scope| scope.admits(&file)) {
            return Err(UNAVAILABLE);
        }
        let html = std::fs::read_to_string(physical).map_err(|_| UNAVAILABLE)?;
        let hash = crate::cache::content_hash(html.as_bytes());
        (file, hash, 0, reference_declarations(&html))
    } else {
        let file = owner.file.clone().ok_or(OWNERSHIP)?;
        let canonical = canonical_identity_key(&authority.source.to_string_lossy());
        if *template != format!("inline:{canonical}#component={}", owner.name) {
            return Err(OWNERSHIP);
        }
        let html = literal_contents(raw).ok_or(UNAVAILABLE)?;
        (
            file,
            authority.source_hash.clone(),
            literal.start_byte() + 1,
            reference_declarations(html),
        )
    };
    Ok(Snapshot {
        template: template.clone(),
        file,
        source_hash,
        offset,
        references: references.ok_or(UNAVAILABLE)?,
    })
}

fn template_literal<'tree>(object: Node<'tree>, source: &str) -> Option<(bool, Node<'tree>)> {
    if object.kind() != "object" {
        return None;
    }
    let mut result = None;
    let mut cursor = object.walk();
    for member in object.named_children(&mut cursor) {
        if member.kind() == "comment" {
            continue;
        }
        let key = if member.kind() == "shorthand_property_identifier" {
            member
        } else {
            member.child_by_field_name("key")?
        };
        let written = key.utf8_text(source.as_bytes()).ok()?;
        let name = match key.kind() {
            "property_identifier" | "shorthand_property_identifier" if !written.contains('\\') => {
                written.to_owned()
            }
            "string" => decode(written)?,
            _ => return None,
        };
        if matches!(name.as_str(), "template" | "templateUrl") {
            let value = member.child_by_field_name("value")?;
            if result.is_some() || !matches!(value.kind(), "string" | "template_string") {
                return None;
            }
            result = Some((name == "templateUrl", value));
        }
    }
    result
}

fn literal_contents(raw: &str) -> Option<&str> {
    let delimiter = *raw.as_bytes().first()?;
    let contents = raw.get(1..raw.len().checked_sub(1)?)?;
    (matches!(delimiter, b'\'' | b'"' | b'`')
        && raw.as_bytes().last() == Some(&delimiter)
        && !contents.contains('\\')
        && (delimiter != b'`' || !contents.contains("${")))
    .then_some(contents)
}
