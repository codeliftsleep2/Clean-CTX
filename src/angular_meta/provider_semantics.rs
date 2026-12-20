//! Angular-owned provider registration interpretation.
//!
//! Provider registration is deliberately separate from dependency consumption.
//! This module consumes structured TypeScript syntax and publishes only bindings
//! whose owner, token and strategy endpoint have sufficient source authority.

use crate::angular_meta::decorators::ClassKind;
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProviderStrategy {
    Class,
    Factory,
    Value,
}

#[derive(Debug, Clone)]
struct ProviderBinding {
    token: String,
    strategy: ProviderStrategy,
    endpoint: String,
    factory_declaration: bool,
}

#[cfg(test)]
pub(crate) fn project(
    source_id: &str,
    source: &str,
    owner_name: &str,
    owner_kind: ClassKind,
) -> Vec<SemanticEdge> {
    project_with_authority(source_id, source, owner_name, owner_kind, None)
}

#[cfg(test)]
pub(crate) fn project_with_authority(
    source_id: &str,
    source: &str,
    owner_name: &str,
    owner_kind: ClassKind,
    authority: Option<&crate::ir::typescript_resolution::TypeScriptAuthority>,
) -> Vec<SemanticEdge> {
    project_with_role(
        source_id, source, owner_name, owner_kind, authority, None, None,
    )
}

pub(crate) fn project_with_role(
    source_id: &str,
    source: &str,
    owner_name: &str,
    owner_kind: ClassKind,
    authority: Option<&crate::ir::typescript_resolution::TypeScriptAuthority>,
    role: Option<&super::class_role_authority::ClassRole<'_>>,
    tree: Option<&tree_sitter::Tree>,
) -> Vec<SemanticEdge> {
    use super::provider_position::Position;
    if !Position::Ordinary.admits(owner_kind) {
        return Vec::new();
    }
    if let Some(role) = role {
        let owner = &role.declaration;
        let exact_owner = owner.name == owner_name
            && role.kind == owner_kind
            && authority.is_some_and(|authority| {
                owner.source == authority.source
                    && owner.source_hash == authority.source_hash
                    && !authority.declaration_facets.iter().any(|facet| {
                        facet.declaration.source == owner.source
                            && facet.declaration.name == owner_name
                            && facet.declaration != *owner
                    })
            });
        if !exact_owner {
            return Vec::new();
        }
    }
    let parsed;
    let tree = if let Some(tree) = tree {
        tree
    } else {
        let Some(language) = crate::compression::language::safe_typescript_language() else {
            return Vec::new();
        };
        let mut parser = tree_sitter::Parser::new();
        if parser.set_language(&language).is_err() {
            return Vec::new();
        }
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|work| {
            work.angular_provider_fallback_parses += 1
        });
        parsed = parser.parse(source, None);
        let Some(tree) = parsed.as_ref() else {
            return Vec::new();
        };
        tree
    };
    let root = tree.root_node();
    if root.has_error() {
        return Vec::new();
    }
    let class = match role {
        Some(role) => {
            let owner = &role.declaration;
            root.descendant_for_byte_range(owner.start, owner.end)
                .filter(|node| {
                    node.kind() == "class_declaration"
                        && node.start_byte() == owner.start
                        && node.end_byte() == owner.end
                })
        }
        None => find_named_class(root, owner_name, source.as_bytes()),
    };
    let Some(class) = class else {
        return Vec::new();
    };
    [Position::Ordinary, Position::View]
        .into_iter()
        .filter(|position| position.admits(owner_kind))
        .flat_map(|position| {
            project_at(
                source_id,
                source,
                owner_name,
                owner_kind,
                authority,
                position,
                (root, class, role),
            )
        })
        .collect()
}

fn project_at(
    source_id: &str,
    source: &str,
    owner_name: &str,
    owner_kind: ClassKind,
    authority: Option<&crate::ir::typescript_resolution::TypeScriptAuthority>,
    position: super::provider_position::Position,
    selected: (
        tree_sitter::Node<'_>,
        tree_sitter::Node<'_>,
        Option<&super::class_role_authority::ClassRole<'_>>,
    ),
) -> Vec<SemanticEdge> {
    use super::provider_position::Position;
    let (root, class, role) = selected;
    let retained = authority.and_then(|authority| match role {
        Some(role) => super::string_token_authority::provider_array_for_role(role, position),
        None => super::string_token_authority::provider_array_at(authority, owner_name, position),
    });
    let owner_type = match owner_kind {
        ClassKind::Module => "Module",
        ClassKind::Directive => "Directive",
        _ => "Component",
    };
    let native_type = authority
        .zip(retained)
        .and_then(|(authority, (owner, _))| match role {
            Some(_) => Some(owner_type),
            None => position.owner_type(authority, owner),
        });
    // Directive ownership is admitted only through exact retained native role proof.
    if (owner_kind == ClassKind::Directive || position == Position::View)
        && native_type != Some(owner_type)
    {
        return Vec::new();
    }
    let array = retained.and_then(|(_, expression)| {
        root.descendant_for_byte_range(expression.start, expression.end)
            .filter(|node| {
                node.kind() == "array"
                    && node.start_byte() == expression.start
                    && node.end_byte() == expression.end
            })
    });
    let native_owner = native_type.is_some();
    let strict_registration = position == Position::View
        || (native_owner
            && retained.is_some_and(|(_, root)| super::provider_composition::composed_root(root)));
    use crate::ir::typescript_resolution::declaration_facets::ExpressionFacet;
    let retained_entries = authority.zip(retained).map(|(authority, (_, array))| {
        super::provider_composition::entries(authority, array, true)
    });
    let fields = retained_entries
        .as_deref()
        .map(super::string_token_authority::ProviderFields::new);
    let mut native_entries = std::collections::HashMap::<_, Option<&ExpressionFacet>>::new();
    let entries: Vec<_> = if native_owner {
        retained_entries
            .as_deref()
            .expect("proved native provider owner")
            .iter()
            .copied()
            .filter_map(|entry| {
                native_entries
                    .entry((entry.start, entry.end))
                    .and_modify(|prior| {
                        if prior.is_some_and(|prior| !std::ptr::eq(prior, entry)) {
                            *prior = None;
                        }
                    })
                    .or_insert(Some(entry));
                root.descendant_for_byte_range(entry.start, entry.end)
                    .filter(|node| node.start_byte() == entry.start && node.end_byte() == entry.end)
            })
            .collect()
    } else {
        let Some(provider_array) = array.or_else(|| {
            (owner_kind != ClassKind::Directive && position == Position::Ordinary)
                .then(|| provider_array(source_id, source, class))
                .flatten()
        }) else {
            return Vec::new();
        };
        let mut cursor = provider_array.walk();
        provider_array.named_children(&mut cursor).collect()
    };
    let owner = EntityRef::new("angular", owner_type, owner_name);
    let selected_entry = |entry: tree_sitter::Node<'_>| {
        let (authority, (owner, array)) = authority.zip(retained)?;
        if array.end > owner.end {
            return None;
        }
        let facet = native_entries
            .get(&(entry.start_byte(), entry.end_byte()))
            .copied()
            .flatten()?;
        Some((
            authority,
            owner,
            array,
            super::provider_composition::Entry {
                source: &authority.source,
                hash: &authority.source_hash,
                facet,
                crossed: false,
            },
        ))
    };
    let pair = |entry: tree_sitter::Node<'_>, strategy| {
        use super::provider_pair_authority::{pair_at, pair_entry};
        if !native_owner {
            return pair_at(
                authority?,
                owner_name,
                entry.start_byte(),
                entry.end_byte(),
                strategy,
                position,
            );
        }
        let (authority, owner, array, occurrence) = selected_entry(entry)?;
        if array.start >= array.end {
            return None;
        }
        pair_entry(
            authority,
            (&owner.source, &owner.source_hash),
            occurrence,
            strategy,
        )
    };
    let mut edges = Vec::new();
    for entry in entries {
        if strict_registration
            && selected_entry(entry)
                .and_then(|(authority, owner, _, occurrence)| {
                    super::provider_position::registration_entry(
                        authority,
                        (&owner.source, &owner.source_hash),
                        occurrence,
                    )
                })
                .is_none()
        {
            continue;
        }
        if pair_value(
            entry,
            super::provider_pair_authority::Strategy::Existing.field(),
            source.as_bytes(),
        )
        .is_some()
        {
            if let Some((id, _)) = retained
                && let Some((token, target)) =
                    pair(entry, super::provider_pair_authority::Strategy::Existing)
            {
                edges.push(SemanticEdge {
                    relation: position.relation(),
                    subject: super::string_token_authority::owner(id, owner_type),
                    object: token.clone(),
                    layer: "angular",
                    call_evidence: None,
                });
                edges.push(SemanticEdge {
                    relation: SemanticRelation::ProviderUsesExisting,
                    subject: token,
                    object: target,
                    layer: "angular",
                    call_evidence: None,
                });
            }
            continue;
        }
        let mut canonical = None;
        let provide_node = pair_value(entry, "provide", source.as_bytes());
        let token_node = provide_node.or_else(|| {
            matches!(entry.kind(), "identifier" | "member_expression").then_some(entry)
        });
        let token_proof = retained.zip(fields.as_ref()).and_then(|((id, _), fields)| {
            let node = token_node?;
            fields
                .get("provide", node.start_byte(), node.end_byte())
                .map(|expression| (id, expression))
        });
        if let Some(authority) = authority
            && let Some(token_node) = provide_node
            && matches!(
                token_node.kind(),
                "string" | "identifier" | "member_expression"
            )
        {
            canonical = token_proof.and_then(|(id, expression)| {
                authority.string_value(expression).map(|units| {
                    (
                        super::string_token_authority::owner(id, owner_type),
                        super::string_token_authority::token(
                            id,
                            expression,
                            &units,
                            "ProviderToken",
                        ),
                    )
                })
            });
            if canonical.is_none() && token_node.kind() == "string" {
                continue;
            }
        }
        if canonical.is_none()
            && let Some((id, expression)) = token_proof
            && let crate::ir::typescript_resolution::declaration_facets::ExpressionValue::Reference(
                crate::ir::typescript_resolution::Resolution::Resolved(token_id),
            ) = &expression.value
            && (entry.kind() == "object" || token_id.kind == "class_declaration")
        {
            let mut token = EntityRef::new("angular", "ProviderToken", &token_id.name)
                .with_file(token_id.source.to_string_lossy().into_owned());
            token.canonical = Some(
                crate::layers::meta::canonical_endpoint::CanonicalEndpoint::Declaration {
                    declaration: token_id.into(),
                    site: None,
                },
            );
            canonical = Some((super::string_token_authority::owner(id, owner_type), token));
        }
        // A Directive registration must never recover rejected token proof from
        // the legacy name binder (for example, after duplicate provide fields).
        if (owner_kind == ClassKind::Directive || position == Position::View) && canonical.is_none()
        {
            continue;
        }
        let token_label = canonical.as_ref().map(|(_, token)| token.name.clone());
        if authority.is_some()
            && retained.is_some()
            && canonical.is_none()
            && pair_value(
                entry,
                super::provider_pair_authority::Strategy::Value.field(),
                source.as_bytes(),
            )
                .is_some_and(|node| matches!(node.kind(), "identifier" | "member_expression"))
        {
            continue;
        }
        let Some(binding) = parse_provider(
            source_id,
            source,
            root,
            entry,
            token_label,
            authority.zip(fields.as_ref()),
        ) else {
            continue;
        };
        let (registration_owner, token) = canonical.unwrap_or_else(|| {
            (
                owner.clone(),
                EntityRef::new("angular", "ProviderToken", &binding.token),
            )
        });
        edges.push(SemanticEdge {
            relation: position.relation(),
            subject: registration_owner,
            object: token.clone(),
            layer: "angular",
            call_evidence: None,
        });
        let (relation, endpoint_type) = match binding.strategy {
            ProviderStrategy::Class => (SemanticRelation::ProviderUsesClass, "ProviderClass"),
            ProviderStrategy::Factory => (SemanticRelation::ProviderUsesFactory, "ProviderFactory"),
            ProviderStrategy::Value => (SemanticRelation::ProviderUsesValue, "ProviderValue"),
        };
        if (matches!(binding.strategy, ProviderStrategy::Class) || binding.factory_declaration)
            && authority.is_some()
            && retained.is_some()
        {
            let strategy = if matches!(binding.strategy, ProviderStrategy::Class) {
                super::provider_pair_authority::Strategy::Class
            } else {
                super::provider_pair_authority::Strategy::Factory
            };
            if let Some((subject, object)) = pair(entry, strategy) {
                edges.push(SemanticEdge {
                    relation,
                    subject,
                    object,
                    layer: "angular",
                    call_evidence: None,
                });
            }
            continue;
        }
        // Unmigrated strategy forms retain their noncanonical representation;
        // token-value equality does not certify a strategy endpoint or scope.
        let mut strategy_token = token;
        strategy_token.canonical = None;
        edges.push(SemanticEdge {
            relation,
            subject: strategy_token,
            object: EntityRef::new("angular", endpoint_type, binding.endpoint),
            layer: "angular",
            call_evidence: None,
        });
    }
    if let (Some(owner_type), Some(authority), Some((owner, array))) =
        (native_type, authority, retained)
    {
        edges.extend(super::provider_imported::project_selected(
            authority, owner, array, owner_type, position,
        ));
    }
    edges
}

#[path = "provider_syntax.rs"]
mod syntax;
#[cfg(all(test, feature = "angular"))]
pub(crate) use syntax::proved_reference;
pub(crate) use syntax::{decorator_owner, reference_identity};
use syntax::{find_named_class, pair_value, parse_provider, provider_array};

#[cfg(test)]
#[path = "../tests/angular_meta/provider_semantics.rs"]
mod tests;
