//! Explicit Angular metadata positions sharing the established provider lifecycle.
use super::decorators::ClassKind;
use crate::ir::typescript_resolution::declaration_facets::ExpressionValue;
use crate::ir::typescript_resolution::{Resolution, TypeScriptAuthority};
#[cfg(feature = "angular")]
use crate::layers::meta::semantic::SemanticEdge;
use crate::layers::meta::semantic::{EntityRef, SemanticRelation};

#[cfg(feature = "angular")]
#[path = "provider_position_evidence.rs"]
pub(crate) mod evidence;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Position {
    Ordinary,
    View,
}

#[derive(PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum OwnerRole {
    Component,
    Directive,
    Module,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PositionDefinition {
    field: &'static str,
    owners: Vec<OwnerRole>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Positions {
    ordinary: PositionDefinition,
    view: PositionDefinition,
}

impl Position {
    fn definition(self) -> &'static PositionDefinition {
        static POSITIONS: std::sync::OnceLock<Positions> = std::sync::OnceLock::new();
        let positions = POSITIONS.get_or_init(|| {
            let positions: Positions =
                serde_json::from_str(include_str!("provider-position-reference.json"))
                    .expect("valid Angular provider position definitions");
            assert!(!positions.ordinary.field.is_empty() && !positions.view.field.is_empty());
            assert_ne!(positions.ordinary.field, positions.view.field);
            positions
        });
        match self {
            Self::Ordinary => &positions.ordinary,
            Self::View => &positions.view,
        }
    }

    pub(super) fn field(self) -> &'static str {
        self.definition().field
    }
    pub(super) fn relation(self) -> SemanticRelation {
        match self {
            Self::Ordinary => SemanticRelation::RegistersProvider,
            Self::View => SemanticRelation::RegistersViewProvider,
        }
    }
    /// Exact Angular owner identity and position policy, shared by every consumer.
    pub(super) fn owner_type(
        self,
        authority: &TypeScriptAuthority,
        owner: &crate::ir::typescript_resolution::DeclarationId,
    ) -> Option<&'static str> {
        if owner.source != authority.source || owner.source_hash != authority.source_hash {
            return None;
        }
        let kind = super::class_role_authority::declaration_role(authority, owner)?;
        if !self.admits(kind) {
            return None;
        }
        match kind {
            ClassKind::Component => Some("Component"),
            ClassKind::Directive => Some("Directive"),
            ClassKind::Module => Some("Module"),
            _ => None,
        }
    }

    pub(super) fn admits(self, kind: ClassKind) -> bool {
        let role = match kind {
            ClassKind::Component => OwnerRole::Component,
            ClassKind::Directive => OwnerRole::Directive,
            ClassKind::Module => OwnerRole::Module,
            ClassKind::Service | ClassKind::Pipe => return false,
        };
        self.definition().owners.contains(&role)
    }
}

/// Replay one exact position/terminal path, never an endpoint cross-product.
pub(super) fn registration_token(
    authority: &TypeScriptAuthority,
    name: &str,
    start: usize,
    end: usize,
    position: Position,
) -> Option<EntityRef> {
    let (owner, array) =
        super::string_token_authority::provider_array_at(authority, name, position)?;
    if owner.source != authority.source
        || owner.source_hash != authority.source_hash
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
    registration_entry(
        authority,
        (&owner.source, &owner.source_hash),
        super::provider_composition::Entry {
            source: &authority.source,
            hash: &authority.source_hash,
            facet: entry,
            crossed: false,
        },
    )
}

pub(super) fn registration_entry(
    authority: &TypeScriptAuthority,
    owner: (&std::path::Path, &str),
    occurrence: super::provider_composition::Entry<'_>,
) -> Option<EntityRef> {
    let selected = super::provider_pair_authority::select_provider(occurrence.facet)?;
    registration_selected(authority, owner, occurrence, selected).map(|(token, _)| token)
}

/// Preserve the independently qualified registration and, when established,
/// the canonical strategy endpoint for consumers of both facts.
pub(super) fn registration_selected(
    authority: &TypeScriptAuthority,
    owner: (&std::path::Path, &str),
    occurrence: super::provider_composition::Entry<'_>,
    selected: super::provider_pair_authority::SelectedProvider<'_>,
) -> Option<(EntityRef, Option<EntityRef>)> {
    use super::provider_pair_authority::{Strategy, canonical_token_in, pair_selected};
    if !selected.belongs_to(occurrence.facet) {
        return None;
    }
    let token = selected.token;
    let target = selected.target;
    if selected.strategy != Strategy::Value {
        // Existing callable-variable compatibility proves registration only;
        // it does not acquire canonical factory-target or result identity.
        if selected.strategy == Strategy::Factory
            && let ExpressionValue::Reference(Resolution::Resolved(id)) = &target.value
            && id.kind == "variable_declarator"
        {
            return (occurrence.reference(authority, target) == Some(id))
                .then(|| canonical_token_in(authority, owner, occurrence, token))
                .flatten()
                .map(|token| (token, None));
        }
        return pair_selected(authority, owner, occurrence, selected)
            .map(|(token, target)| (token, Some(target)));
    }
    match &target.value {
        ExpressionValue::Reference(Resolution::Resolved(id)) => {
            if occurrence.reference(authority, target) != Some(id) {
                return None;
            }
        }
        ExpressionValue::Literal
        | ExpressionValue::StringValue(_)
        | ExpressionValue::Boolean(_) => {
            if occurrence.source != authority.source.as_path() {
                occurrence.literal(authority, target)?;
            }
        }
        _ => return None,
    }
    canonical_token_in(authority, owner, occurrence, token).map(|token| (token, None))
}

#[cfg(feature = "angular")]
pub(crate) fn admits_registration(
    authority: &TypeScriptAuthority,
    edge: &SemanticEdge,
    imported_projection: &mut Option<Vec<SemanticEdge>>,
) -> bool {
    let position = match edge.relation {
        SemanticRelation::RegistersViewProvider => Position::View,
        SemanticRelation::RegistersProvider => Position::Ordinary,
        _ => return false,
    };
    if edge.layer != "angular" {
        return false;
    }
    let Some((owner, array)) =
        super::string_token_authority::provider_array_at(authority, &edge.subject.name, position)
    else {
        return false;
    };
    let Some(owner_type) = position.owner_type(authority, owner) else {
        return false;
    };
    let expected = super::string_token_authority::owner(owner, owner_type);
    let same = |left: &EntityRef, right: &EntityRef| {
        left.domain == right.domain
            && left.entity_type == right.entity_type
            && left.name == right.name
            && left.file == right.file
            && left.canonical == right.canonical
    };
    if !same(&expected, &edge.subject) {
        return false;
    }
    super::provider_imported::admits_projected(
        imported_projection
            .get_or_insert_with(|| super::provider_imported::project_admission(authority)),
        edge,
    ) || super::provider_composition::entries(
        authority,
        array,
        position.owner_type(authority, owner).is_some(),
    )
    .iter()
    .any(|entry| {
        registration_token(authority, &owner.name, entry.start, entry.end, position)
            .is_some_and(|token| same(&token, &edge.object))
    })
}
