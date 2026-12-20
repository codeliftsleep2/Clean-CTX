//! Shared exact provider-position mechanics with explicit strategy policies.
use crate::ir::typescript_resolution::declaration_facets::{ExpressionFacet, ExpressionValue};
use crate::ir::typescript_resolution::{Resolution, TypeScriptAuthority};
use crate::layers::meta::canonical_endpoint::CanonicalEndpoint;
use crate::layers::meta::semantic::EntityRef;
#[cfg(feature = "angular")]
use crate::layers::meta::semantic::SemanticEdge;

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
pub(super) enum Strategy {
    Class,
    Factory,
    Existing,
    Value,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StrategyDefinition<'a> {
    field: &'a str,
    strategy: Option<Strategy>,
}

struct ProviderOperands {
    token: &'static str,
    strategies: Vec<(&'static str, Strategy)>,
}

fn provider_operands() -> &'static ProviderOperands {
    static DEFINITIONS: std::sync::OnceLock<ProviderOperands> = std::sync::OnceLock::new();
    DEFINITIONS.get_or_init(|| {
        let definitions = crate::semantic_intelligence::compile_reference(
            include_str!("provider-strategy-reference.json"),
            |definition: StrategyDefinition<'static>| Some((definition.field, definition.strategy)),
        )
        .expect("valid embedded provider strategy definitions");
        let mut tokens = definitions.iter().filter_map(|(field, strategy)| {
            strategy.is_none().then_some(*field)
        });
        let token = tokens.next().expect("required provider token field");
        assert!(tokens.next().is_none(), "unique provider token field");
        let strategies: Vec<_> = definitions
            .into_iter()
            .filter_map(|(field, strategy)| Some((field, strategy?)))
            .collect();
        for strategy in [
            Strategy::Class,
            Strategy::Factory,
            Strategy::Existing,
            Strategy::Value,
        ] {
            assert_eq!(
                strategies.iter().filter(|(_, value)| *value == strategy).count(),
                1
            );
        }
        ProviderOperands { token, strategies }
    })
}

pub(super) fn strategy_fields() -> impl Iterator<Item = &'static str> {
    provider_operands().strategies.iter().map(|(field, _)| *field)
}

pub(super) fn token_field() -> &'static str {
    provider_operands().token
}

impl Strategy {
    pub(super) fn field(self) -> &'static str {
        provider_operands().strategies
            .iter()
            .find_map(|(field, strategy)| (*strategy == self).then_some(*field))
            .expect("complete provider strategy definitions")
    }
    fn from_field(field: &str) -> Option<Self> {
        provider_operands().strategies
            .iter()
            .find_map(|(name, strategy)| (*name == field).then_some(*strategy))
    }
    fn target_kind(self) -> Option<&'static str> {
        match self {
            Self::Class => Some("class_declaration"),
            Self::Factory => Some("function_declaration"),
            Self::Existing | Self::Value => None,
        }
    }
    fn entity_type(self) -> &'static str {
        match self {
            Self::Class => "ProviderClass",
            Self::Factory => "ProviderFactory",
            Self::Existing => "ProviderToken",
            Self::Value => "ProviderValue",
        }
    }

    pub(super) fn relation(self) -> crate::layers::meta::semantic::SemanticRelation {
        use crate::layers::meta::semantic::SemanticRelation;
        match self {
            Self::Class => SemanticRelation::ProviderUsesClass,
            Self::Factory => SemanticRelation::ProviderUsesFactory,
            Self::Existing => SemanticRelation::ProviderUsesExisting,
            Self::Value => SemanticRelation::ProviderUsesValue,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct SelectedProvider<'a> {
    entry: &'a ExpressionFacet,
    pub(super) strategy: Strategy,
    pub(super) token: &'a ExpressionFacet,
    pub(super) target: &'a ExpressionFacet,
}

impl SelectedProvider<'_> {
    pub(super) fn belongs_to(self, entry: &ExpressionFacet) -> bool {
        std::ptr::eq(self.entry, entry)
    }
}

/// Select the written token and exactly one strategy in one pass. Native
/// reference and literal qualification remains independent of this selection.
pub(super) fn select_provider(entry: &ExpressionFacet) -> Option<SelectedProvider<'_>> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|work| {
        work.angular_provider_operand_selections += 1;
    });
    let (strategy, token, target) = match &entry.value {
        ExpressionValue::Reference(_) => (Strategy::Class, entry, entry),
        ExpressionValue::Object(fields) => {
            let token_field = token_field();
            let mut token = None;
            let mut selected = None;
            for (key, value) in fields {
                if key.is_empty() {
                    return None;
                }
                if key == token_field && token.replace(value).is_some() {
                    return None;
                }
                if let Some(strategy) = Strategy::from_field(key)
                    && selected.replace((strategy, value)).is_some()
                {
                    return None;
                }
            }
            let (strategy, target) = selected?;
            let token = token?;
            if token.start < target.end && target.start < token.end {
                return None;
            }
            (strategy, token, target)
        }
        _ => return None,
    };
    (contains(entry, token) && contains(entry, target)).then_some(SelectedProvider {
        entry,
        strategy,
        token,
        target,
    })
}

pub(super) fn pair_at(
    authority: &TypeScriptAuthority,
    owner_name: &str,
    start: usize,
    end: usize,
    strategy: Strategy,
    position: super::provider_position::Position,
) -> Option<(EntityRef, EntityRef)> {
    let (owner, array) =
        super::string_token_authority::provider_array_at(authority, owner_name, position)?;
    if owner.source != authority.source
        || owner.source_hash != authority.source_hash
        || array.start >= array.end
        || array.end > owner.end
    {
        return None;
    }
    let entry = super::provider_composition::entry_at(
        authority,
        array,
        position.owner_type(authority, owner).is_some(),
        start,
        end,
    )?;
    pair_entry(
        authority,
        (&owner.source, &owner.source_hash),
        super::provider_composition::Entry {
            source: &authority.source,
            hash: &authority.source_hash,
            facet: entry,
            crossed: false,
        },
        strategy,
    )
}

pub(super) fn pair_entry(
    authority: &TypeScriptAuthority,
    owner: (&std::path::Path, &str),
    occurrence: super::provider_composition::Entry<'_>,
    strategy: Strategy,
) -> Option<(EntityRef, EntityRef)> {
    let selected = select_provider(occurrence.facet)?;
    if selected.strategy != strategy {
        return None;
    }
    pair_selected(authority, owner, occurrence, selected)
}

pub(super) fn pair_selected(
    authority: &TypeScriptAuthority,
    owner: (&std::path::Path, &str),
    occurrence: super::provider_composition::Entry<'_>,
    selected: SelectedProvider<'_>,
) -> Option<(EntityRef, EntityRef)> {
    if !selected.belongs_to(occurrence.facet) || selected.strategy == Strategy::Value {
        return None;
    }
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|work| {
        work.angular_provider_pair_qualifications += 1;
    });
    let SelectedProvider {
        strategy,
        token,
        target,
        ..
    } = selected;
    if matches!(strategy, Strategy::Existing) {
        return Some((
            canonical_token_in(authority, owner, occurrence, token)?,
            canonical_token_in(authority, owner, occurrence, target)?,
        ));
    }
    let ExpressionValue::Reference(Resolution::Resolved(target_id)) = &target.value else {
        return None;
    };
    if Some(target_id.kind.as_str()) != strategy.target_kind() {
        return None;
    }
    occurrence.reference(authority, target)?;
    Some((
        canonical_token_in(authority, owner, occurrence, token)?,
        declaration_entity(target_id, strategy.entity_type()),
    ))
}

pub(super) fn canonical_token_in(
    authority: &TypeScriptAuthority,
    owner: (&std::path::Path, &str),
    occurrence: super::provider_composition::Entry<'_>,
    value: &ExpressionFacet,
) -> Option<EntityRef> {
    if occurrence.source == authority.source.as_path() && occurrence.hash == authority.source_hash {
        return canonical_token_at(authority, owner, value);
    }
    if let Some(units) = authority.demanded_string_value(occurrence.source, occurrence.hash, value)
    {
        return Some(super::string_token_authority::token_at(
            occurrence.source,
            occurrence.hash,
            value,
            &units,
            "ProviderToken",
        ));
    }
    Some(declaration_entity(
        occurrence.reference(authority, value)?,
        "ProviderToken",
    ))
}

fn canonical_token_at(
    authority: &TypeScriptAuthority,
    owner: (&std::path::Path, &str),
    token: &ExpressionFacet,
) -> Option<EntityRef> {
    if let ExpressionValue::Reference(Resolution::Resolved(id)) = &token.value {
        let token_span =
            crate::ir::invocation_evidence::SourceSpan::new(token.start, token.end).ok()?;
        if authority.value_reference_at(token_span) != Some(id) {
            return None;
        }
    }
    let token = if let Some(units) = authority.string_value(token) {
        super::string_token_authority::token_at(owner.0, owner.1, token, &units, "ProviderToken")
    } else {
        let ExpressionValue::Reference(Resolution::Resolved(id)) = &token.value else {
            return None;
        };
        declaration_entity(id, "ProviderToken")
    };
    Some(token)
}

fn contains(container: &ExpressionFacet, value: &ExpressionFacet) -> bool {
    container.start <= value.start && value.start < value.end && value.end <= container.end
}

fn declaration_entity(
    id: &crate::ir::typescript_resolution::DeclarationId,
    kind: &'static str,
) -> EntityRef {
    let mut entity = EntityRef::new("angular", kind, &id.name)
        .with_file(id.source.to_string_lossy().into_owned());
    entity.canonical = Some(CanonicalEndpoint::Declaration {
        declaration: id.into(),
        site: None,
    });
    entity
}

/// Replay the exact retained provider positions, never an endpoint cross-product.
#[cfg(feature = "angular")]
pub(crate) fn admits(
    authority: &TypeScriptAuthority,
    edge: &SemanticEdge,
    route_replay: &super::route_objects::RouteReplay<'_>,
    route_projection: &mut Option<Vec<SemanticEdge>>,
    bootstrap_projection: &mut Option<Vec<SemanticEdge>>,
    config_projection: &mut Option<Vec<SemanticEdge>>,
    imported_projection: &mut Option<Vec<SemanticEdge>>,
) -> bool {
    use crate::layers::meta::semantic::SemanticRelation;
    let strategy = match edge.relation {
        SemanticRelation::ProviderUsesClass => Strategy::Class,
        SemanticRelation::ProviderUsesFactory => Strategy::Factory,
        SemanticRelation::ProviderUsesExisting => Strategy::Existing,
        _ => return false,
    };
    if edge.layer != "angular" {
        return false;
    }
    let same = |actual: &EntityRef, expected: &EntityRef| {
        actual.domain == expected.domain
            && actual.entity_type == expected.entity_type
            && actual.name == expected.name
            && actual.file == expected.file
            && actual.canonical == expected.canonical
    };
    super::bootstrap_references::admits_projected(
        bootstrap_projection.get_or_insert_with(|| super::bootstrap_references::project(authority)),
        edge,
    ) || super::application_config_providers::admits_projected(
        config_projection
            .get_or_insert_with(|| super::application_config_providers::project(authority)),
        edge,
    ) || super::route_providers::admits_projected(
        route_projection.get_or_insert_with(|| route_replay.providers()),
        edge,
    ) || super::provider_imported::admits_projected(
        imported_projection
            .get_or_insert_with(|| super::provider_imported::project_admission(authority)),
        edge,
    ) || authority
        .declaration_facets
        .iter()
        .filter(|facet| {
            facet.declaration.source == authority.source
                && facet.declaration.source_hash == authority.source_hash
        })
        .any(|facet| {
            [
                super::provider_position::Position::Ordinary,
                super::provider_position::Position::View,
            ]
            .into_iter()
            .any(|position| {
                let Some((_, array)) = super::string_token_authority::provider_array_at(
                    authority,
                    &facet.declaration.name,
                    position,
                ) else {
                    return false;
                };
                super::provider_composition::entries(
                    authority,
                    array,
                    position.owner_type(authority, &facet.declaration).is_some(),
                )
                .iter()
                .any(|entry| {
                    pair_at(
                        authority,
                        &facet.declaration.name,
                        entry.start,
                        entry.end,
                        strategy,
                        position,
                    )
                    .is_some_and(|(token, target)| {
                        same(&edge.subject, &token) && same(&edge.object, &target)
                    })
                })
            })
        })
}
