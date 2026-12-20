//! Native annotation roles use the same reference rows as written compatibility.
use super::{JvmRoleRecipe, annotation_profile, native_role_slot};
use crate::semantic_intelligence::{
    JvmAnnotationTarget,
    catalog::{Cardinality, Definition, Descriptor, Endpoint, Output, Package, Plan},
};
use std::{num::NonZeroUsize, sync::OnceLock};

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
