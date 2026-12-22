//! Native annotation roles use the same reference rows as written compatibility.
use super::{
    AnnotationKind, JvmRoleRecipe, annotation_profile, native_role_slot, written_route_operands,
};
use crate::layers::meta::http::EndpointRecipe;
use crate::semantic_intelligence::{
    JvmAnnotationTarget,
    catalog::{Cardinality, Definition, Descriptor, Endpoint, HttpRoutePolicy, Output, Package, Plan},
};
use std::{num::NonZeroUsize, sync::OnceLock};

const HTTP_SLOT: &str = "spring-http:endpoint";

pub(super) fn written_http_recipe(name: &str) -> Option<&'static EndpointRecipe> {
    static RECIPES: OnceLock<std::collections::BTreeMap<&'static str, &'static EndpointRecipe>> =
        OnceLock::new();
    RECIPES.get_or_init(|| {
        let plan = native_http_plan();
        let artifact = &written_route_operands().artifact;
        annotation_profile()
            .iter()
            .filter_map(|(&name, row)| {
                let annotation = row.http_annotation?;
                let recipe = plan.written_http_endpoint_recipe(artifact, annotation, HTTP_SLOT)?;
                Some((name, recipe))
            })
            .collect()
    })
    .get(name)
    .copied()
}

fn native_http_plan() -> &'static Plan<String> {
    static PLAN: OnceLock<Plan<String>> = OnceLock::new();
    PLAN.get_or_init(|| {
        let operands = written_route_operands();
        let rules = annotation_profile()
            .iter()
            .filter_map(|(name, row)| {
                let annotation = row.http_annotation?;
                let AnnotationKind::Verb(method) = row.kind else {
                    return None;
                };
                Some(Definition {
                    id: (*name).to_owned(),
                    native_package: operands.artifact.clone(),
                    export: annotation.to_owned(),
                    descriptor: HTTP_SLOT.to_owned(),
                    descriptor_revision: 1,
                    claim: serde_json::json!({
                        "method": method,
                        "path_members": operands.path,
                        "allow_equal_path_aliases": operands.allow_equal_path_aliases,
                    })
                    .to_string(),
                    recognition: vec![Vec::new()],
                })
            })
            .collect();
        let domain = Package {
            schema: 1,
            operator_abi: 1,
            namespace: "http-domain".into(),
            revision: 1,
            http_domain: Some(HttpRoutePolicy::FixedSegments),
            descriptors: Vec::new(),
            rules: Vec::new(),
        };
        let package = Package {
            schema: 1,
            operator_abi: 1,
            namespace: "spring-http".into(),
            revision: 1,
            http_domain: None,
            descriptors: vec![Descriptor {
                name: HTTP_SLOT.to_owned(),
                revision: 1,
                output: Output::HttpEndpoint { domain_revision: 1 },
                subject: Endpoint::Declaration,
                cardinality: Cardinality::UniquePerSlot,
            }],
            rules,
        };
        Plan::compile([domain, package], NonZeroUsize::MIN, NonZeroUsize::MIN, |claim| {
            Some(claim.to_owned())
        })
        .expect("valid embedded Spring native HTTP profile")
    })
}

pub(super) fn written_role(name: &str) -> Option<JvmRoleRecipe> {
    static RECIPES: OnceLock<std::collections::BTreeMap<&'static str, JvmRoleRecipe>> = OnceLock::new();
    RECIPES.get_or_init(|| {
        let plan = native_role_plan();
        annotation_profile().iter().filter_map(|(&name, row)| {
            let native = row.native.as_ref()?;
            let recipe = plan.written_jvm_recipe(native.artifact, native.annotation, native.target)?;
            Some((name, *recipe))
        }).collect()
    }).get(name).copied()
}

pub(crate) fn native_role_plan() -> &'static Plan<String> {
    static PLAN: OnceLock<Plan<String>> = OnceLock::new();
    PLAN.get_or_init(|| {
        let descriptors = [
            JvmAnnotationTarget::Type,
            JvmAnnotationTarget::Method,
            JvmAnnotationTarget::Field,
        ]
        .into_iter()
        .map(|target| Descriptor {
            name: native_role_slot(target).to_owned(),
            revision: 1,
            output: Output::JvmAnnotationClassification(target),
            subject: Endpoint::Declaration,
            cardinality: Cardinality::UniquePerSlot,
        })
        .collect();
        let rules = annotation_profile()
            .iter()
            .filter_map(|(name, row)| {
                let native = row.native.as_ref()?;
                Some(Definition {
                    id: (*name).to_owned(),
                    native_package: native.artifact.to_owned(),
                    export: native.annotation.to_owned(),
                    descriptor: native_role_slot(native.target).to_owned(),
                    descriptor_revision: 1,
                    claim: serde_json::to_string(&JvmRoleRecipe {
                        role: row.kind,
                        projection: native.projection,
                    })
                    .expect("serializable annotation role recipe"),
                    recognition: vec![Vec::new()],
                })
            })
            .collect();
        let package = Package {
            schema: 1,
            operator_abi: 1,
            namespace: "spring".to_owned(),
            revision: 1,
            http_domain: None,
            descriptors,
            rules,
        };
        Plan::compile([package], NonZeroUsize::MIN, NonZeroUsize::MIN, |claim| {
            Some(claim.to_owned())
        })
        .expect("valid embedded Spring native role profile")
    })
}
