pub(super) fn decode_http_observations<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<
    Vec<crate::semantic_intelligence::catalog::shadow::http::DurableHttpObservation>,
    D::Error,
> {
    use serde::Deserialize;
    let value = serde_json::Value::deserialize(deserializer)?;
    let serde_json::Value::Array(receipts) = value else {
        return Ok(Vec::new());
    };
    Ok(receipts
        .into_iter()
        .filter_map(|receipt| serde_json::from_value(receipt).ok())
        .collect())
}
