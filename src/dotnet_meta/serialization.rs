// src/dotnet_meta/serialization.rs
//
// JSON serialization extraction — JsonPropertyName, JsonIgnore, DataMember, etc.
//
// Detects:
// - `[JsonPropertyName]` / `[JsonIgnore]` / `[JsonConverter]`
// - `[DataMember]` / `[IgnoreDataMember]`
// - Property-level serialization attributes

use super::markers::{build_json_line, build_property_line};
use crate::compression::Fidelity;
use crate::dotnet_meta::MetaBlock;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenReference<'a> {
    #[serde(borrow)]
    property_name: PositionalPropertyName<'a>,
    converter: &'a str,
    #[serde(borrow)]
    data_member: NamedDataMember<'a>,
    serializable: &'a str,
    #[serde(borrow)]
    other_attributes: Vec<&'a str>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PositionalPropertyName<'a> {
    written_prefix: &'a str,
    // Preserve one reference format for builds without CLR property observation.
    #[cfg_attr(not(feature = "dotnet"), allow(dead_code))]
    external_type: &'a str,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct NamedDataMember<'a> {
    written_marker: &'a str,
    // The written marker extractor is built without CLR property observation too.
    #[cfg_attr(not(feature = "dotnet"), allow(dead_code))]
    external_type: &'a str,
    #[cfg_attr(not(feature = "dotnet"), allow(dead_code))]
    name_member: &'a str,
}

fn reference() -> &'static WrittenReference<'static> {
    static REFERENCE: std::sync::OnceLock<WrittenReference<'static>> = std::sync::OnceLock::new();
    REFERENCE.get_or_init(|| {
        serde_json::from_str(include_str!("serialization-reference.json"))
            .expect("valid .NET serialization reference")
    })
}

#[cfg(feature = "dotnet")]
pub(crate) fn property_observation_demand(
    fidelity: Fidelity,
) -> crate::ir::csharp_resolution::PropertyDemand<'static> {
    use crate::ir::csharp_resolution::PropertyDemand;
    if fidelity == Fidelity::Low
        || !tracing::enabled!(target: "clean_ctx::semantic_serialization", tracing::Level::TRACE)
    {
        return PropertyDemand::None;
    }
    property_evidence_demand()
}

#[cfg(feature = "dotnet")]
fn property_evidence_demand() -> crate::ir::csharp_resolution::PropertyDemand<'static> {
    use crate::ir::csharp_resolution::{CSharpTypeIdentity, PropertyDemand};
    static IDENTITIES: std::sync::OnceLock<[CSharpTypeIdentity; 2]> = std::sync::OnceLock::new();
    PropertyDemand::WrittenAttributes {
        names: property_observation_names(),
        external: IDENTITIES.get_or_init(|| {
            let reference = reference();
            [reference.property_name.external_type, reference.data_member.external_type]
                .map(CSharpTypeIdentity::known_external)
        }),
    }
}

#[cfg(feature = "dotnet")]
fn property_observation_names() -> &'static [&'static str; 2] {
    static NAMES: std::sync::OnceLock<[&str; 2]> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let reference = reference();
        [
            reference.property_name.written_prefix.trim_start_matches('['),
            reference.data_member.written_marker.trim_start_matches('[').trim_end_matches(']'),
        ]
    })
}

#[cfg(feature = "dotnet")]
pub(super) fn trace_property_observations(
    classes: &super::semantic::RoleDecisions<'_>,
    source: &str,
    path: &std::path::Path,
    fidelity: Fidelity,
) {
    use crate::ir::csharp_resolution::PropertyDemand;
    let PropertyDemand::WrittenAttributes { .. } = property_observation_demand(fidelity) else {
        return;
    };
    let Some(file) = path.to_str() else { return };
    compare_property_observations(classes, source, file, |span, operands_equal, json_markers_equal, property_markers_equal| {
        tracing::trace!(target: "clean_ctx::semantic_serialization", file,
            class_start = span.start_byte, class_end = span.end_byte,
            operands_equal, json_markers_equal, property_markers_equal,
            "Compared written serialization property projection");
    });
}

#[cfg(feature = "dotnet")]
fn compare_property_observations(
    classes: &super::semantic::RoleDecisions<'_>,
    source: &str,
    file: &str,
    mut compared: impl FnMut(crate::ir::csharp_resolution::CSharpSourceSpan, bool, bool, bool),
) {
    let &[name, data_member] = property_observation_names();
    let reference = reference();
    let mut candidates = std::collections::HashMap::<_, Vec<_>>::new();
    let mut members = std::collections::HashMap::<_, Vec<_>>::new();
    let mut class_attributes = std::collections::HashMap::<_, Vec<_>>::new();
    for attribute in classes.iter().flat_map(|class| &class.native.attributes)
        .filter(|attribute| attribute.file == file && !attribute.explicit_target)
    {
        class_attributes.entry(attribute.owner_span).or_default().push(attribute);
    }
    for property in classes.iter().flat_map(|class| &class.native.properties)
        .filter(|property| property.file == file) {
        if let Some(span) = property.bare_written_attribute(data_member) {
            members.entry(property.owner_span).or_default()
                .push((span.start_byte, property.name.as_str()));
        }
        if let Some((start, end)) = property.known_attribute_positional_string(reference.property_name.external_type)
            && source.get(start..end).is_some()
        {
            tracing::trace!(target: "clean_ctx::semantic_serialization", file,
                property = %property.name, start, end,
                "Serialization operand resolved against the external identity table");
        }
        if let Some(member) = property.written_attribute_member(data_member, reference.data_member.name_member) {
            let (start, end) = member.value;
            let literal = member.string.and_then(|(start, end)| source.get(start..end));
            tracing::trace!(target: "clean_ctx::semantic_serialization", file,
                property = %property.name, start, end, is_regular_string = literal.is_some(),
                "Written serialization member operand");
        }
        if let Some((start, end)) = property.known_attribute_member_string(
            reference.data_member.external_type, reference.data_member.name_member,
        ) && source.get(start..end).is_some() {
            tracing::trace!(target: "clean_ctx::semantic_serialization", file,
                property = %property.name, start, end,
                "Serialization member string resolved against the external identity table");
        }
        let mut occurrences = property.written_attributes()
            .filter(|(written, _, _, excluded)| *written == name && !excluded);
        let Some((_, span, Some((start, end)), _)) = occurrences.next() else { continue };
        if occurrences.next().is_none() && let Some(label) = source.get(start..end) {
            candidates.entry(property.owner_span).or_default().push((span.start_byte, label));
            tracing::trace!(target: "clean_ctx::semantic_serialization", file,
                property = %property.name, start = span.start_byte, end = span.end_byte,
                attribute_identity = ?property.written_attribute_identity(span),
                marker = %build_property_line(label), "Written serialization property");
        }
    }
    let parts = classes.iter().flat_map(|class| &class.native.raw_parts)
        .filter(|part| part.file == file);
    for part in parts {
        let Some(class_source) = source.get(part.span.start_byte..part.span.end_byte) else { continue };
        let attributes = class_attributes.remove(&part.span).unwrap_or_default();
        let baseline = extract_json_config(class_source, reference, class_source.contains(reference.serializable));
        let projected_config = observed_class_config(&attributes, source, reference);
        if !baseline.is_empty() || !projected_config.is_empty() {
            tracing::trace!(target: "clean_ctx::semantic_serialization", file,
                class_start = part.span.start_byte, class_end = part.span.end_byte,
                class_markers_equal = baseline == projected_config,
                "Compared written serialization class projection");
        }
        let mut projected = candidates.remove(&part.span).unwrap_or_default();
        projected.sort_unstable_by_key(|&(start, _)| start);
        let mut projected_members = members.remove(&part.span).unwrap_or_default();
        for field in &part.written_fields {
            let mut attributes = field.attributes.iter().filter(|(_, attribute)| attribute.name == data_member);
            let Some((&(start, end), attribute)) = attributes.next() else { continue };
            if attributes.next().is_some() {
                continue;
            }
            if attribute.bare {
                projected_members.extend(field.members.iter().map(|(&start, name)| (start, name.as_str())));
            }
            if let Some(member) = attribute.member(reference.data_member.name_member) {
                tracing::trace!(target: "clean_ctx::semantic_serialization", file, start, end,
                    member_start = member.value.0, member_end = member.value.1,
                    is_regular_string = member.string.is_some(),
                    "Written serialization field member operand");
            }
        }
        projected_members.sort_unstable_by_key(|&(start, _)| start);
        let mut written_members = data_member_labels(
            class_source, class_source.match_indices(reference.data_member.written_marker),
        ).peekable();
        let written: Vec<_> = json_labels(
            class_source, class_source.match_indices(reference.property_name.written_prefix),
        ).collect();
        if !projected.is_empty() || !written.is_empty()
            || !projected_members.is_empty() || written_members.peek().is_some()
        {
            let projected_labels = || projected.iter().map(|&(_, label)| label);
            let operands_equal = projected_labels().eq(written.iter().copied());
            // The property renderer adds the same fixed prefix to every label.
            let json_markers_equal = operands_equal || bounded_property_labels(projected_labels())
                .eq(bounded_property_labels(written.iter().copied()));
            let property_markers_equal = bounded_property_labels(
                projected_labels().chain(projected_members.iter().map(|&(_, label)| label)),
            ).eq(bounded_property_labels(written.into_iter().chain(written_members)));
            compared(part.span, operands_equal, json_markers_equal, property_markers_equal);
        }
    }
}

#[cfg(feature = "dotnet")]
fn observed_class_config(
    attributes: &[&crate::ir::csharp_resolution::CSharpResolvedAttribute],
    source: &str,
    reference: &WrittenReference<'_>,
) -> Vec<String> {
    let converter_name = reference.converter.trim_start_matches('[');
    let mut converters = attributes.iter().filter(|attribute| {
        attribute.written.split_once('<').map_or(attribute.written.as_str(), |(name, _)| name.trim_end())
            == converter_name
    });
    let mut markers = Vec::new();
    if let Some(first) = converters.next()
        && converters.next().is_none()
        && let Some((start, end)) = first.type_operand
        && let Some(converter) = source.get(start..end)
    {
        markers.push(build_json_line(&format!("converter: {converter}")));
    }
    let serializable = reference.serializable.trim_start_matches('[').trim_end_matches(']');
    let mut declarations = attributes.iter().filter(|attribute| attribute.written == serializable);
    if declarations.next().is_some_and(|attribute| attribute.without_arguments)
        && declarations.next().is_none()
    {
        markers.push(build_json_line("Serializable"));
    }
    markers
}

/// Extract serialization markers from a single class capture.
///
/// Returns `None` when the class has no serialization attributes.
pub fn extract_serialization(class_source: &str, fidelity: Fidelity) -> Option<MetaBlock> {
    if fidelity == Fidelity::Low {
        return None;
    }
    let reference = reference();
    let mut property_names = class_source.match_indices(reference.property_name.written_prefix).peekable();
    let mut data_members = class_source.match_indices(reference.data_member.written_marker).peekable();
    let serializable = class_source.contains(reference.serializable);
    if !serializable
        && property_names.peek().is_none()
        && data_members.peek().is_none()
        && !reference.other_attributes.iter().any(|pattern| class_source.contains(*pattern))
    {
        return None;
    }

    let mut lines = extract_json_config(class_source, reference, serializable);
    lines.extend(property_labels(class_source, property_names, data_members).map(build_property_line));

    if lines.is_empty() {
        None
    } else {
        Some(MetaBlock { lines })
    }
}

/// Extract class-level JSON configuration.
fn extract_json_config(class_source: &str, reference: &WrittenReference<'_>, serializable: bool) -> Vec<String> {
    let mut configs = Vec::new();

    // Look for [JsonConverter] on class
    if let Some((_, rest)) = class_source.split_once(reference.converter)
        && let Some((_, arguments)) = rest.split_once('<')
        && let Some((converter, _)) = super::written_operands::type_list_tail(arguments)
    {
        configs.push(build_json_line(&format!("converter: {converter}")));
    }

    // Look for [Serializable]
    if serializable {
        configs.push(build_json_line("Serializable"));
    }

    configs
}

/// Keep written property operands borrowed until deduplication and the
/// existing marker limit have been applied.
fn property_labels<'a>(
    class_source: &'a str,
    property_names: impl Iterator<Item = (usize, &'a str)> + 'a,
    data_members: impl Iterator<Item = (usize, &'a str)> + 'a,
) -> impl Iterator<Item = &'a str> + 'a {
    bounded_property_labels(
        json_labels(class_source, property_names).chain(data_member_labels(class_source, data_members)),
    )
}

fn data_member_labels<'a>(
    class_source: &'a str,
    matches: impl Iterator<Item = (usize, &'a str)> + 'a,
) -> impl Iterator<Item = &'a str> + 'a {
    matches.filter_map(move |(start, matched)| {
        let after = &class_source[start + matched.len()..];
        let (_, declaration) = after.split_once("public ")?;
        let (property, _) = declaration.split_once(';')?;
        property.split_whitespace().last()
    })
}

fn bounded_property_labels<'a>(
    labels: impl Iterator<Item = &'a str>,
) -> impl Iterator<Item = &'a str> {
    let mut previous = None;
    labels
        .filter(move |name| previous.replace(*name) != Some(*name))
        .take(10)
}

fn json_labels<'a>(
    class_source: &'a str,
    matches: impl Iterator<Item = (usize, &'a str)> + 'a,
) -> impl Iterator<Item = &'a str> + 'a {
    matches.filter_map(move |(start, matched)| {
        let rest = class_source[start + matched.len()..].strip_prefix('(')?;
        let (_, quoted) = rest.split_once('"')?;
        let (json_name, _) = quoted.split_once('"')?;
        Some(json_name)
    })
}

#[cfg(test)]
#[path = "../tests/dotnet_meta/serialization.rs"]
mod tests;
