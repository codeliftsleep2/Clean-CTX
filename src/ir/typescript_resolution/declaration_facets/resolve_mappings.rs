//! Private additive immediate mapping joins. No framework role or public key contract.
use super::*;
use crate::ir::typescript_resolution::{TypeScriptAuthority, Witness};
type Span = (usize, usize);
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ResolveMapping {
    pub source: std::path::PathBuf,
    pub source_hash: String,
    pub owner: Span,
    pub field_pair: Span,
    pub field_key: Span,
    pub object: Span,
    pub pair: Span,
    pub key: Span,
    pub name: String,
    pub value: Span,
}
fn span(n: tree_sitter::Node<'_>) -> Span {
    (n.start_byte(), n.end_byte())
}
fn contains(a: Span, b: Span) -> bool {
    a.0 <= b.0 && b.0 < b.1 && b.1 <= a.1
}
fn named_key(n: tree_sitter::Node<'_>, source: &str) -> Option<String> {
    let raw = n.utf8_text(source.as_bytes()).ok()?;
    match n.kind() {
        "property_identifier" | "identifier" => Some(raw.to_owned()),
        "string" => super::super::string_value::decode(raw),
        _ => None,
    }
}
fn reference_syntax(n: tree_sitter::Node<'_>) -> bool {
    n.kind() == "identifier"
        || (n.kind() == "member_expression"
            && n.named_child_count() == 2
            && n.child_by_field_name("object")
                .is_some_and(|v| v.kind() == "identifier" || reference_syntax(v))
            && n.child_by_field_name("property")
                .is_some_and(|v| v.kind() == "property_identifier"))
}
impl Demand<'_> {
    fn key_occurrence(&mut self, n: tree_sitter::Node<'_>, file: &Path, source: &str) {
        self.occurrence(
            n,
            file,
            source,
            DemandedValue::Literal {
                kind: format!("mapping-key:{}", n.kind()),
                text: n
                    .utf8_text(source.as_bytes())
                    .unwrap_or_default()
                    .to_owned(),
            },
        );
    }
    fn pair_occurrence(
        &mut self,
        pair: tree_sitter::Node<'_>,
        key: tree_sitter::Node<'_>,
        value: tree_sitter::Node<'_>,
        file: &Path,
        source: &str,
    ) {
        self.key_occurrence(key, file, source);
        self.occurrence(
            pair,
            file,
            source,
            DemandedValue::Structure {
                kind: "explicit-mapping".into(),
                children: vec![
                    ("key".into(), key.start_byte(), key.end_byte()),
                    ("value".into(), value.start_byte(), value.end_byte()),
                ],
            },
        );
    }
    pub(super) fn resolve_object(
        &mut self,
        owner: tree_sitter::Node<'_>,
        field: tree_sitter::Node<'_>,
        object: tree_sitter::Node<'_>,
        file: &Path,
        source: &str,
    ) -> ExpressionFacet {
        let field_key = field.child_by_field_name("key").unwrap();
        self.pair_occurrence(field, field_key, object, file, source);
        let mut fields = Vec::new();
        let mut cursor = object.walk();
        for pair in object
            .named_children(&mut cursor)
            .filter(|n| n.kind() != "comment")
        {
            let nodes = pair
                .child_by_field_name("key")
                .zip(pair.child_by_field_name("value"));
            if pair.kind() == "pair"
                && let Some((key, value)) = nodes
                && let Some(name) = named_key(key, source)
                && reference_syntax(value)
                && !pair.has_error()
            {
                self.pair_occurrence(pair, key, value, file, source);
                let expression = self.expression(value, file, source);
                let source_hash = self.source_hashes.entry(file.to_path_buf())
                    .or_insert_with(|| crate::cache::content_hash(source.as_bytes())).clone();
                self.mappings.push(ResolveMapping {
                    source: file.to_path_buf(),
                    source_hash,
                    owner: span(owner),
                    field_pair: span(field),
                    field_key: span(field_key),
                    object: span(object),
                    pair: span(pair),
                    key: span(key),
                    name: name.clone(),
                    value: span(value),
                });
                fields.push((name, expression));
            } else if pair.kind() == "pair"
                && let Some((key, value)) = nodes
                && let Some(name) = named_key(key, source)
            {
                // Retain the ordinary key's refusal boundary so an unsupported
                // value cannot hide a competing spelling. Never evaluate contents.
                self.pair_occurrence(pair, key, value, file, source);
                fields.push((
                    name,
                    ExpressionFacet {
                        start: value.start_byte(),
                        end: value.end_byte(),
                        value: ExpressionValue::Unsupported(value.kind().into()),
                    },
                ));
            } else {
                // Preserve unsupported occurrence, without recursively acquiring its contents.
                fields.push((
                    String::new(),
                    ExpressionFacet {
                        start: pair.start_byte(),
                        end: pair.end_byte(),
                        value: ExpressionValue::Unsupported(pair.kind().into()),
                    },
                ));
            }
        }
        self.occurrence(
            object,
            file,
            source,
            DemandedValue::Structure {
                kind: "object".into(),
                children: fields
                    .iter()
                    .map(|(n, v)| (n.clone(), v.start, v.end))
                    .collect(),
            },
        );
        ExpressionFacet {
            start: object.start_byte(),
            end: object.end_byte(),
            value: ExpressionValue::Object(fields),
        }
    }
}
fn find<'a>(v: &'a ExpressionFacet, wanted: Span, out: &mut Vec<&'a ExpressionFacet>) {
    if (v.start, v.end) == wanted {
        out.push(v);
    }
    match &v.value {
        ExpressionValue::Array(vs) => {
            for v in vs {
                find(v, wanted, out);
            }
        }
        ExpressionValue::Object(fs) => {
            for (_, v) in fs {
                find(v, wanted, out);
            }
        }
        _ => {}
    }
}

impl ResolveMapping {
    fn demanded_spans(&self) -> [Span; 7] {
        [self.field_key, self.key, self.field_pair, self.pair, self.owner, self.object, self.value]
    }
}

impl TypeScriptAuthority {
    /// Exact replay of retained language joins; no source parsing or resolution fallback.
    pub(crate) fn resolve_mapping_at(
        &self,
        pair: Span,
    ) -> Option<(&ResolveMapping, &DeclarationId)> {
        #[cfg(all(test, feature = "angular", feature = "typescript"))]
        crate::angular_meta::route_resolvers::replay_metrics::mapping();
        let mut proofs = self
            .resolve_mappings
            .iter()
            .filter(|p| p.pair == pair && p.source == self.source);
        let p = proofs.next()?;
        if proofs.next().is_some()
            || p.source_hash != self.source_hash
            || !self.capture_current
            || self.disposition.is_some()
            || !self.witnesses.iter().all(Witness::current)
        {
            return None;
        }
        // An independently valid key, pair, value or field cannot be borrowed.
        if self.resolve_mappings.iter().filter(|q| {
            q.source == p.source && q.source_hash == p.source_hash
                && (q.key == p.key || q.value == p.value || q.pair == p.pair)
        }).count() != 1 {
            return None;
        }
        let operands = self.select_demanded_set(&p.source, &p.source_hash, p.demanded_spans()).ok()?;
        let mut owners = Vec::new();
        for f in self.declaration_facets.iter().filter(|f| {
            f.declaration.source == p.source && f.declaration.source_hash == p.source_hash
        }) {
            if let Some(v) = &f.initializer {
                find(v, p.owner, &mut owners);
            }
            for d in &f.decorators {
                for v in &d.arguments {
                    find(v, p.owner, &mut owners);
                }
            }
        }
        let owner = crate::semantic_intelligence::select_unique(owners.into_iter()).ok()?;
        self.replay_exact_mapping(p, owner, operands, None)
    }

    fn replay_exact_mapping<'a>(
        &'a self,
        p: &'a ResolveMapping,
        owner: &'a ExpressionFacet,
        [field_key, key, field_pair, pair, owner_proof, object_proof, value_proof]: [&'a DemandedOccurrence; 7],
        expected_field: Option<&str>,
    ) -> Option<(&'a ResolveMapping, &'a DeclarationId)> {
        for (outer, inner) in [
            (p.owner, p.field_pair),
            (p.field_pair, p.field_key),
            (p.field_pair, p.object),
            (p.object, p.pair),
            (p.pair, p.key),
            (p.pair, p.value),
        ] {
            if !contains(outer, inner) {
                return None;
            }
        }
        if p.field_key.1 > p.object.0 || p.key.1 > p.value.0 {
            return None;
        }
        let decode = |site: &DemandedOccurrence| -> Option<String> {
            let DemandedValue::Literal { kind, text } = &site.value else {
                return None;
            };
            match kind.as_str() {
                "mapping-key:property_identifier" | "mapping-key:identifier" => Some(text.clone()),
                "mapping-key:string" => super::super::string_value::decode(text),
                _ => None,
            }
        };
        let field_name = decode(field_key)?;
        if field_name.is_empty() || !self.admits_mapping_field(&field_name)
            || expected_field.is_some_and(|expected| expected != field_name.as_str())
            || decode(key)? != p.name {
            return None;
        }
        for (site, key, value) in [
            (field_pair, p.field_key, p.object),
            (pair, p.key, p.value),
        ] {
            let expected = DemandedValue::Structure {
                kind: "explicit-mapping".into(),
                children: vec![
                    ("key".into(), key.0, key.1),
                    ("value".into(), value.0, value.1),
                ],
            };
            if site.value != expected {
                return None;
            }
        }
        let ExpressionValue::Object(fields) = &owner.value else {
            return None;
        };
        if !Self::matches_demanded_structure(owner, owner_proof) {
            return None;
        }
        let mut nested = fields
            .iter()
            .filter(|(n, v)| n == &field_name && (v.start, v.end) == p.object);
        let (_, object) = nested.next()?;
        if nested.next().is_some() {
            return None;
        }
        if !Self::matches_demanded_structure(object, object_proof) {
            return None;
        }
        let ExpressionValue::Object(fields) = &object.value else {
            return None;
        };
        let (_, value) = crate::semantic_intelligence::select_unique(
            fields.iter().filter(|(n, v)| n == &p.name && (v.start, v.end) == p.value),
        ).ok()?;
        let DemandedValue::Reference(Resolution::Resolved(id)) = &value_proof.value else {
            return None;
        };
        if !matches!(&value.value,ExpressionValue::Reference(Resolution::Resolved(target)) if target==id)
        {
            return None;
        }
        if id.start >= id.end || (id.source == self.source && id.source_hash != self.source_hash) {
            return None;
        }
        if id.source!=self.source && !self.witnesses.iter().any(|w|matches!(w,Witness::Content {path,hash} if path==&id.source && hash==&id.source_hash)) {return None;}
        Some((p, id))
    }
}

/// Operation-local native mapping evidence for a projection with multiple
/// nominated fields. No indexed state escapes the borrowed snapshot.
#[cfg(feature = "angular")]
pub(crate) struct MappingReplay<'a> {
    authority: &'a TypeScriptAuthority,
    values: BTreeMap<Span, Option<&'a ResolveMapping>>,
    pairs: BTreeMap<Span, usize>,
    keys: BTreeMap<Span, usize>,
    owners: BTreeMap<Span, Option<&'a ExpressionFacet>>,
    operands: super::super::demanded_occurrences::DemandedSpanSelections<'a>,
}

#[cfg(feature = "angular")]
impl<'a> MappingReplay<'a> {
    pub(crate) fn new(authority: &'a TypeScriptAuthority) -> Option<Self> {
        if !authority.capture_current || authority.disposition.is_some()
            || authority.resolve_mappings.is_empty()
        {
            return None;
        }
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| counts.typescript_mapping_index_builds += 1);
        let mut values = BTreeMap::new();
        let mut pairs = BTreeMap::new();
        let mut keys = BTreeMap::new();
        let mut wanted = BTreeSet::new();
        let mut owners = BTreeMap::new();
        for mapping in &authority.resolve_mappings {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| counts.typescript_mapping_index_visits += 1);
            if mapping.source != authority.source {
                continue;
            }
            values.entry(mapping.value).and_modify(|value| *value = None).or_insert(Some(mapping));
            *pairs.entry(mapping.pair).or_default() += 1;
            if mapping.source_hash == authority.source_hash {
                *keys.entry(mapping.key).or_default() += 1;
                wanted.extend(mapping.demanded_spans());
                owners.insert(mapping.owner, None);
            }
        }
        if wanted.is_empty() || !authority.witnesses.iter().all(Witness::current) {
            return None;
        }
        // Preserve the exact ownership uniqueness across all retained source
        // facets, independently of the caller's selected route object.
        let mut found = BTreeSet::new();
        for facet in &authority.declaration_facets {
            if facet.declaration.source != authority.source || facet.declaration.source_hash != authority.source_hash {
                continue;
            }
            for expression in facet.initializer.iter().chain(facet.decorators.iter().flat_map(|decorator| &decorator.arguments)) {
                index_owners(expression, &mut owners, &mut found);
            }
        }
        let operands = authority.select_demanded_spans(&authority.source, &authority.source_hash, wanted).ok()?;
        Some(Self { authority, values, pairs, keys, owners, operands })
    }

    pub(crate) fn by_value(
        &self,
        field: &str,
        owner: Span,
        object: Span,
        value: Span,
        name: &str,
    ) -> Option<(&'a ResolveMapping, &'a DeclarationId)> {
        let mapping = (*self.values.get(&value)?)?;
        if mapping.source_hash != self.authority.source_hash
            || mapping.owner != owner || mapping.object != object || mapping.name != name
            || self.pairs.get(&mapping.pair) != Some(&1) || self.keys.get(&mapping.key) != Some(&1)
        {
            return None;
        }
        #[cfg(test)]
        crate::angular_meta::route_resolvers::replay_metrics::mapping();
        let owner = (*self.owners.get(&owner)?)?;
        let [field_key, key, field_pair, pair, owner_proof, object_proof, value_proof] = mapping
            .demanded_spans()
            .map(|span| self.operands.get(&span).copied()?.ok());
        self.authority.replay_exact_mapping(mapping, owner, [
            field_key?, key?, field_pair?, pair?, owner_proof?, object_proof?, value_proof?,
        ], Some(field))
    }
}

#[cfg(feature = "angular")]
fn index_owners<'a>(
    value: &'a ExpressionFacet,
    owners: &mut BTreeMap<Span, Option<&'a ExpressionFacet>>,
    found: &mut BTreeSet<Span>,
) {
    let span = (value.start, value.end);
    if let Some(owner) = owners.get_mut(&span) {
        *owner = found.insert(span).then_some(value);
    }
    match &value.value {
        ExpressionValue::Array(values) => {
            for value in values { index_owners(value, owners, found); }
        }
        ExpressionValue::Object(fields) => {
            for (_, value) in fields { index_owners(value, owners, found); }
        }
        _ => {}
    }
}
