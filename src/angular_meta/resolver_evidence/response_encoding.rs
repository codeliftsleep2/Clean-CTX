//! Metered encoding and complete-record withholding, shared by both representations.
use super::Query;
use super::{
    Failure, dto,
    response::Output,
    scope_tables::{self, List},
};
use crate::ir::source_observations::request_budget::{Cost, Permit, Request, Stop};
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    path::PathBuf,
    time::Instant,
};
struct Counter<'a> {
    request: &'a Request,
    bytes: u64,
}
impl Write for Counter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.request
            .checkpoint_final()
            .map_err(|e| io::Error::other(format!("serialization: {e:?}")))?;
        self.bytes = self
            .bytes
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| io::Error::other("response overflow"))?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
pub(super) fn count(request: &Request, value: &Value) -> Result<u64, Failure> {
    let mut writer = Counter { request, bytes: 0 };
    serde_json::to_writer(&mut writer, value).map_err(|_| {
        Failure::Budget(request.snapshot().last_stop.unwrap_or(Stop::ResponseBytes))
    })?;
    Ok(writer.bytes)
}
pub(super) fn preflight(
    request: &Request,
    query: &Query,
    roots: &[PathBuf],
) -> Result<(), Failure> {
    let base = dto::base(request, query, roots, None);
    if count(request, &base)?
        .checked_add(512)
        .ok_or(Stop::ResponseBytes)?
        > request.response_available()
    {
        return Err(Failure::Budget(request.stop(Stop::ResponseBytes)));
    }
    Ok(())
}
pub(super) fn serialize(
    request: &Request,
    value: Value,
    reservations: Vec<Permit>,
    measurements: Value,
) -> Result<Output, Failure> {
    serialize_prepaid(request, value, reservations, measurements, None)
}
pub(super) fn serialize_prepaid(
    request: &Request,
    mut value: Value,
    mut reservations: Vec<Permit>,
    mut measurements: Value,
    prepaid_transport: Option<Permit>,
) -> Result<Output, Failure> {
    let started = Instant::now();
    request.checkpoint_final()?;
    let _quantum = request.reserve_finalization(Cost::default())?;
    let previous_stops = if scope_tables::compact(&value) {
        value["execution"]["stops"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    } else {
        vec![]
    };
    value["execution"] = dto::execution(request, request.snapshot().last_stop);
    for stop in previous_stops {
        if !value["execution"]["stops"]
            .as_array()
            .expect("stops")
            .iter()
            .any(|s| s["code"] == stop["code"])
        {
            value["execution"]["stops"]
                .as_array_mut()
                .expect("stops")
                .push(stop);
        }
    }
    if measurements["source_completed_after_stop"]
        .as_u64()
        .unwrap_or(0)
        > 0
    {
        value["execution"]["completed_after_stop"].as_array_mut().expect("array").push(json!({"stage":"source_capture","elapsed_ms":request.snapshot().elapsed.as_millis(),"charged_bytes":request.snapshot().used.source_bytes}));
    }
    let available = request.response_available();
    let required = count(request, &value)?
        .checked_add(512)
        .ok_or(Stop::ResponseBytes)?;
    if required > available {
        let mut removed = 0u64;
        let mut saved = 0u64;
        while saved < required.saturating_sub(available).saturating_add(2048) {
            let Some(record) = value["observations"].as_array_mut().expect("array").pop() else {
                break;
            };
            saved = saved
                .checked_add(count(request, &record)?)
                .ok_or(Stop::ResponseBytes)?;
            let id = record["id"].as_str().expect("id");
            let mut removed_ids = vec![id.to_string()];
            for f in value["failures"].as_array().expect("array") {
                if f["affected"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|x| x == id))
                {
                    removed_ids.extend(
                        f["affected"]
                            .as_array()
                            .expect("array")
                            .iter()
                            .filter_map(|x| x.as_str())
                            .filter(|s| s.starts_with("attempt:"))
                            .map(str::to_owned),
                    );
                }
            }
            for field in ["direct_evidence", "interpretations"] {
                let mut keep = Vec::new();
                for child in value[field].as_array_mut().expect("array").drain(..) {
                    if child["source_claim"] == id {
                        removed_ids.push(child["id"].as_str().expect("id").to_string());
                        saved = saved
                            .checked_add(count(request, &child)?)
                            .ok_or(Stop::ResponseBytes)?;
                    } else {
                        keep.push(child);
                    }
                }
                value[field] = Value::Array(keep);
            }
            scope_tables::get_mut(&mut value, List::Currentness)
                .retain(|c| !removed_ids.iter().any(|id| c["component"] == id.as_str()));
            value["failures"]
                .as_array_mut()
                .expect("array")
                .retain(|f| {
                    !f["affected"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|item| item.as_str() == Some(id)))
                });
            removed += 1;
        }
        if removed > 0 {
            let returned = value["observations"].as_array().expect("array").len();
            value["matching_records"]["returned"] = json!(returned);
            value["matching_records"]["withheld"] = json!(removed);
            value["response_completeness"]["state"] = json!("partial");
            value["response_omissions"] = json!([{"reason":"response capacity; complete matching records withheld","count":removed,"affected":["request"]}]);
            if returned == 0 {
                value["search_conclusion"]["state"] = json!("observed_not_returned");
            }
        }
    }
    let size = count(request, &value)?
        .checked_add(512)
        .ok_or(Stop::ResponseBytes)?;
    if size > available {
        return Err(Failure::Budget(request.stop(Stop::ResponseBytes)));
    }
    // Reserve actual body-derived public buffers while Plan still owns its
    // independent minimum. Retention denial can then take the protected path.
    let transport_memory = match prepaid_transport {
        Some(permit) => Some(permit),
        None => request.public_transport_memory(size)?,
    };
    measurements["public_buffer_reservation"] =
        serde_json::json!(transport_memory.as_ref().map_or(0, Permit::reserved_bytes));
    // Base/source/support DTO envelopes already own tree, lookup and encoded
    // buffer capacity. Keep those permits through Output; do not double charge.
    let permit = request.reserve_nested(
        Cost {
            response_bytes: size,
            ..Cost::default()
        },
        true,
    )?;
    let stops = if scope_tables::compact(&value) {
        value["execution"]["stops"].clone()
    } else {
        Value::Null
    };
    let completed = value["execution"]["completed_after_stop"].clone();
    value["execution"] = dto::execution(request, request.snapshot().last_stop);
    value["execution"]["completed_after_stop"] = completed;
    if !stops.is_null() {
        value["execution"]["stops"] = stops;
        if value["execution"]["stops"]
            .as_array()
            .expect("stops")
            .iter()
            .any(|s| s["code"] == "cancelled")
        {
            value["execution"]["state"] = json!("cancelled");
        }
    }
    if value["matching_records"]["withheld"].as_u64().unwrap_or(0) > 0 {
        if !scope_tables::compact(&value)
            || !value["execution"]["stops"]
                .as_array()
                .expect("stops")
                .iter()
                .any(|s| s["code"] == "cancelled")
        {
            value["execution"]["state"] = json!("exhausted");
        }
        value["execution"]["stops"]
            .as_array_mut()
            .expect("array")
            .push(dto::issue(
                "response_bytes",
                "response_preparation",
                "request",
                "complete records withheld",
            ));
    }
    if scope_tables::compact(&value) && measurements["fallback_scope_validation_prepaid"] != true {
        let _table_work = request.reserve_nested(
            Cost {
                validation_checks: scope_tables::metered_work(&value)?,
                ..Cost::default()
            },
            true,
        )?;
    }
    let validation_started = Instant::now();
    let dto = dto::OwnedDto::checked(value)?;
    if scope_tables::compact(dto.value()) {
        let (tables, entries) = dto.scope_validation_work();
        measurements["scope_validation_tables"] = json!(tables);
        measurements["scope_validation_entries"] = json!(entries);
        measurements["scope_reference_validation_us"] =
            json!(validation_started.elapsed().as_micros());
    }
    let mut bytes = Vec::with_capacity(
        usize::try_from(size).map_err(|_| Failure::Budget(Stop::ResponseBytes))?,
    );
    serde_json::to_writer(&mut bytes, dto.value())
        .map_err(|e| Failure::Integrity(e.to_string()))?;
    if bytes.len() as u64 > size {
        return Err(Failure::Budget(request.stop(Stop::ResponseBytes)));
    }
    request.checkpoint_final()?;
    measurements["serialization_us"] = json!(started.elapsed().as_micros());
    measurements["response_bytes"] = json!(bytes.len());
    measurements["deadline_overshoot_us"] =
        json!(request.snapshot().deadline_overshoot.as_micros());
    reservations.push(permit);
    Ok(Output {
        dto,
        bytes,
        measurements,
        _reservations: reservations,
        transport_memory,
    })
}
