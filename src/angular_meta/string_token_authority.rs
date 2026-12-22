//! Angular admission of proved string values at individually supported API sites.
use crate::ir::typescript_resolution::declaration_facets::{ExpressionFacet, ExpressionValue};
use crate::ir::typescript_resolution::{DeclarationId, TypeScriptAuthority};
use crate::layers::meta::canonical_endpoint::{CanonicalEndpoint, LiteralProof, string_label};
use crate::layers::meta::semantic::EntityRef;
#[cfg(feature = "angular")]
use crate::layers::meta::semantic::{SemanticEdge, SemanticRelation};

pub(super) fn token(
    owner: &DeclarationId,
    expression: &ExpressionFacet,
    units: &[u16],
    entity_type: &'static str,
) -> EntityRef {
    token_at(
        &owner.source,
        &owner.source_hash,
        expression,
        units,
        entity_type,
    )
}

pub(super) fn token_at(
    source: &std::path::Path,
    hash: &str,
    expression: &ExpressionFacet,
    units: &[u16],
    entity_type: &'static str,
) -> EntityRef {
    let mut token = EntityRef::new("angular", entity_type, string_label(units))
        .with_file(source.to_string_lossy().into_owned());
    token.canonical = Some(CanonicalEndpoint::StringValue {
        string_value: units.to_vec(),
        proof: LiteralProof {
            source: source.to_path_buf(),
            source_hash: hash.to_owned(),
            start: expression.start,
            end: expression.end,
        },
    });
    token
}

pub(super) fn owner(id: &DeclarationId, owner_type: &'static str) -> EntityRef {
    let mut owner = EntityRef::new("angular", owner_type, &id.name)
        .with_file(id.source.to_string_lossy().into_owned());
    owner.canonical = Some(CanonicalEndpoint::Declaration {
        declaration: id.into(),
        site: Some((id.start, id.end)),
    });
    owner
}

#[cfg(feature = "angular")]
pub(super) fn injection_edge(
    id: &DeclarationId,
    owner_type: &'static str,
    expression: &ExpressionFacet,
    units: &[u16],
) -> SemanticEdge {
    SemanticEdge {
        relation: SemanticRelation::Injects,
        subject: owner(id, owner_type),
        object: token(id, expression, units, "Service"),
        layer: "angular",
        call_evidence: None,
    }
}

/// Retained provider-array proof for one exact, uniquely admitted Angular owner.
pub(super) fn provider_array_at<'a>(
    authority: &'a TypeScriptAuthority,
    name: &str,
    position: super::provider_position::Position,
) -> Option<(&'a DeclarationId, &'a ExpressionFacet)> {
    use super::{class_role_authority as roles, decorators::ClassKind};
    let mut owners = authority.declaration_facets.iter().filter(|facet| {
        facet.declaration.source == authority.source && facet.declaration.name == name
    });
    let facet = owners.next()?;
    if owners.next().is_some()
        || !position.admits(roles::declaration_role(authority, &facet.declaration)?)
    {
        return None;
    }
    let decorators = facet.decorators.iter().filter(|decorator| {
        let ExpressionValue::Reference(callee) = &decorator.callee.value else {
            return false;
        };
        matches!(
            roles::decorator_role(authority, callee),
            Some(ClassKind::Component | ClassKind::Module | ClassKind::Directive)
        )
    });
    provider_array(decorators, position).map(|array| (&facet.declaration, array))
}

pub(super) fn provider_array_for_role<'a>(
    role: &super::class_role_authority::ClassRole<'a>,
    position: super::provider_position::Position,
) -> Option<(&'a DeclarationId, &'a ExpressionFacet)> {
    provider_array([role.decorator], position).map(|array| (&role.owner.declaration, array))
}

fn provider_array<'a>(
    decorators: impl IntoIterator<
        Item = &'a crate::ir::typescript_resolution::declaration_facets::DecoratorFacet,
    >,
    position: super::provider_position::Position,
) -> Option<&'a ExpressionFacet> {
    let mut arrays = Vec::new();
    for decorator in decorators {
        for argument in &decorator.arguments {
            if let ExpressionValue::Object(fields) = &argument.value {
                if fields.iter().any(|(key, _)| key.is_empty()) {
                    return None;
                }
                arrays.extend(
                    fields
                        .iter()
                        .filter(|(key, _)| key == position.field())
                        .map(|(_, value)| value),
                );
            }
        }
    }
    let [array] = arrays.as_slice() else {
        return None;
    };
    Some(array)
}

type FieldOccurrences<'a> = std::collections::HashMap<(usize, usize), Option<&'a ExpressionFacet>>;

/// Exact field evidence for one retained provider array.
#[derive(Default)]
pub(super) struct ProviderFields<'a>(std::collections::HashMap<&'a str, FieldOccurrences<'a>>);

impl<'a> ProviderFields<'a> {
    pub(super) fn new(entries: &[&'a ExpressionFacet]) -> Self {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|work| {
            work.angular_provider_field_indexes += 1
        });
        let mut selected = Self::default();
        for &entry in entries {
            match &entry.value {
                ExpressionValue::Reference(_) => {
                    selected.insert(super::provider_pair_authority::token_field(), entry);
                }
                ExpressionValue::Object(fields)
                    if fields.iter().all(|(name, _)| !name.is_empty()) =>
                {
                    let mut unique = std::collections::HashMap::new();
                    for (name, value) in fields {
                        unique
                            .entry(name.as_str())
                            .and_modify(|slot| *slot = None)
                            .or_insert(Some(value));
                    }
                    for (name, value) in unique {
                        if let Some(value) = value {
                            selected.insert(name, value);
                        }
                    }
                }
                _ => {}
            }
        }
        selected
    }

    fn insert(&mut self, name: &'a str, facet: &'a ExpressionFacet) {
        self.0
            .entry(name)
            .or_default()
            .entry((facet.start, facet.end))
            .and_modify(|prior| {
                if prior.is_some_and(|prior| !std::ptr::eq(prior, facet)) {
                    *prior = None;
                }
            })
            .or_insert(Some(facet));
    }

    pub(super) fn get(&self, field: &str, start: usize, end: usize) -> Option<&'a ExpressionFacet> {
        self.0.get(field)?.get(&(start, end)).copied().flatten()
    }
}
