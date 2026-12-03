//! Bounded summaries retain diagnostic classes without keeping uncommunicated claims.
use super::Failure;
use serde_json::{Value, json};
// Exact admitted issue-code vocabulary; not a new runtime registry or limit.
pub(super) const CODES: &[&str] = &[
    "deadline",
    "source_bytes",
    "support_bytes",
    "retained_bytes",
    "active_expensive_tasks",
    "traversal_units",
    "traversal_edges",
    "validation_bytes",
    "validation_checks",
    "response_bytes",
    "cancelled",
    "source_changed",
    "configuration_changed",
    "support_changed",
    "incompatible_evidence",
    "missing_binding",
    "conflicting_declarations",
    "type_only",
    "unsupported_alias",
    "unclosed_star_exports",
    "cycle",
    "unsupported_syntax",
    "unsupported_dependency_syntax",
    "resolution_failed",
    "contextual_contributors_unchecked",
    "unsupported_expression",
    "unsupported_lexical_scope",
    "unresolved_identity",
    "unvalidated",
    "budget_exhausted",
    "inventory_incomplete",
    "response_omitted",
    "duplicate_mapping_key",
    "duplicate_route_field",
    "unsupported_container",
];
pub(super) type Counts = [u64; CODES.len()];
pub(super) fn count(value: &Value) -> Result<Counts, Failure> {
    let mut counts: Counts = [0; CODES.len()];
    let arrays = [
        &value["failures"],
        &value["obligations"],
        &value["examined_scope"]["inventory_omissions"],
        &value["coverage"]["inventory"]["omissions"],
        &value["coverage"]["supported_written_source"]["omissions"],
        &value["coverage"]["angular"]["omissions"],
        &value["coverage"]["workspace"]["omissions"],
    ];
    for array in arrays {
        for issue in array
            .as_array()
            .ok_or_else(|| Failure::Integrity("missing qualification array".into()))?
        {
            let index = CODES
                .iter()
                .position(|c| issue["code"] == *c)
                .ok_or_else(|| Failure::Integrity("unrecognized material qualification".into()))?;
            counts[index] = counts[index]
                .checked_add(1)
                .ok_or_else(|| Failure::Integrity("qualification count overflow".into()))?;
        }
    }
    Ok(counts)
}
pub(super) fn append(value: &mut Value, counts: &Counts) {
    for (code, count) in CODES.iter().zip(counts).filter(|(_, n)| **n > 0) {
        value["response_omissions"].as_array_mut().expect("omissions").push(
            json!({"reason":format!("Withheld qualification entries: {code}"),"count":count,"affected":["request"]}));
    }
}
