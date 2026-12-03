//! Item-local borrowed scope views. No expanded DTO or external lookup exists.
use super::Failure;
use serde_json::{Value, json};

#[derive(Clone, Copy)]
pub(super) enum List {
    Enumerated,
    Read,
    Admitted,
    Unexamined,
    Currentness,
}
impl List {
    fn location(self) -> (&'static str, &'static str) {
        match self {
            Self::Enumerated => ("examined_scope", "enumerated"),
            Self::Read => ("examined_scope", "read"),
            Self::Admitted => ("examined_scope", "admitted"),
            Self::Unexamined => ("examined_scope", "unexamined"),
            Self::Currentness => ("currentness", "components"),
        }
    }
    fn table(self) -> (&'static str, &'static str) {
        match self {
            Self::Enumerated => ("paths", "enumerated"),
            Self::Read => ("sources", "read"),
            Self::Admitted => ("sources", "admitted"),
            Self::Unexamined => ("paths", "unexamined"),
            Self::Currentness => ("currentness", "components"),
        }
    }
}
fn invalid() -> Failure {
    Failure::Integrity("invalid item-local scope reference".into())
}
pub(super) fn compact(value: &Value) -> bool {
    value["representation_version"] == 2
}
pub(super) fn reference(kind: &str, name: &str) -> Value {
    json!({"scope_ref":format!("{kind}/{name}")})
}
pub(super) fn initialize(value: &mut Value, shared_admission: bool) {
    value["representation_version"] = json!(2);
    value["scope_tables"] = json!({"paths":{},"sources":{},"evidence":{},"currentness":{}});
    for slot in [
        List::Enumerated,
        List::Read,
        List::Admitted,
        List::Unexamined,
        List::Currentness,
    ] {
        let (section, field) = slot.location();
        let (kind, name) = slot.table();
        let items = value[section][field].take();
        value["scope_tables"][kind][name] = items;
        value[section][field] = reference(kind, name);
    }
    if shared_admission {
        value["scope_tables"]["sources"]
            .as_object_mut()
            .expect("tables")
            .remove("admitted");
        value["examined_scope"]["admitted"] = reference("sources", "read");
    }
}
pub(super) fn resolve<'a>(
    root: &'a Value,
    list: &'a Value,
    kind: &str,
) -> Result<&'a Vec<Value>, Failure> {
    if let Some(array) = list.as_array() {
        return Ok(array);
    }
    let object = list.as_object().ok_or_else(invalid)?;
    if !compact(root) || object.len() != 1 {
        return Err(invalid());
    }
    let (actual, name) = object
        .get("scope_ref")
        .and_then(Value::as_str)
        .and_then(|s| s.split_once('/'))
        .ok_or_else(invalid)?;
    if actual != kind
        || name.is_empty()
        || name.len() > 64
        || !name.as_bytes()[0].is_ascii_alphabetic()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(invalid());
    }
    root["scope_tables"][kind][name]
        .as_array()
        .ok_or_else(invalid)
}
pub(super) fn get(root: &Value, slot: List) -> Result<&Vec<Value>, Failure> {
    let (section, field) = slot.location();
    resolve(root, &root[section][field], slot.table().0)
}
pub(super) fn get_mut(root: &mut Value, slot: List) -> &mut Vec<Value> {
    let (section, field) = slot.location();
    if compact(root) {
        let (kind, mut name) = slot.table();
        if matches!(slot, List::Admitted) && root[section][field]["scope_ref"] == "sources/read" {
            name = "read";
        }
        root["scope_tables"][kind][name]
            .as_array_mut()
            .expect("owned typed table")
    } else {
        root[section][field].as_array_mut().expect("inline scope")
    }
}
pub(super) fn shared_admission(root: &Value) -> bool {
    compact(root) && root["examined_scope"]["admitted"]["scope_ref"] == "sources/read"
}
pub(super) fn closure(root: &mut Value) -> Result<(), Failure> {
    if !compact(root) {
        return Ok(());
    }
    let evidence = get(root, List::Admitted)?
        .iter()
        .map(|s| {
            json!(format!(
                "source:{}@{}",
                s["path"].as_str().expect("path"),
                s["sha256"].as_str().expect("hash")
            ))
        })
        .collect::<Vec<_>>();
    root["scope_tables"]["evidence"]["admitted"] = Value::Array(evidence);
    let sources = root["examined_scope"]["admitted"].clone();
    for domain in ["inventory", "supported_written_source"] {
        root["coverage"][domain]["predicate"]["sources"] = sources.clone();
        root["coverage"][domain]["evidence"] = reference("evidence", "admitted");
    }
    root["search_conclusion"]["predicate"]["sources"] = sources;
    root["search_conclusion"]["evidence"] = reference("evidence", "admitted");
    Ok(())
}
/// Each declared table is checked once. Referring fields borrow it without expansion.
pub(super) fn validate(root: &Value) -> Result<(u64, u64), Failure> {
    if !compact(root) {
        return Ok((0, 0));
    }
    if root["rule_version"] != 1 {
        return Err(invalid());
    }
    let tables = root["scope_tables"].as_object().ok_or_else(invalid)?;
    if tables.len() != 4 {
        return Err(invalid());
    }
    let (mut count, mut entries) = (0, 0);
    for kind in ["paths", "sources", "evidence", "currentness"] {
        for name in tables
            .get(kind)
            .and_then(Value::as_object)
            .ok_or_else(invalid)?
            .keys()
        {
            let handle = reference(kind, name);
            let items = resolve(root, &handle, kind)?;
            count += 1;
            entries += items.len() as u64;
            for item in items {
                let valid = match kind {
                    "paths" | "evidence" => item.is_string(),
                    "sources" => {
                        item.as_object().is_some_and(|o| o.len() == 2)
                            && item["path"].is_string()
                            && item["sha256"].as_str().is_some_and(|s| {
                                s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
                            })
                    }
                    _ => {
                        item.as_object().is_some_and(|o| o.len() == 4)
                            && item["component"].is_string()
                            && item["boundary"].is_string()
                            && item["state"].as_str().is_some_and(|s| {
                                matches!(
                                    s,
                                    "current"
                                        | "stale"
                                        | "incompatible"
                                        | "missing"
                                        | "unvalidated"
                                )
                            })
                            && (item["reason"].is_null() || item["reason"].is_string())
                    }
                };
                if !valid {
                    return Err(invalid());
                }
            }
        }
    }
    for slot in [
        List::Enumerated,
        List::Read,
        List::Admitted,
        List::Unexamined,
        List::Currentness,
    ] {
        get(root, slot)?;
    }
    for domain in [
        "inventory",
        "supported_written_source",
        "angular",
        "workspace",
    ] {
        resolve(
            root,
            &root["coverage"][domain]["predicate"]["sources"],
            "sources",
        )?;
        resolve(root, &root["coverage"][domain]["evidence"], "evidence")?;
    }
    resolve(
        root,
        &root["search_conclusion"]["predicate"]["sources"],
        "sources",
    )?;
    resolve(root, &root["search_conclusion"]["evidence"], "evidence")?;
    Ok((count, entries))
}

pub(super) fn work(root: &Value) -> (u64, u64) {
    let mut tables = 0;
    let mut entries = 0;
    if let Some(namespaces) = root["scope_tables"].as_object() {
        for ns in namespaces.values().filter_map(Value::as_object) {
            for items in ns.values().filter_map(Value::as_array) {
                tables += 1;
                entries += items.len() as u64;
            }
        }
    }
    (tables, entries)
}
pub(super) fn metered_work(root: &Value) -> Result<u64, Failure> {
    let (tables, entries) = work(root);
    entries
        .checked_mul(3)
        .and_then(|n| n.checked_add(tables))
        .and_then(|n| n.checked_add(15))
        .ok_or_else(invalid)
}
