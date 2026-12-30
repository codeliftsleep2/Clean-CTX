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
    extract_automapper_with_mappings(class_source, fidelity, &mut WrittenMappings::default())
}

pub(super) type WrittenMappings<'a> = std::collections::HashMap<&'a str, Vec<(&'a str, &'a str)>>;

pub(super) fn extract_automapper_with_mappings<'a>(
    class_source: &'a str,
    fidelity: Fidelity,
    mappings: &mut WrittenMappings<'a>,
) -> Option<MetaBlock> {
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
        select_written_mappings(class_source, mappings)
            .iter()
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
pub(super) fn select_written_mappings<'a, 'cache>(
    class_source: &'a str,
    mappings: &'cache mut WrittenMappings<'a>,
) -> &'cache [(&'a str, &'a str)] {
    mappings.entry(class_source).or_insert_with(|| {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| counts.clr_written_mapping_scans += 1);
        written_mappings(class_source).collect()
    })
}

fn written_mappings(class_source: &str) -> impl Iterator<Item = (&str, &str)> {
    super::written_operands::type_lists_for_prefixes(class_source, super::detect::written_mapping_prefixes()).filter_map(|(types, _)| {
        let (source, destination) = types.split_once(',')?;
        Some((source.trim(), destination.trim()))
    })
}

/// Extract ignored members from ForMember().Ignore() calls.
fn extract_ignored_members(class_source: &str) -> Vec<String> {
    let mut ignored = Vec::new();
    let mut previous = None;

    let mapping = super::detect::written_mapping();
    let mut members = class_source.match_indices(mapping.member).peekable();
    let mut member_end = None;
    for (ignore, _) in class_source.match_indices(mapping.ignore) {
        while members.peek().is_some_and(|(start, _)| *start + mapping.member.len() <= ignore) {
            member_end = members.next().map(|(start, _)| start + mapping.member.len());
        }
        if let Some(member_end) = member_end {
            let for_member_rest = &class_source[member_end..ignore];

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
                        if ignored.len() == 5 {
                            break;
                        }
                    }
                }
            }
        }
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
