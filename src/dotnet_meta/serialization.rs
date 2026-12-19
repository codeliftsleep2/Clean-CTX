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
    property_name: &'a str,
    converter: &'a str,
    data_member: &'a str,
    serializable: &'a str,
    #[serde(borrow)]
    other_attributes: Vec<&'a str>,
}

fn reference() -> &'static WrittenReference<'static> {
    static REFERENCE: std::sync::OnceLock<WrittenReference<'static>> = std::sync::OnceLock::new();
    REFERENCE.get_or_init(|| {
        serde_json::from_str(include_str!("serialization-reference.json"))
            .expect("valid .NET serialization reference")
    })
}

/// Extract serialization markers from a single class capture.
///
/// Returns `None` when the class has no serialization attributes.
pub fn extract_serialization(class_source: &str, fidelity: Fidelity) -> Option<MetaBlock> {
    let mut lines = Vec::new();

    // Check if class has any serialization attributes
    let reference = reference();
    let has_serialization = [
        reference.property_name,
        reference.data_member,
        reference.serializable,
    ]
    .into_iter()
    .chain(reference.other_attributes.iter().copied())
    .any(|pattern| class_source.contains(pattern));

    if !has_serialization {
        return None;
    }

    // Extract class-level JSON configuration
    if fidelity != Fidelity::Low {
        lines.extend(extract_json_config(class_source, reference));
        lines.extend(extract_property_attributes(class_source, reference));
    }

    if lines.is_empty() {
        None
    } else {
        Some(MetaBlock { lines })
    }
}

/// Extract class-level JSON configuration.
fn extract_json_config(class_source: &str, reference: &WrittenReference<'_>) -> Vec<String> {
    let mut configs = Vec::new();

    // Look for [JsonConverter] on class
    if let Some((_, rest)) = class_source.split_once(reference.converter)
        && let Some((_, arguments)) = rest.split_once('<')
        && let Some((converter, _)) = super::written_operands::type_list_tail(arguments)
    {
        configs.push(build_json_line(&format!("converter: {converter}")));
    }

    // Look for [Serializable]
    if class_source.contains(reference.serializable) {
        configs.push(build_json_line("Serializable"));
    }

    configs
}

/// Extract property-level serialization attributes.
fn extract_property_attributes(class_source: &str, reference: &WrittenReference<'_>) -> Vec<String> {
    let mut properties = Vec::new();

    // Look for [JsonPropertyName("...")]
    for (start, matched) in class_source.match_indices(reference.property_name) {
        let Some(rest) = class_source[start + matched.len()..].strip_prefix('(') else {
            continue;
        };

        // Extract the JSON property name
        if let Some((_, quoted)) = rest.split_once('"')
            && let Some((json_name, _)) = quoted.split_once('"')
        {
            properties.push(build_property_line(json_name));
        }
    }

    // Look for [DataMember]
    for (start, matched) in class_source.match_indices(reference.data_member) {
        let after = &class_source[start + matched.len()..];
        if let Some((_, declaration)) = after.split_once("public ")
            && let Some((property, _)) = declaration.split_once(';')
            && let Some(name) = property.split_whitespace().last()
        {
            properties.push(build_property_line(name));
        }
    }

    // Deduplicate and limit
    properties.dedup();
    properties.truncate(10);
    properties
}

#[cfg(test)]
#[path = "../tests/dotnet_meta/serialization.rs"]
mod tests;
