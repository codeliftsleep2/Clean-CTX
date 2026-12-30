//! Import and local `FormBuilder` alias detection for Reactive Forms.

use super::{
    ConstructionKind, is_identifier,
    profile::{Profile, Role},
};
use crate::angular_meta::util::{consume_call_expression, extract_decl_name, split_top_level};

#[derive(Debug, Default)]
pub(super) struct ImportedForms {
    pub(super) builders: Vec<String>,
    pub(super) groups: Vec<String>,
    pub(super) controls: Vec<String>,
    pub(super) arrays: Vec<String>,
}

pub(super) fn extract_forms_imports(
    source: &str,
    lexical_regions: &crate::meta_util::LexicalRegions,
    profile: &Profile,
) -> ImportedForms {
    let mut imports = ImportedForms::default();
    let mut search_from = 0usize;
    let package = profile.module.as_str();
    while let Some(relative) = source[search_from..].find(package) {
        let package_pos = search_from + relative;
        let Some(import_pos) = source[..package_pos].rfind("import") else {
            search_from = package_pos + 1;
            continue;
        };
        if lexical_regions.contains(import_pos) {
            search_from = package_pos + 1;
            continue;
        }
        let prefix = &source[import_pos..package_pos];
        if !prefix.contains("from") || prefix.contains(';') {
            search_from = package_pos + 1;
            continue;
        }
        if let (Some(open), Some(close)) = (prefix.find('{'), prefix.rfind('}')) {
            if close > open {
                for item in split_top_level(&prefix[open + 1..close], ',') {
                    collect_import(&item, &mut imports, profile);
                }
            }
        }
        search_from = package_pos + package.len();
    }
    imports
}

fn collect_import(item: &str, imports: &mut ImportedForms, profile: &Profile) {
    let words: Vec<&str> = item.split_whitespace().collect();
    let Some(imported) = words.first().copied() else {
        return;
    };
    let local = if words.get(1) == Some(&"as") {
        words.get(2).copied().unwrap_or(imported)
    } else {
        imported
    };
    match profile.role(imported) {
        Some(Role::Builder { written: true }) => push_unique(&mut imports.builders, local),
        Some(Role::Constructor {
            shape: ConstructionKind::Group,
            ..
        }) => push_unique(&mut imports.groups, local),
        Some(Role::Constructor {
            shape: ConstructionKind::Control,
            ..
        }) => push_unique(&mut imports.controls, local),
        Some(Role::Constructor {
            shape: ConstructionKind::Array,
            ..
        }) => push_unique(&mut imports.arrays, local),
        _ => {}
    }
}

fn push_unique(values: &mut Vec<String>, value: &str) {
    if is_identifier(value) && !values.iter().any(|existing| existing == value) {
        values.push(value.to_string());
    }
}

pub(super) fn extract_builder_aliases(
    source: &str,
    builder_types: &[String],
    lexical_regions: &crate::meta_util::LexicalRegions,
) -> Vec<String> {
    let mut aliases = constructor_aliases(source, builder_types, lexical_regions);
    let inject = super::inject_reference::identity().name;
    let mut search_from = 0usize;
    while let Some(relative) = source[search_from..].find(inject) {
        let pos = search_from + relative;
        search_from = pos + inject.len();
        if lexical_regions.contains(pos) {
            continue;
        }
        let rest = &source[search_from..];
        let Some(open_relative) = rest.find('(') else {
            break;
        };
        if !rest[..open_relative].trim().is_empty() {
            continue;
        }
        let open = search_from + open_relative;
        let Some((_, argument)) = consume_call_expression(source, open) else {
            continue;
        };
        if builder_types
            .iter()
            .any(|builder| builder == argument.trim())
        {
            if let Some(name) = extract_decl_name(&source[..pos]) {
                push_unique(&mut aliases, &name);
            }
        }
    }
    aliases
}

fn constructor_aliases(
    source: &str,
    builder_types: &[String],
    lexical_regions: &crate::meta_util::LexicalRegions,
) -> Vec<String> {
    let mut aliases = Vec::new();
    let mut search_from = 0usize;
    while let Some(relative) = source[search_from..].find("constructor") {
        let pos = search_from + relative;
        search_from = pos + "constructor".len();
        if lexical_regions.contains(pos) {
            continue;
        }
        let Some(open_relative) = source[search_from..].find('(') else {
            break;
        };
        let open = search_from + open_relative;
        let Some((_, params)) = consume_call_expression(source, open) else {
            continue;
        };
        for param in split_top_level(&params, ',') {
            let pieces = split_top_level(&param, ':');
            if pieces.len() < 2 {
                continue;
            }
            let ty = pieces[1].trim().trim_end_matches('?');
            if builder_types.iter().any(|builder| builder == ty) {
                if let Some(name) = last_identifier(&pieces[0]) {
                    push_unique(&mut aliases, name);
                }
            }
        }
    }
    aliases
}

fn last_identifier(text: &str) -> Option<&str> {
    text.split_whitespace()
        .last()
        .map(|word| word.trim_end_matches('?'))
        .filter(|word| is_identifier(word))
}
