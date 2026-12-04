//! Protected, request-owned minimum envelope for explicitly selected representation 2.
use super::{Failure, Query, dto, response, scope_tables};
use crate::ir::source_observations::request_budget::{
    Cost, Permit, Request, Stop, response_capacity::ResponseCredit,
};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Default, Clone, Copy, serde::Serialize)]
pub(super) struct Progress {
    pub directory_entry_events: u64,
    pub eligible_source_paths_discovered: u64,
    pub source_snapshots_read: u64,
    pub source_snapshots_admitted: u64,
    pub discovered_source_paths_unexamined: u64,
    pub discovery_walk_complete: bool,
    pub lists_complete: bool,
}
pub(crate) struct Plan {
    fallback: Value,
    memory: Permit,
    credit: ResponseCredit,
    capacity: u64,
    transport_memory: Option<Permit>,
}
fn maximum_widths(value: &mut Value) {
    match value {
        Value::Number(_) => *value = json!(u64::MAX),
        Value::Array(a) => a.iter_mut().for_each(maximum_widths),
        Value::Object(o) => o.values_mut().for_each(maximum_widths),
        _ => {}
    }
}
fn qualify(value: &mut Value, count: u64) {
    value["response_completeness"] = json!({"state":"partial","qualifications_communicated":true,"closure_support_communicated":false});
    value["response_omissions"] = json!([{"reason":"Exact scope/support and semantic detail withheld for response capacity; internal validation does not communicate closure.","count":count,"affected":["request"]}]);
    value["failures"] = json!([dto::issue(
        "response_omitted",
        "response_preparation",
        "request",
        "Progress only; no source identity, currentness, closed scope or interpretation is established by counters."
    )]);
    value["matching_records"]["returned"] = json!(0);
    value["matching_records"]["withheld"] = value["matching_records"]["established"].clone();
    value["search_conclusion"]["state"] = json!(if value["matching_records"]["established"]
        .as_u64()
        .unwrap_or(0)
        > 0
    {
        "observed_not_returned"
    } else {
        "not_observed_unknown"
    });
}
impl Plan {
    pub(super) fn new(
        request: &Request,
        query: &Query,
        roots: &[PathBuf],
    ) -> Result<Self, Failure> {
        // This base envelope prepays the allocation before constructing the value.
        let memory = request.reserve_nested(
            Cost {
                retained_bytes: dto::base_cost(query, roots)?
                    .checked_mul(2)
                    .ok_or(Stop::RetainedBytes)?,
                ..Cost::default()
            },
            true,
        )?;
        let mut fallback = dto::base(request, query, roots, Some(Stop::ResponseBytes));
        scope_tables::initialize(&mut fallback, false);
        fallback["examined_scope"]["discovery_progress"] =
            serde_json::to_value(Progress::default()).expect("fixed counters");
        qualify(&mut fallback, u64::MAX);
        super::qualification_summary::append(
            &mut fallback,
            &[u64::MAX; super::qualification_summary::CODES.len()],
        );
        // Every possible distinct resource/cancellation code fits without arbitrary
        // diagnostic/path lists. Max-width counters also cover the final ledger.
        fallback["execution"]["stops"] = json!([
            dto::issue(
                "retained_bytes",
                "request",
                "request",
                "Resource stop preserved"
            ),
            dto::issue(
                "response_bytes",
                "response_preparation",
                "request",
                "Complete material scope/support cannot fit"
            )
        ]);
        maximum_widths(&mut fallback);
        let capacity = response::count(request, &fallback)?
            .checked_add(1024)
            .ok_or(Stop::ResponseBytes)?;
        let credit = request.response_capacity(capacity)?;
        let transport_memory = request.public_transport_memory(capacity)?;
        let _validation = request.reserve_nested(
            Cost {
                validation_checks: scope_tables::metered_work(&fallback)?,
                ..Cost::default()
            },
            true,
        )?;
        // Restore semantic/header fields; max widths were counting-only, no I/O.
        fallback = dto::base(request, query, roots, None);
        scope_tables::initialize(&mut fallback, false);
        fallback["examined_scope"]["discovery_progress"] =
            serde_json::to_value(Progress::default()).expect("fixed counters");
        Ok(Self {
            fallback,
            memory,
            credit,
            capacity,
            transport_memory,
        })
    }
    pub(super) fn finish(
        mut self,
        request: &Request,
        value: Value,
        reservations: Vec<Permit>,
        measurements: Value,
    ) -> Result<response::Output, Failure> {
        let qualification_counts = super::qualification_summary::count(&value)?;
        self.fallback["examined_scope"]["discovery_progress"] =
            value["examined_scope"]["discovery_progress"].clone();
        self.fallback["examined_scope"]["discovery_progress"]["lists_complete"] = json!(false);
        self.fallback["matching_records"] = value["matching_records"].clone();
        self.fallback["execution"] = value["execution"].clone();
        qualify(
            &mut self.fallback,
            value["examined_scope"]["discovery_progress"]["eligible_source_paths_discovered"]
                .as_u64()
                .unwrap_or(0),
        );
        let Self {
            mut fallback,
            memory,
            credit,
            capacity,
            transport_memory,
        } = self;
        // Other batch items' minimum credits remain protected throughout.
        credit.commit(0)?;
        match response::serialize(request, value, reservations, measurements.clone()) {
            Ok(output) => {
                drop(fallback);
                drop(memory);
                drop(transport_memory);
                Ok(output)
            }
            Err(Failure::Budget(stop @ (Stop::ResponseBytes | Stop::RetainedBytes))) => {
                super::qualification_summary::append(&mut fallback, &qualification_counts);
                let issue = dto::issue(
                    dto::stop_code(stop),
                    "response_preparation",
                    "request",
                    "Complete material scope/support cannot fit its response or retention allowance",
                );
                fallback["execution"]["stops"]
                    .as_array_mut()
                    .expect("stops")
                    .push(issue);
                let mut measurements = measurements;
                measurements["protected_fallback"] = json!(true);
                measurements["fallback_scope_validation_prepaid"] = json!(true);
                measurements["protected_response_bytes"] = json!(capacity);
                super::response_encoding::serialize_prepaid(
                    request,
                    fallback,
                    vec![memory],
                    measurements,
                    transport_memory,
                )
            }
            Err(error) => {
                drop(fallback);
                drop(memory);
                drop(transport_memory);
                Err(error)
            }
        }
    }
    pub(super) fn empty(
        self,
        request: &Request,
        stop: Stop,
        reservation: Permit,
    ) -> Result<response::Output, Failure> {
        let mut value = self.fallback.clone();
        value["execution"] = dto::execution(request, Some(stop));
        value["examined_scope"]["discovery_progress"] =
            serde_json::to_value(Progress::default()).expect("fixed counters");
        self.finish(
            request,
            value,
            vec![reservation],
            json!({"inventory_stopped":true}),
        )
    }
}
