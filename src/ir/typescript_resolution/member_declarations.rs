//! Source-owned direct field initializers; no framework roles or lexical bindings.
use super::{DeclarationId, Resolver, TypeScriptAuthority};
use crate::ir::invocation_evidence::SourceSpan;
use std::collections::{BTreeMap, BTreeSet};
use std::collections::HashMap;
use std::path::Path;
use tree_sitter::Node;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct MemberDeclaration {
    pub owner: DeclarationId,
    pub member: DeclarationId,
    pub initializer: (usize, usize),
    pub unique: bool,
}

pub(super) fn capture(
    resolver: &mut Resolver,
    file: &Path,
    source: &str,
    declarations: &[DeclarationId],
    retain_decorated_fields: bool,
) -> (Vec<MemberDeclaration>, Vec<DeclarationId>) {
    let Some(tree) = resolver.source_tree(file) else {
        return (Vec::new(), Vec::new());
    };
    let mut result = Vec::new();
    let mut decorated = Vec::new();
    for owner in declarations.iter().filter(|id| {
        matches!(
            id.kind.as_str(),
            "class_declaration" | "abstract_class_declaration"
        )
    }) {
        let Some(class) = tree
            .root_node()
            .named_descendant_for_byte_range(owner.start, owner.end)
            .filter(|node| node.start_byte() == owner.start && node.end_byte() == owner.end)
        else {
            continue;
        };
        let Some(body) = class.child_by_field_name("body") else {
            continue;
        };
        let start = result.len();
        let mut names = HashMap::<&str, usize>::new();
        let mut cursor = body.walk();
        for field in body.named_children(&mut cursor) {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|work| work.typescript_member_name_visits += 1);
            let Some(name) = field.child_by_field_name("name") else { continue };
            let Ok(spelling) = name.utf8_text(source.as_bytes()) else { continue };
            *names.entry(spelling).or_default() += 1;
            if field.kind() != "public_field_definition" {
                continue;
            }
            if name.kind() != "property_identifier" {
                continue;
            }
            let mut cursor = field.walk();
            if retain_decorated_fields
                && field
                    .named_children(&mut cursor)
                    .any(|node| node.kind() == "decorator")
            {
                decorated.push(field_identity(owner, field, spelling));
            }
            let Some(value) = field
                .child_by_field_name("value")
                .filter(|value| value.kind() == "call_expression")
            else {
                continue;
            };
            result.push(MemberDeclaration {
                owner: owner.clone(),
                member: field_identity(owner, field, spelling),
                initializer: (value.start_byte(), value.end_byte()),
                unique: false,
            });
        }
        for evidence in &mut result[start..] {
            evidence.unique = names.get(evidence.member.name.as_str()) == Some(&1);
        }
    }
    (result, decorated)
}

pub(crate) fn field_identity(owner: &DeclarationId, field: Node<'_>, name: &str) -> DeclarationId {
    DeclarationId {
        source: owner.source.clone(),
        source_hash: owner.source_hash.clone(),
        start: field.start_byte(),
        end: field.end_byte(),
        name: name.to_owned(),
        kind: field.kind().to_owned(),
    }
}

impl TypeScriptAuthority {
    pub(crate) fn member_at(
        &self,
        field: SourceSpan,
        initializer: SourceSpan,
    ) -> Option<&MemberDeclaration> {
        let matches = self.member_declarations.iter().filter(|evidence| {
            evidence.member.start == field.start_byte()
                && evidence.member.end == field.end_byte()
                && evidence.initializer == (initializer.start_byte(), initializer.end_byte())
        });
        let evidence = crate::semantic_intelligence::select_unique(matches).ok()?;
        if self.member_declarations.iter().filter(|other| {
            other.owner == evidence.owner && other.member.name == evidence.member.name
        }).count() != 1
            || !self.declarations.contains(&evidence.owner)
            || !self.declarations.contains(&evidence.member)
        {
            return None;
        }
        self.valid_member(evidence).then_some(evidence)
    }

    fn valid_member(&self, evidence: &MemberDeclaration) -> bool {
        evidence.unique
            && evidence.owner.source == self.source
            && evidence.member.source == self.source
            && evidence.owner.source_hash == self.source_hash
            && evidence.member.source_hash == self.source_hash
            && evidence.owner.start <= evidence.member.start
            && evidence.member.start < evidence.member.end
            && evidence.member.end <= evidence.owner.end
            && evidence.member.start <= evidence.initializer.0
            && evidence.initializer.0 < evidence.initializer.1
            && evidence.initializer.1 <= evidence.member.end
    }
}

type MemberSite = ((usize, usize), (usize, usize));

/// Lookup built from one borrowed authority generation for a batch of member demands.
pub(crate) struct MemberLookup<'a> {
    sites: HashMap<MemberSite, Option<&'a MemberDeclaration>>,
}

impl<'a> MemberLookup<'a> {
    pub(crate) fn new(authority: &'a TypeScriptAuthority) -> Self {
        let mut names = BTreeMap::new();
        let mut sites = HashMap::new();
        for evidence in &authority.member_declarations {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|work| work.typescript_member_lookup_visits += 1);
            *names.entry((&evidence.owner, evidence.member.name.as_str())).or_insert(0usize) += 1;
            sites.entry(((evidence.member.start, evidence.member.end), evidence.initializer))
                .and_modify(|site| *site = None).or_insert(Some(evidence));
        }
        let declarations: BTreeSet<_> = authority.declarations.iter().collect();
        for site in sites.values_mut() {
            if site.is_some_and(|evidence| {
                !authority.valid_member(evidence)
                    || names.get(&(&evidence.owner, evidence.member.name.as_str())) != Some(&1)
                    || !declarations.contains(&evidence.owner)
                    || !declarations.contains(&evidence.member)
            }) {
                *site = None;
            }
        }
        Self { sites }
    }

    pub(crate) fn get(&self, field: SourceSpan, initializer: SourceSpan) -> Option<&'a MemberDeclaration> {
        self.sites.get(&((field.start_byte(), field.end_byte()),
            (initializer.start_byte(), initializer.end_byte()))).copied().flatten()
    }
}
