/// Compile embedded compatibility definitions in declaration order so existing
/// native identity registration keeps its ordering.
pub(crate) fn compile_reference<'a, Row: serde::Deserialize<'a>, Value>(
    source: &'a str,
    decode: impl FnMut(Row) -> Option<(&'a str, Value)>,
) -> Option<Vec<(&'a str, Value)>> {
    let rows: Vec<Row> = serde_json::from_str(source).ok()?;
    compile_reference_rows(rows, decode)
}

pub(crate) fn compile_reference_rows<'a, Row, Value>(
    rows: Vec<Row>,
    decode: impl FnMut(Row) -> Option<(&'a str, Value)>,
) -> Option<Vec<(&'a str, Value)>> {
    if rows.is_empty() {
        return None;
    }
    let mut identities = std::collections::BTreeSet::new();
    rows.into_iter()
        .map(decode)
        .map(|entry| {
            let (identity, value) = entry?;
            (!identity.trim().is_empty() && identities.insert(identity))
                .then_some((identity, value))
        })
        .collect()
}

