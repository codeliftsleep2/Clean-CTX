//! Shared catalog compilation and native applicability for route field selectors.
use crate::ir::typescript_resolution::{DeclarationId, TypeScriptAuthority};
use crate::semantic_intelligence::{
    catalog::{Atom, Cardinality, Definition, Descriptor, Endpoint, Output, Package, Plan},
    recognition::Evidence,
};
use std::num::NonZeroUsize;

pub(super) fn package(rows: impl IntoIterator<Item = (&'static str, &'static str, Output, &'static str)>) -> Package {
    let (package, export) = super::bootstrap_references::route_type();
    let (descriptors, rules) = rows.into_iter().map(|(id, slot, output, field)| {
        (Descriptor {
            name: slot.into(), revision: 1, output, subject: Endpoint::Declaration,
            cardinality: Cardinality::UniquePerSlot,
        }, Definition {
            id: id.into(), native_package: package.into(), export: export.into(),
            descriptor: slot.into(), descriptor_revision: 1, claim: field.into(),
            recognition: vec![Vec::new()],
        })
    }).unzip();
    Package { schema: 1, operator_abi: 1, namespace: "angular".into(), revision: 1, http_domain: None, descriptors, rules }
}

pub(super) fn compile(package: Package) -> Plan<String> {
    let candidates = NonZeroUsize::new(package.rules.len()).expect("embedded route field rules");
    Plan::compile([package], candidates, NonZeroUsize::MIN, |claim| Some(claim.to_owned()))
        .expect("valid embedded route field profile")
}

pub(super) fn selected_field<'a>(
    authority: &TypeScriptAuthority,
    route_type: &DeclarationId,
    plan: &'a Plan<String>,
    slot: &str,
    output: Output,
) -> Option<&'a str> {
    let (package, _) = super::bootstrap_references::route_type();
    let mut applicability = crate::semantic_intelligence::typescript::package_applicability(authority, route_type, package);
    selected_field_with(plan, slot, output, &mut applicability)
}

pub(super) fn selected_field_with<'a>(
    plan: &'a Plan<String>,
    slot: &str,
    output: Output,
    applicability: &mut impl FnMut(Option<&str>) -> Evidence,
) -> Option<&'a str> {
    let (package, export) = super::bootstrap_references::route_type();
    let claim = plan.resolve(package, export, slot, output, |atom| match atom {
        // Shared route ownership already proves the exact public Routes type.
        Atom::PackageExport => Evidence::Proved,
        Atom::ExactVersion(version) => applicability(Some(version)),
        _ => Evidence::Unknown,
    }).ok()?;
    Some(claim.primary.claim.as_str())
}
