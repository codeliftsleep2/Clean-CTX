// src/dotnet_meta/efcore.rs
//
// Entity Framework Core extraction — DbContext, DbSet, entities, relationships.
//
// Detects:
// - `DbContext` classes
// - `DbSet<T>` properties
// - `[Key]`, `[ForeignKey]`, `[Table]`, `[Column]` attributes
// - Navigation properties (ICollection<T>, T? foreign key)
// - `OnModelCreating` Fluent API configuration

use super::markers::{build_config_line, build_dbset_line, build_ef_line, build_entity_line};
use crate::compression::Fidelity;
use crate::dotnet_meta::MetaBlock;
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};

pub(crate) struct EfCoreAnalysis {
    pub block: MetaBlock,
    pub semantic_edges: Vec<SemanticEdge>,
}

/// Extract EF Core markers from a single class capture.
///
/// Returns `None` when the class is not an EF Core construct.
pub fn extract_efcore(class_source: &str, fidelity: Fidelity) -> Option<MetaBlock> {
    analyze_efcore(class_source, fidelity, has_written_dbcontext(class_source), None)
        .map(|analysis| analysis.block)
}

pub(super) fn analyze_efcore(
    class_source: &str,
    fidelity: Fidelity,
    markers: bool,
    relationship_owner: Option<&str>,
) -> Option<EfCoreAnalysis> {
    #[cfg(test)]
    super::efcore_analysis_metrics::record_analysis();

    if !markers && relationship_owner.is_none() {
        return None;
    }
    project_efcore(class_source, fidelity, markers, relationship_owner)
}

pub(super) fn has_written_dbcontext(class_source: &str) -> bool {
    super::detect::written_entity_bases().iter().any(|base| class_source.contains(base.as_str()))
}

/// Extract relationships after a structured caller has independently proven
/// that this exact class is an EF Core DbContext.
#[cfg(any(feature = "csharp", test))]
pub(crate) fn authorized_entity_edges(owner: &str, file: &str, class_source: &str) -> Vec<SemanticEdge> {
    let owner = EntityRef::new("dotnet", "DbContext", owner).with_file(file.to_owned());
    entity_edges(owner, &extract_dbsets(class_source))
}

fn render_efcore(
    class_source: &str,
    class_name: &str,
    fidelity: Fidelity,
    dbsets: &[(&str, &str)],
) -> MetaBlock {
    let mut lines = vec![build_ef_line(class_name)];
    lines.extend(
        dbsets
            .iter()
            .map(|(_, property)| build_dbset_line(property)),
    );

    // Extract entity configurations
    if fidelity != Fidelity::Low {
        let fields = if fidelity == Fidelity::High && !dbsets.is_empty() {
            written_key_fields(class_source)
        } else {
            Vec::new()
        };
        lines.extend(dbsets.iter().map(|(entity, _)| build_entity_line(entity, &fields)));
    }

    // Extract Fluent API configuration
    if fidelity == Fidelity::High {
        lines.extend(extract_fluent_config(class_source));
    }

    MetaBlock { lines }
}

fn project_efcore(
    class_source: &str,
    fidelity: Fidelity,
    markers: bool,
    relationship_owner: Option<&str>,
) -> Option<EfCoreAnalysis> {
    let dbsets = extract_dbsets(class_source);
    let block = if markers {
        let class_name = super::written_operands::class_name(class_source)?;
        render_efcore(class_source, class_name, fidelity, &dbsets)
    } else {
        MetaBlock::default()
    };
    let semantic_edges = relationship_owner
        .map(|owner| entity_edges(EntityRef::new("dotnet", "DbContext", owner), &dbsets))
        .unwrap_or_default();
    Some(EfCoreAnalysis { block, semantic_edges })
}

fn entity_edges(dbcontext: EntityRef, dbsets: &[(&str, &str)]) -> Vec<SemanticEdge> {
    let mut entities = std::collections::HashSet::new();
    dbsets
        .iter()
        .map(|(entity, _)| *entity)
        .filter(|entity| entities.insert(*entity))
        .map(|entity| entity_edge(dbcontext.clone(), entity))
        .collect()
}

pub(super) fn entity_edge(dbcontext: EntityRef, entity: &str) -> SemanticEdge {
    let mut object = EntityRef::new("dotnet", "Entity", entity);
    object.file = dbcontext.file.clone();
    SemanticEdge {
        relation: SemanticRelation::HasEntity,
        subject: dbcontext,
        object,
        layer: "dotnet",
        call_evidence: None,
    }
}

/// Extract DbSet<T> properties.
fn extract_dbsets(class_source: &str) -> Vec<(&str, &str)> {
    super::written_operands::type_lists_for_prefixes(class_source, super::detect::written_entity_set_prefixes())
        .filter_map(|(entity, trailing)| {
            let property = trailing.split_whitespace().next()?.trim_end_matches('{').trim();
            (!property.is_empty()).then_some((entity, property))
        })
        .collect()
}

/// Written compatibility markers use the same class-wide key fields for every set.
fn written_key_fields(class_source: &str) -> Vec<String> {
    let mut fields = Vec::new();

    // Look for [Key] attribute on properties
    let mut search_start = 0;
    let key = super::detect::written_ef().key;
    while fields.len() < 3
        && let Some(pos) = class_source[search_start..].find(key)
    {
        let actual_pos = search_start + pos;
        let after = &class_source[actual_pos + key.len()..];

        // Look for property declaration after [Key]
        if let Some(prop_pos) = after.find("public ") {
            let prop_decl = &after[prop_pos + "public ".len()..];
            if let Some(semicolon) = prop_decl.find(';') {
                let prop = &prop_decl[..semicolon];
                let field_name = prop.split_whitespace().last().unwrap_or("");
                if !field_name.is_empty() {
                    fields.push(field_name.to_string());
                }
            }
        }

        search_start = actual_pos + 1;
    }

    fields
}

/// Extract Fluent API configuration from OnModelCreating.
fn extract_fluent_config(class_source: &str) -> Vec<String> {
    let recipe = super::detect::written_ef();
    class_source.find(recipe.model).into_iter().flat_map(|start| {
        super::written_operands::type_lists(&class_source[start..], recipe.entity)
    }).map(|(entity, _)| build_config_line(entity)).collect()
}

#[cfg(test)]
#[path = "../tests/dotnet_meta/efcore.rs"]
mod tests;
