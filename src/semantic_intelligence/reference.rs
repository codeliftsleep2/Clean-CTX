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

/// A default that changes at a stable package major version. Unrecognized
/// version syntax is unknown and cannot establish either side of the default.
#[derive(serde::Deserialize)]
#[serde(transparent)]
pub(crate) struct StableMajorDefault {
    _minimum: std::num::NonZeroU32,
}

impl StableMajorDefault {
    #[cfg(feature = "angular")]
    pub(crate) fn applies(&self, version: &str) -> Option<bool> {
        fn component(part: &str) -> Option<u32> {
            if (part.len() > 1 && part.starts_with('0'))
                || !part.bytes().all(|byte| byte.is_ascii_digit())
            {
                return None;
            }
            part.parse().ok()
        }
        let mut parts = version.split('.');
        let major = component(parts.next()?)?;
        component(parts.next()?)?;
        component(parts.next()?)?;
        parts.next().is_none().then_some(major >= self._minimum.get())
    }
}

