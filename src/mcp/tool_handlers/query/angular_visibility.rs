//! Request-local bridge from admitted composition to template selector evidence.
use super::angular_templates::SelectorMatch;
use crate::angular_meta::{
    decorators::ClassKind,
    module_metadata::visibility::{Visibility, standalone_owner},
    template_occurrences::{SelectorOccurrence, patterns::Pattern},
};
use crate::ir::typescript_resolution::{
    DeclarationId, TypeScriptAuthority, declaration_facets::ExpressionValue, string_value::decode,
};
use crate::layers::meta::{
    canonical_endpoint::{CanonicalDeclaration, CanonicalEndpoint},
    semantic::{EntityRef, SemanticRelation},
};
use crate::workspace::{index::WorkspaceIndex, scope::WorkspaceScope};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Default)]
pub(super) struct Selectors {
    complete: bool,
    by_selector: BTreeMap<String, Vec<EntityRef>>,
    patterns: BTreeMap<String, Pattern>,
    anchors: BTreeMap<String, BTreeSet<String>>,
    class_patterns: BTreeSet<String>,
    pipe_names: BTreeMap<String, Vec<EntityRef>>,
    pub(super) pipes_complete: bool,
    pub(super) owner: Option<CanonicalDeclaration>,
}

impl Selectors {
    pub(super) fn pipes(&self, name: &str) -> &[EntityRef] {
        self.pipe_names.get(name).map_or(&[], Vec::as_slice)
    }
    pub(super) fn complete(&self) -> bool {
        self.complete
    }

    pub(super) fn matches<'a>(&'a self, element: &'a SelectorOccurrence) -> Vec<SelectorMatch<'a>> {
        let tag = element.written_selector.as_str();
        let mut matched = Vec::new();
        if let Some(facts) = &element.element {
            let mut candidates = BTreeSet::<&String>::new();
            for anchor in facts.anchors(tag) {
                if let Some(bucket) = self.anchors.get(&anchor) {
                    candidates.extend(bucket.iter());
                }
            }
            if facts.unknown_classes() {
                candidates.extend(self.class_patterns.iter());
            }
            for selector in candidates {
                let pattern = &self.patterns[selector];
                let state = pattern.matches(tag, facts);
                if state != Some(false) {
                    matched.push(SelectorMatch {
                        selector,
                        span: pattern.span(facts, element.span),
                        candidates: &self.by_selector[selector],
                        uncertain: state.is_none(),
                    });
                }
            }
        }
        if tag.contains('-') && !matched.iter().any(|entry| entry.selector == tag) {
            matched.push(SelectorMatch {
                selector: tag,
                span: element.span,
                candidates: &[],
                uncertain: element.element.is_none(),
            });
        }
        matched.sort_by_key(|entry| (entry.span.start_byte, entry.selector != tag, entry.selector));
        matched
    }
}

type SourceSnapshots = HashMap<std::path::PathBuf, Option<(String, String)>>;

#[derive(Default)]
pub(super) struct Evidence<'a> {
    snapshots: SourceSnapshots,
    authorities: HashMap<String, Option<&'a TypeScriptAuthority>>,
}

impl<'a> Evidence<'a> {
    fn authority(
        &mut self,
        index: &'a WorkspaceIndex,
        file: &str,
    ) -> Option<&'a TypeScriptAuthority> {
        *self
            .authorities
            .entry(file.to_owned())
            .or_insert_with(|| index.retained_typescript_authority(file))
    }
}

pub(super) fn for_owner<'a>(
    index: &'a WorkspaceIndex,
    owner: &EntityRef,
    scope: Option<&WorkspaceScope>,
    inline_source_hash: Option<&str>,
    evidence: &mut Evidence<'a>,
) -> Option<Selectors> {
    let file = owner.file.as_deref()?;
    let authority = evidence.authority(index, file)?;
    let mut owners = authority.declarations.iter().filter(|id| {
        id.source == authority.source && id.name == owner.name && id.kind == "class_declaration"
    });
    let id = owners.next()?;
    if owners.next().is_some()
        || inline_source_hash.is_some_and(|hash| hash != id.source_hash)
        || crate::angular_meta::class_role_authority::declaration_role(authority, id)
            != Some(ClassKind::Component)
    {
        return None;
    }
    let standalone = standalone_owner(authority, id)?;
    let admits = |id: &DeclarationId| {
        scope.is_none_or(|scope| id.source.to_str().is_some_and(|file| scope.admits(file)))
    };
    let (composition_authority, composition_owner) = if standalone {
        (authority, id)
    } else {
        let canonical = CanonicalDeclaration::from(id);
        let mut declaring = index.reverse_edges_by_identity("angular", "Component", &owner.name)
            .into_iter().filter(|edge| edge.relation == SemanticRelation::DeclaresInModule &&
                matches!(&edge.object.canonical, Some(CanonicalEndpoint::Declaration { declaration, .. }) if *declaration == canonical));
        let edge = declaring.next()?;
        if declaring.next().is_some() {
            return None;
        }
        let module_file = edge.subject.file.as_deref()?;
        if scope.is_some_and(|scope| !scope.admits(module_file)) {
            return None;
        }
        let authority = evidence.authority(index, module_file)?;
        let Some(CanonicalEndpoint::Declaration { declaration, .. }) = &edge.subject.canonical
        else {
            return None;
        };
        let module = authority
            .declaration_facets
            .iter()
            .map(|facet| &facet.declaration)
            .find(|id| CanonicalDeclaration::from(*id) == *declaration)?;
        (authority, module)
    };
    let metadata_current =
        |id: &DeclarationId,
         metadata: &crate::ir::typescript_resolution::declaration_facets::ExpressionFacet| {
            // Escaped property spellings and indirect metadata objects have no
            // complete field-absence proof in the retained field filter.
            matches!(metadata.value, ExpressionValue::Object(_))
                && argument(id, metadata, &mut evidence.snapshots)
                    .is_some_and(|source| !source.contains('\\'))
        };
    let visible = Visibility::derive(
        composition_authority,
        composition_owner,
        !standalone,
        admits,
        metadata_current,
    );
    if !visible.declarations.contains(id) {
        return None;
    }
    let mut result = Selectors {
        complete: visible.complete,
        pipes_complete: visible.complete,
        owner: Some(id.into()),
        ..Default::default()
    };
    for id in &visible.declarations {
        let Some((kind, metadata)) = visible.metadata(id) else {
            result.complete = false;
            result.pipes_complete = false;
            continue;
        };
        let kind = match kind {
            ClassKind::Component => "Component",
            ClassKind::Directive => "Directive",
            ClassKind::Pipe => "Pipe",
            _ => {
                result.complete = false;
                continue;
            }
        };
        let file = crate::dictionary::path::canonical_identity_key(id.source.to_str()?);
        if scope.is_some_and(|scope| !scope.admits(&file)) {
            if kind == "Pipe" {
                result.pipes_complete = false;
            } else {
                result.complete = false;
            }
            continue;
        }
        let mut target = EntityRef::new("angular", kind, &id.name);
        target.file = Some(file.clone());
        target.canonical = Some(CanonicalEndpoint::Declaration {
            declaration: id.into(),
            site: None,
        });
        if kind == "Pipe" {
            if let Some(name) = literal_metadata_name(id, metadata, &mut evidence.snapshots, "name")
                && has_current_written_name(
                    index,
                    evidence,
                    id,
                    &file,
                    &name,
                    ("Pipe", SemanticRelation::Defines),
                )
            {
                result.pipe_names.entry(name).or_default().push(target);
            } else {
                result.pipes_complete = false;
            }
            continue;
        }
        let Some(selector) =
            literal_metadata_name(id, metadata, &mut evidence.snapshots, "selector")
        else {
            result.complete = false;
            continue;
        };
        let Some(pattern) = Pattern::parse(&selector) else {
            result.complete = false;
            continue;
        };
        if kind == "Component"
            && !has_current_written_name(
                index,
                evidence,
                id,
                &file,
                &selector,
                ("Component", SemanticRelation::HasSelector),
            )
        {
            result.complete = false;
            continue;
        }
        if !result.patterns.contains_key(&selector) {
            for anchor in pattern.anchors() {
                if anchor.starts_with('.') {
                    result.class_patterns.insert(selector.clone());
                }
                result
                    .anchors
                    .entry(anchor)
                    .or_default()
                    .insert(selector.clone());
            }
            result.patterns.insert(selector.clone(), pattern);
        }
        result.by_selector.entry(selector).or_default().push(target);
    }
    Some(result)
}

fn has_current_written_name<'a>(
    index: &'a WorkspaceIndex,
    evidence: &mut Evidence<'a>,
    id: &DeclarationId,
    file: &str,
    written: &str,
    (kind, relation): (&str, SemanticRelation),
) -> bool {
    // The existing public HasSelector carrier is name/file based. Join it
    // only to the one physical declaration with that name in this snapshot.
    let Some(authority) = evidence.authority(index, file) else {
        return false;
    };
    let mut declarations = authority.declarations.iter().filter(|candidate| {
        candidate.source == id.source
            && candidate.name == id.name
            && matches!(
                candidate.kind.as_str(),
                "class_declaration" | "abstract_class_declaration"
            )
    });
    if declarations.next() != Some(id) || declarations.next().is_some() {
        return false;
    }
    let edges = index.forward_edges_by_identity("angular", kind, &id.name);
    let mut selectors = edges.into_iter().filter(|edge| {
        edge.relation == relation
            && edge.subject.file.as_deref() == Some(file)
            && (kind != "Pipe" || edge.object.entity_type == "PipeName")
    });
    selectors
        .next()
        .is_some_and(|edge| edge.object.name == written)
        && selectors.next().is_none()
}

fn literal_metadata_name(
    id: &DeclarationId,
    metadata: &crate::ir::typescript_resolution::declaration_facets::ExpressionFacet,
    snapshots: &mut SourceSnapshots,
    field: &str,
) -> Option<String> {
    // The admitted facet chooses the exact decorator argument. Read and hash the
    // same bytes used for the selector, including for cross-file declarations.
    if !matches!(metadata.value, ExpressionValue::Object(_)) {
        return None;
    }
    let argument = argument(id, metadata, snapshots)?;
    let wrapped = format!("({argument})");
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&crate::compression::language::safe_typescript_language()?)
        .ok()?;
    let tree = parser.parse(&wrapped, None)?;
    let root = tree.root_node();
    if root.has_error() {
        return None;
    }
    let object = root.named_child(0)?.named_child(0)?.named_child(0)?;
    if object.kind() != "object" {
        return None;
    }
    let mut found = None;
    let mut cursor = object.walk();
    for member in object.named_children(&mut cursor) {
        if member.kind() == "comment" {
            continue;
        }
        if member.kind() == "shorthand_property_identifier" {
            let name = member.utf8_text(wrapped.as_bytes()).ok()?;
            if name == field || name.contains('\\') {
                return None;
            }
            continue;
        }
        if member.kind() != "pair" {
            return None;
        }
        let key = member.child_by_field_name("key")?;
        let text = key.utf8_text(wrapped.as_bytes()).ok()?;
        let key = match key.kind() {
            "property_identifier" if !text.contains('\\') => text.to_owned(),
            "string" => decode(text)?,
            _ => return None,
        };
        if key != field {
            continue;
        }
        let value = member.child_by_field_name("value")?;
        if found.is_some() || value.kind() != "string" {
            return None;
        }
        found = decode(value.utf8_text(wrapped.as_bytes()).ok()?);
        found.as_ref()?;
    }
    found
}

fn argument<'a>(
    id: &DeclarationId,
    metadata: &crate::ir::typescript_resolution::declaration_facets::ExpressionFacet,
    snapshots: &'a mut SourceSnapshots,
) -> Option<&'a str> {
    let (source, hash) = snapshots
        .entry(id.source.clone())
        .or_insert_with(|| {
            let source = std::fs::read_to_string(&id.source).ok()?;
            let hash = crate::cache::content_hash(source.as_bytes());
            Some((source, hash))
        })
        .as_ref()?;
    if hash != &id.source_hash {
        return None;
    }
    source.get(metadata.start..metadata.end)
}
