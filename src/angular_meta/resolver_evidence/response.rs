//! Serving-boundary validation, predicate reconciliation and bounded owned serialization.
use super::{
    Failure, Prepared, Query, WorkResult, claims, dto,
    scope_tables::{self, List},
};
use crate::ir::source_observations::{
    Relevance, bounded,
    request_budget::{Cost, Permit, Request, Stop},
};
use serde_json::{Value, json};
use std::{path::PathBuf, time::Instant};

pub(super) use super::response_encoding::{count, preflight, serialize};
pub struct Output {
    pub(super) dto: dto::OwnedDto,
    pub(super) bytes: Vec<u8>,
    pub(super) measurements: Value,
    pub(super) _reservations: Vec<Permit>,
    pub(super) transport_memory: Option<Permit>,
}
impl Output {
    pub fn dto(&self) -> &dto::OwnedDto {
        &self.dto
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    #[cfg(feature = "resolver_evidence_v2")]
    pub(crate) fn into_public(self) -> (Value, Vec<Permit>, Option<Permit>) {
        (
            self.dto.into_value(),
            self._reservations,
            self.transport_memory,
        )
    }
    pub fn measurements(&self) -> &Value {
        &self.measurements
    }
}
fn current(
    value: crate::ir::source_observations::request_budget::Reserved<bool>,
) -> Result<bool, Failure> {
    if let Some(stop) = value.completed_after_stop {
        return Err(Failure::Budget(stop));
    }
    Ok(*value.value())
}
pub(super) fn empty(
    request: &Request,
    query: &Query,
    roots: &[PathBuf],
    stop: Stop,
    reservation: Permit,
    compact: Option<super::compact_response::Plan>,
) -> Result<Output, Failure> {
    if let Some(plan) = compact {
        return plan.empty(request, stop, reservation);
    }
    serialize(
        request,
        dto::base(request, query, roots, Some(stop)),
        vec![reservation],
        json!({"inventory_stopped":true}),
    )
}
pub(super) fn finish(
    request: &Request,
    query: &Query,
    work: WorkResult,
) -> Result<Output, Failure> {
    let WorkResult {
        mut inventory,
        sources,
        failures,
        stopped,
        mut timings,
        base_reservation,
        compact,
        mut progress,
    } = work;
    let validation_time = Instant::now();
    let mut boundary = bounded::Boundary::new(request);
    let mut reservations = vec![base_reservation];
    reservations.append(&mut inventory.dto_reservations);
    timings.insert("inventory_retention".into(), json!(inventory.accounting));
    let mut source_current = Vec::with_capacity(sources.len());
    for source in &sources {
        source_current.push(super::super::validated(
            boundary.pre_reserved(bounded::witnesses(&source.source)),
        ));
    }
    let inventory_current = inventory.proof_ready
        && match boundary.pre_reserved(&inventory.witnesses) {
            Ok(result) => current(result)?,
            Err(_) => false,
        };
    request.checkpoint_final()?;
    let mut value = dto::base(request, query, &inventory.roots, stopped);
    if compact.is_some() {
        scope_tables::initialize(
            &mut value,
            source_current
                .iter()
                .all(|s| *s == super::super::Validation::Current),
        );
    }
    progress.source_snapshots_admitted = source_current
        .iter()
        .filter(|s| **s == super::super::Validation::Current)
        .count() as u64;
    if !inventory_current {
        value["failures"]
            .as_array_mut()
            .expect("array")
            .push(dto::issue(
            "inventory_incomplete",
            "inventory_validation",
            "request",
            "inventory currentness could not be established; source claims validate independently",
        ));
    }
    value["examined_scope"]["inventory_omissions"] = json!(
        inventory
            .omissions
            .iter()
            .map(|detail| dto::issue("inventory_incomplete", "inventory", "request", detail))
            .collect::<Vec<_>>()
    );
    *scope_tables::get_mut(&mut value, List::Enumerated) =
        inventory.files.iter().map(|p| json!(p)).collect();
    value["examined_scope"]["excluded"] = json!(
        inventory
            .excluded
            .iter()
            .map(|(p, r)| json!({"path":p,"reason":r}))
            .collect::<Vec<_>>()
    );
    value["examined_scope"]["unexamined_count_known"] = json!(inventory.complete);
    for failure in failures {
        value["failures"]
            .as_array_mut()
            .expect("array")
            .push(dto::issue(
                "inventory_incomplete",
                "source_acquisition",
                "request",
                failure,
            ));
    }
    let mut complete = inventory.complete
        && inventory_current
        && sources.len() == inventory.files.len()
        && !sources.is_empty();
    let mut irrelevant = 0u64;
    let mut potential = 0u64;
    let mut direct = 0u64;
    // Validate every independently owned source before optional proof work can
    // consume remaining validation capacity. Credits were reserved before expansion.
    for (source_index, source) in sources.into_iter().enumerate() {
        reservations.push(source.dto_reservation);
        let source_id = dto::source_id(source.source.source(), source.source.source_hash());
        let identity = dto::source(source.source.source(), source.source.source_hash());
        scope_tables::get_mut(&mut value, List::Read).push(identity.clone());
        let state = source_current[source_index];
        let valid = state == super::super::Validation::Current;
        scope_tables::get_mut(&mut value, List::Currentness)
            .push(dto::validation(&source_id, state));
        if !valid {
            complete = false;
            value["failures"]
                .as_array_mut()
                .expect("array")
                .push(dto::issue(
                    if state == super::super::Validation::Stale {
                        "source_changed"
                    } else {
                        "unvalidated"
                    },
                    "serving_boundary",
                    &source_id,
                    format!("source currentness: {state:?}"),
                ));
            continue;
        }
        if !scope_tables::shared_admission(&value) {
            scope_tables::get_mut(&mut value, List::Admitted).push(identity);
        }
        if !bounded::scan_complete(&source.source) {
            complete = false;
            if let Some(stop) = bounded::scan_stop(&source.source) {
                value["coverage"]["supported_written_source"]["omissions"]
                    .as_array_mut()
                    .expect("array")
                    .push(dto::issue(
                        dto::stop_code(stop),
                        "source_traversal",
                        &source_id,
                        "source AST examination stopped; written observations remain lower bound",
                    ));
            }
        }
        for omission in source.source.omissions() {
            match omission.relevance {
                Some(Relevance::Irrelevant) => {
                    irrelevant += 1;
                    continue;
                }
                Some(Relevance::Potential) => potential += 1,
                Some(Relevance::Direct) => direct += 1,
                None => {}
            }
            complete = false;
            value["coverage"]["supported_written_source"]["omissions"]
                .as_array_mut()
                .expect("array")
                .push(dto::issue(
                    "unsupported_container",
                    "written_source_scan",
                    &source_id,
                    format!(
                        "{} at {}..{}",
                        omission.reason.public_detail(),
                        omission.span.start,
                        omission.span.end
                    ),
                ));
        }
        for support in source.support {
            let mut bytes = 0u64;
            for proof in [
                support.direct.as_ref().ok(),
                support.role.as_ref().ok().map(|r| r.evidence()),
            ]
            .into_iter()
            .flatten()
            {
                bytes = bytes
                    .checked_add(
                        proof
                            .retained_estimate()
                            .checked_mul(16)
                            .ok_or(Stop::RetainedBytes)?,
                    )
                    .ok_or(Stop::RetainedBytes)?;
            }
            let credit = if bytes == 0 {
                Ok(None)
            } else {
                request
                    .reserve_nested(
                        Cost {
                            retained_bytes: bytes,
                            ..Cost::default()
                        },
                        false,
                    )
                    .map(Some)
            };
            let (direct, direct_error) = match support.direct {
                Ok(e) => (Some(e), None),
                Err(e) => (None, Some(e)),
            };
            let (role, role_error) = match support.role {
                Ok(e) => (Some(e), None),
                Err(e) => (None, Some(e)),
            };
            let (direct, role, direct_error, role_error) = match credit {
                Ok(permit) => {
                    if let Some(permit) = permit {
                        reservations.push(permit);
                    }
                    (direct, role, direct_error, role_error)
                }
                Err(stop) => (
                    None,
                    None,
                    Some(crate::ir::source_observations::direct_identity::Obligation::Budget(stop)),
                    Some(crate::ir::source_observations::direct_identity::Obligation::Budget(stop)),
                ),
            };
            let prepared =
                Prepared::admit_at(&mut boundary, &source.source, support.index, direct, role);
            let mut errors = Vec::new();
            if let Some(e) = &direct_error {
                errors.push(("direct_support", e));
            }
            if let Some(e) = &role_error {
                errors.push(("angular_role", e));
            }
            claims::append(
                &mut value,
                &prepared,
                &inventory.roots,
                source_index,
                support.index,
                &errors,
            )?;
        }
    }
    if scope_tables::compact(&value) {
        let mut unexamined = Vec::new();
        let read = scope_tables::get(&value, List::Read)?;
        let mut next = 0;
        for file in &inventory.files {
            if read
                .get(next)
                .is_some_and(|s| s["path"].as_str() == file.to_str())
            {
                next += 1;
            } else {
                unexamined.push(json!(file));
            }
        }
        *scope_tables::get_mut(&mut value, List::Unexamined) = unexamined;
    } else {
        for file in &inventory.files {
            if !scope_tables::get(&value, List::Read)?
                .iter()
                .any(|s| s["path"].as_str() == file.to_str())
            {
                scope_tables::get_mut(&mut value, List::Unexamined).push(json!(file));
            }
        }
    }
    let (identities, refs) = if scope_tables::compact(&value) {
        scope_tables::closure(&mut value)?;
        (
            value["examined_scope"]["admitted"].clone(),
            scope_tables::reference("evidence", "admitted"),
        )
    } else {
        let identities = value["examined_scope"]["admitted"].clone();
        let refs = identities
            .as_array()
            .expect("array")
            .iter()
            .map(|s| {
                json!(format!(
                    "source:{}@{}",
                    s["path"].as_str().expect("path"),
                    s["sha256"].as_str().expect("hash")
                ))
            })
            .collect::<Vec<_>>();
        (identities, json!(refs))
    };
    for (domain, closed) in [
        ("inventory", inventory.complete && inventory_current),
        ("supported_written_source", complete),
    ] {
        value["coverage"][domain]["state"] = json!(if closed { "closed" } else { "open" });
        value["coverage"][domain]["predicate"]["sources"] = identities.clone();
        value["coverage"][domain]["evidence"] = refs.clone();
    }
    value["response_completeness"]["closure_support_communicated"] = json!(complete);
    let count = value["observations"].as_array().expect("array").len() as u64;
    value["matching_records"]["established"] = json!(count);
    value["matching_records"]["returned"] = json!(count);
    value["search_conclusion"]["state"] = json!(if count > 0 {
        "observed"
    } else if complete {
        "absent_within_closed_predicate"
    } else {
        "not_observed_unknown"
    });
    value["search_conclusion"]["predicate"] =
        dto::predicate(query, identities, "supported_written_mapping");
    value["search_conclusion"]["evidence"] = refs;
    if compact.is_some() {
        value["examined_scope"]["discovery_progress"] =
            serde_json::to_value(progress).expect("fixed counters");
        let (tables, entries) = scope_tables::work(&value);
        timings.insert("scope_tables".into(), json!(tables));
        timings.insert("scope_table_entries".into(), json!(entries));
    }
    timings.insert(
        "omission_relevance".into(),
        json!({
            "provably_irrelevant": irrelevant,
            "potentially_relevant": potential,
            "directly_relevant": direct,
        }),
    );
    timings.insert(
        "serving_validation_and_dto_us".into(),
        json!(validation_time.elapsed().as_micros()),
    );
    timings.insert(
        "serving_validation_us".into(),
        json!(boundary.elapsed().as_micros()),
    );
    timings.insert(
        "dto_construction_and_reconciliation_us".into(),
        json!(
            validation_time
                .elapsed()
                .saturating_sub(boundary.elapsed())
                .as_micros()
        ),
    );
    drop(boundary);
    drop(inventory);
    if let Some(plan) = compact {
        plan.finish(request, value, reservations, Value::Object(timings))
    } else {
        serialize(request, value, reservations, Value::Object(timings))
    }
}
