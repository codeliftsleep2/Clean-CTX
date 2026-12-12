//! Operator-captured running-service action registrations for HTTP shadow.
use crate::{
    layers::meta::http::{Method, RouteShape},
    semantic_intelligence::candidates::BoundedBuckets,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, num::NonZeroUsize};

#[derive(Deserialize)]
struct Manifest {
    schema: u32,
    service: String,
    observed_endpoints: Option<usize>,
    service_image: Option<ServiceImage>,
    runtime: Option<RuntimeIdentity>,
    registrations: Vec<Registration>,
}

#[derive(Deserialize)]
struct ServiceImage {
    assembly_identity: String,
    assembly_hash: String,
    module_mvid: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
struct RuntimeIdentity {
    framework_description: String,
    mvc_assembly_identity: Option<String>,
    mvc_informational_version: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
struct Registration {
    operation: String,
    assembly_identity: String,
    assembly_hash: String,
    module_mvid: String,
    method_token: u32,
    http_methods: Vec<String>,
    route_template: Option<String>,
}

pub(super) struct Deployment {
    service: String,
    complete_registration_inventory: bool,
    service_image: Option<ServiceImage>,
    runtime: Option<RuntimeIdentity>,
    unbounded_methods: bool,
    by_operation: HashMap<String, Option<usize>>,
    registrations: Vec<Registration>,
    route_candidates: BoundedBuckets<(Method, Option<usize>), usize>,
}

#[derive(Debug, Serialize)]
pub(super) struct RegistrationWitness<'a> {
    service: &'a str,
    registration: &'a Registration,
    #[serde(skip_serializing_if = "Option::is_none")]
    runtime: Option<&'a RuntimeIdentity>,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ObservedRegistration {
    service: String,
    registration: Registration,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    runtime: Option<RuntimeIdentity>,
}

impl ObservedRegistration {
    pub(super) fn image_hash(&self) -> &str {
        &self.registration.assembly_hash
    }
}

impl RegistrationWitness<'_> {
    pub(super) fn to_observed(&self) -> ObservedRegistration {
        ObservedRegistration {
            service: self.service.to_owned(),
            registration: self.registration.clone(),
            runtime: self.runtime.cloned(),
        }
    }
}

fn route_shape(route: Option<&str>) -> RouteShape<'_> {
    route.map_or(RouteShape::Unqualified, RouteShape::from_runtime_template)
}

impl Deployment {
    pub(super) fn partition_revision(&self, key: (Method, Option<usize>)) -> Option<String> {
        let Ok(bucket) = self.route_candidates.get_scoped(&key) else {
            return Some("saturated".into());
        };
        let bucket = bucket.unwrap_or_default();
        let mut members = bucket
            .iter()
            .map(|index| serde_json::to_vec(&self.registrations[*index]))
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        members.sort_unstable();
        let bytes = serde_json::to_vec(&(&self.runtime, self.unbounded_methods, members)).ok()?;
        Some(crate::cache::content_hash(&bytes))
    }
    pub(super) fn decode(bytes: &[u8], bound: NonZeroUsize) -> Option<Self> {
        let manifest: Manifest = serde_json::from_slice(bytes).ok()?;
        if manifest.schema != 1 || manifest.service.trim().is_empty() {
            return None;
        }
        let complete_registration_inventory =
            manifest.observed_endpoints == Some(manifest.registrations.len());
        let mut by_operation = HashMap::new();
        let mut entries = Vec::new();
        let mut unbounded_methods = false;
        for (index, registration) in manifest.registrations.iter().enumerate() {
            if registration.operation.is_empty()
                || registration.assembly_identity.is_empty()
                || registration.assembly_hash.len() != 64
                || !registration
                    .assembly_hash
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit())
                || registration.module_mvid.is_empty()
                || registration.method_token >> 24 != 0x06
                || registration.method_token & 0x00ff_ffff == 0
            {
                return None;
            }
            by_operation
                .entry(registration.operation.clone())
                .and_modify(|item| *item = None)
                .or_insert(Some(index));
            unbounded_methods |= registration.http_methods.is_empty();
            let arity = route_shape(registration.route_template.as_deref()).arity();
            entries.extend(
                registration
                    .http_methods
                    .iter()
                    .filter_map(|token| Some(((Method::from_token(token)?, arity), index))),
            );
        }
        Some(Self {
            service: manifest.service,
            complete_registration_inventory,
            service_image: manifest.service_image,
            runtime: manifest.runtime,
            unbounded_methods,
            by_operation,
            registrations: manifest.registrations,
            route_candidates: BoundedBuckets::compile_scoped(entries, bound),
        })
    }

    pub(super) fn covers_registrations(&self) -> bool {
        self.complete_registration_inventory
    }

    pub(super) fn complete_for_image(&self, service: &str, identity: &str, hash: &str) -> bool {
        self.covers_registrations()
            && self.service == service
            && self.service_image.as_ref().is_some_and(|image| {
                !image.module_mvid.is_empty()
                    && image.assembly_identity == identity
                    && image.assembly_hash == hash
            })
    }

    pub(super) fn proves_operation(
        &self,
        service: &str,
        operation: &str,
        assembly_identity: &str,
        compiled_image_hash: &str,
        method: Method,
        source_route: &RouteShape<'_>,
    ) -> bool {
        service == self.service
            && self
                .by_operation
                .get(operation)
                .and_then(Option::as_ref)
                .is_some_and(|index| {
                    let registration = &self.registrations[*index];
                    registration.assembly_identity == assembly_identity
                        && registration.assembly_hash == compiled_image_hash
                        && registration
                            .http_methods
                            .iter()
                            .any(|token| Method::from_token(token) == Some(method))
                        && registration.route_template.as_deref().is_some_and(|route| {
                            matches!(source_route, RouteShape::Fixed(_))
                                && RouteShape::from_runtime_template(route) == *source_route
                        })
                })
    }

    /// Recover the exact reflected operation after its source and image proof
    /// have been checked by the caller.
    pub(super) fn unique_registration(
        &self,
        operation: &str,
        method: Method,
        path: &[&str],
    ) -> Option<RegistrationWitness<'_>> {
        if !self.unique_registered_route(operation, method, path) {
            return None;
        }
        let index = self.by_operation.get(operation)?.as_ref()?;
        Some(RegistrationWitness {
            service: &self.service,
            registration: &self.registrations[*index],
            runtime: self.runtime.as_ref(),
        })
    }

    pub(super) fn unique_registered_route(
        &self,
        operation: &str,
        method: Method,
        path: &[&str],
    ) -> bool {
        if !self.covers_registrations()
            || self.unbounded_methods
            || !matches!(self.route_candidates.get_scoped(&(method, None)), Ok(None))
        {
            return false;
        }
        let Ok(Some(candidates)) = self
            .route_candidates
            .get_scoped(&(method, Some(path.len())))
        else {
            return false;
        };
        let mut matches = candidates
            .iter()
            .map(|&index| &self.registrations[index])
            .filter(|registration| {
                route_shape(registration.route_template.as_deref()).may_match_runtime_path(path)
            });
        matches
            .next()
            .is_some_and(|registration| registration.operation == operation)
            && matches.next().is_none()
    }
}
