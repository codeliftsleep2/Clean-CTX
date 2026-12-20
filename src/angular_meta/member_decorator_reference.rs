//! Shared written detection and native capture identities.
use std::sync::OnceLock;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct MemberDecorator {
    name: &'static str,
    query: bool,
}

pub(in crate::angular_meta) fn definitions() -> &'static [(&'static str, bool)] {
    static DEFINITIONS: OnceLock<Vec<(&'static str, bool)>> = OnceLock::new();
    DEFINITIONS.get_or_init(|| {
        crate::semantic_intelligence::compile_reference(
            include_str!("member-decorator-reference.json"),
            |row: MemberDecorator| Some((row.name, row.query)),
        )
        .expect("valid embedded Angular member decorators")
    })
}

pub(super) fn written_prefixes() -> &'static [(String, bool)] {
    static PREFIXES: OnceLock<Vec<(String, bool)>> = OnceLock::new();
    PREFIXES.get_or_init(|| {
        let mut prefixes = Vec::new();
        for (name, query) in definitions() {
            prefixes.push((format!("@{name}("), *query));
            if !*query {
                prefixes.push((format!("@{name} "), false));
            }
        }
        prefixes
    })
}
