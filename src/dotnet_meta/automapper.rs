// src/dotnet_meta/automapper.rs
//
// AutoMapper extraction — Profiles, CreateMap, mappings, projections.
//
// Detects:
// - `Profile` classes
// - `CreateMap<TSource, TDestination>()` mappings
// - `ForMember()` configurations
// - `Ignore()` ignored members
// - `ProjectTo<T>()` projections

use super::markers::{
    build_ignore_line, build_mapfrom_line, build_mapper_line, build_projection_line,
};
use crate::compression::Fidelity;
use crate::dotnet_meta::MetaBlock;

/// Extract AutoMapper markers from a single class capture.
///
/// Returns `None` when the class is not an AutoMapper Profile.
pub fn extract_automapper(class_source: &str, fidelity: Fidelity) -> Option<MetaBlock> {
    let mut lines = Vec::new();

    // Detect Profile class
    if !super::detect::written_mapping_bases().iter().any(|base| class_source.contains(base.as_str())) {
        return None;
    }

    // Extract class name
    let class_name = super::written_operands::class_name(class_source)?;

    // Emit Profile marker
    lines.push(build_mapper_line(class_name));

    // Extract CreateMap mappings
    lines.extend(
        written_mappings(class_source)
            .map(|(source, destination)| build_mapfrom_line(source, destination)),
    );

    // Extract ignored members
    if fidelity != Fidelity::Low {
        lines.extend(extract_ignored_members(class_source));
    }

    // Extract projections
    if fidelity == Fidelity::High {
        lines.extend(extract_projections(class_source));
    }

    if lines.is_empty() {
        None
    } else {
        Some(MetaBlock { lines })
    }
}

// Written compatibility operands shared by markers and qualified profile edges.
// This preserves the legacy spelling and ordering without asserting call identity.
pub(super) fn written_mappings(class_source: &str) -> impl Iterator<Item = (&str, &str)> {
    super::written_operands::type_lists_for_prefixes(class_source, super::detect::written_mapping_prefixes()).filter_map(|(types, _)| {
        let (source, destination) = types.split_once(',')?;
        Some((source.trim(), destination.trim()))
    })
}

/// Extract ignored members from ForMember().Ignore() calls.
fn extract_ignored_members(class_source: &str) -> Vec<String> {
    let mut ignored = Vec::new();
    let mut previous = None;

    // Look for .Ignore() patterns
    let mut search_start = 0;
    let mapping = super::detect::written_mapping();
    while ignored.len() < 5
        && let Some(pos) = class_source[search_start..].find(mapping.ignore)
    {
        let actual_pos = search_start + pos;
        let before = &class_source[..actual_pos];

        // Look backwards for ForMember(dest => dest.MemberName)
        if let Some(for_member_pos) = before.rfind(mapping.member) {
            let for_member_rest = &before[for_member_pos + mapping.member.len()..];

            // Look for dest => dest.MemberName or src => src.MemberName
            if let Some(arrow_pos) = for_member_rest.find("=>") {
                let after_arrow = &for_member_rest[arrow_pos + 2..];
                if let Some(dot_pos) = after_arrow.find('.') {
                    let member_rest = &after_arrow[dot_pos + 1..];
                    let member_name = member_rest
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .trim_end_matches(',')
                        .trim_end_matches(')');

                    if !member_name.is_empty() && previous != Some(member_name) {
                        ignored.push(build_ignore_line(member_name));
                        previous = Some(member_name);
                    }
                }
            }
        }

        search_start = actual_pos + 1;
    }

    ignored
}

/// Extract ProjectTo<T>() projections.
fn extract_projections(class_source: &str) -> Vec<String> {
    let mut previous = None;
    super::written_operands::type_lists(class_source, super::detect::written_mapping().projection)
        .filter_map(|(types, _)| {
            let duplicate = previous.replace(types) == Some(types);
            (!duplicate).then_some(types)
        })
        .take(3)
        .map(build_projection_line)
        .collect()
}

#[cfg(test)]
#[path = "../tests/dotnet_meta/automapper.rs"]
mod tests;
