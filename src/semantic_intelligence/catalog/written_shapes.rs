//! Compiled written form-shape definitions. Selection pins knowledge only;
//! source ownership, native binding and operand qualification remain with
//! the existing Reactive Forms and Formly evidence producers.
use super::{Cardinality, Definition, Descriptor, Endpoint, Error, Evidence, Output, Package, Plan};
use crate::angular_meta::{formly, ngrx::factory_profile, reactive_forms};
use std::{collections::BTreeMap, num::NonZeroUsize, sync::OnceLock};

const WRITTEN_SHAPE_AUTHORITY: &str = "typescript:written-form-shape";
const REACTIVE_SLOT: &str = "angular:reactive-forms-shape";
const FORMLY_SLOT: &str = "angular:formly-shape";
const NGRX_SLOT: &str = "ngrx:factory-shape";
const WRITTEN_NGRX_AUTHORITY: &str = "typescript:written-ngrx-factory";

fn slot(output: Output) -> Option<&'static str> {
    match output {
        Output::ReactiveFormsShape => Some(REACTIVE_SLOT),
        Output::FormlyShape => Some(FORMLY_SLOT),
        Output::NgRxFactoryShape => Some(NGRX_SLOT),
        _ => None,
    }
}

pub(super) fn descriptor_matches(output: Output, name: &str) -> bool {
    slot(output) == Some(name)
}

#[derive(Default)]
pub(super) struct WrittenShapeDefinitions {
    reactive: BTreeMap<String, reactive_forms::profile::Profile>,
    formly: BTreeMap<String, formly::profile::Profile>,
    ngrx: BTreeMap<String, factory_profile::Profile>,
    packages: [Option<String>; 2],
    #[cfg(feature = "angular")]
    versioned: [bool; 2],
}

impl WrittenShapeDefinitions {
    pub(super) fn compile_rule(&mut self, output: Output, rule: &mut Definition) -> Result<(), Error> {
        let slot = slot(output).ok_or(Error::InvalidDescriptor)?;
        if output == Output::NgRxFactoryShape {
            if rule.native_package != WRITTEN_NGRX_AUTHORITY || rule.export != slot
                || rule.recognition.iter().any(|clause| !clause.is_empty()) {
                return Err(Error::InvalidRule);
            }
            let profile = factory_profile::Profile::compile(&rule.claim).ok_or(Error::InvalidRule)?;
            rule.claim = normalize_claim(&rule.claim, false)?;
            self.ngrx.entry(rule.claim.clone()).or_insert(profile);
            return Ok(());
        }
        // These rules select an applicable presentation plan. They do not
        // represent a resolved package export or any source occurrence.
        if rule.native_package != WRITTEN_SHAPE_AUTHORITY
            || rule.export != slot
            || rule.recognition.iter().flatten().any(|condition| !matches!(condition.atom, super::Atom::ExactVersion(_)))
        {
            return Err(Error::InvalidRule);
        }
        match output {
            Output::ReactiveFormsShape => {
                let profile = reactive_forms::profile::Profile::compile(&rule.claim)
                    .ok_or(Error::InvalidRule)?;
                self.note_package(0, profile.package(), rule)?;
                rule.claim = normalize_claim(&rule.claim, true)?;
                self.reactive.entry(rule.claim.clone()).or_insert(profile);
            }
            Output::FormlyShape => {
                let profile = formly::profile::Profile::compile(&rule.claim)
                    .ok_or(Error::InvalidRule)?;
                self.note_package(1, profile.package(), rule)?;
                rule.claim = normalize_claim(&rule.claim, false)?;
                self.formly.entry(rule.claim.clone()).or_insert(profile);
            }
            _ => return Err(Error::InvalidDescriptor),
        }
        Ok(())
    }

    fn note_package(&mut self, index: usize, package: &str, rule: &Definition) -> Result<(), Error> {
        // A shape slot owns one package identity. Version alternatives are
        // candidate rules for that identity, never an unrelated package's version.
        if self.packages[index].get_or_insert_with(|| package.to_owned()).as_str() != package {
            return Err(Error::InvalidRule);
        }
        #[cfg(feature = "angular")]
        { self.versioned[index] |= rule.recognition.iter().any(|clause| !clause.is_empty()); }
        #[cfg(not(feature = "angular"))]
        let _ = rule;
        Ok(())
    }
}

/// The typed compiler checks duplicates and required operands before this
/// canonicalization. Definition row order has no interpretation semantics.
fn normalize_claim(claim: &str, reactive: bool) -> Result<String, Error> {
    let mut value: serde_json::Value = serde_json::from_str(claim).map_err(|_| Error::InvalidRule)?;
    let rows = if reactive {
        value.get_mut("apis").and_then(serde_json::Value::as_array_mut)
    } else {
        value.as_array_mut()
    }
    .ok_or(Error::InvalidRule)?;
    rows.sort_unstable_by(|left, right| left["name"].as_str().cmp(&right["name"].as_str()));
    serde_json::to_string(&value).map_err(|_| Error::InvalidRule)
}

impl Plan<String> {
    #[cfg(feature = "angular")]
    pub(crate) fn form_shape_enrollment(&self) -> [bool; 2] {
        [
            self.definition_revision(REACTIVE_SLOT, Output::ReactiveFormsShape).is_some(),
            self.definition_revision(FORMLY_SLOT, Output::FormlyShape).is_some(),
        ]
    }

    fn written_shape_claim(&self, output: Output, observed_version: Option<&str>) -> Option<&str> {
        let slot = slot(output)?;
        if self.outputs.get(slot) != Some(&output) {
            return None;
        }
        let authority = if output == Output::NgRxFactoryShape { WRITTEN_NGRX_AUTHORITY } else { WRITTEN_SHAPE_AUTHORITY };
        let resolved = self.packages.get(authority)?
            .resolve_unique(slot, slot, move || Ok(move |atom: &super::Atom| match (atom, observed_version) {
                (super::Atom::ExactVersion(required), Some(actual)) if required == actual => Evidence::Proved,
                (super::Atom::ExactVersion(_), Some(_)) => Evidence::Disproved,
                _ => Evidence::Unknown,
            })).ok()?;
        Some(resolved.primary.claim.as_str())
    }

    pub(crate) fn reactive_forms_profile(&self) -> Option<&reactive_forms::profile::Profile> {
        self.reactive_forms_profile_for(None)
    }

    pub(crate) fn formly_profile(&self) -> Option<&formly::profile::Profile> {
        self.formly_profile_for(None)
    }

    pub(crate) fn reactive_forms_profile_for(&self, version: Option<&str>) -> Option<&reactive_forms::profile::Profile> {
        self.form_shapes.reactive.get(self.written_shape_claim(Output::ReactiveFormsShape, version)?)
    }

    pub(crate) fn formly_profile_for(&self, version: Option<&str>) -> Option<&formly::profile::Profile> {
        self.form_shapes.formly.get(self.written_shape_claim(Output::FormlyShape, version)?)
    }

    pub(crate) fn ngrx_factory_profile(&self) -> Option<&factory_profile::Profile> {
        self.form_shapes.ngrx.get(self.written_shape_claim(Output::NgRxFactoryShape, None)?)
    }

    #[cfg(feature = "angular")]
    pub(crate) fn ngrx_factory_revision(&self) -> Option<super::ClassificationRevision> {
        self.definition_revision(NGRX_SLOT, Output::NgRxFactoryShape)
    }

    #[cfg(feature = "angular")]
    pub(crate) fn form_shape_version_packages(&self) -> [Option<&str>; 2] {
        std::array::from_fn(|index| self.form_shapes.packages[index].as_deref()
            .filter(|_| self.form_shapes.versioned[index]))
    }
}

/// Extend the existing Angular projection identity with each applicable
/// shape definition, including an enrolled empty descriptor after removal.
#[cfg(feature = "angular")]
pub(crate) fn compatibility_digest(
    base: [u8; 32],
    enrolled: [bool; 2],
    ngrx_enrolled: bool,
    installed: Option<&Plan<String>>,
) -> Option<[u8; 32]> {
    use sha2::{Digest, Sha256};
    let embedded = embedded_plan();
    let mut digest = Sha256::new();
    digest.update(b"angular-projection-with-written-shapes-v2");
    digest.update(base);
    for ((slot, output), is_enrolled) in [
        (REACTIVE_SLOT, Output::ReactiveFormsShape),
        (FORMLY_SLOT, Output::FormlyShape),
    ].into_iter().zip(enrolled) {
        let plan = if is_enrolled { installed? } else { embedded };
        digest.update([u8::from(is_enrolled)]);
        digest.update(plan.definition_revision(slot, output)?.digest);
    }
    let ngrx = if ngrx_enrolled { installed? } else { embedded_ngrx_plan() };
    digest.update([u8::from(ngrx_enrolled)]);
    digest.update(ngrx.ngrx_factory_revision()?.digest);
    Some(digest.finalize().into())
}

pub(crate) fn embedded_package() -> Package {
    let definitions = [
        (Output::ReactiveFormsShape, REACTIVE_SLOT, include_str!("../../angular_meta/reactive-forms-reference.json")),
        (Output::FormlyShape, FORMLY_SLOT, include_str!("../../angular_meta/formly-reference.json")),
    ];
    Package {
        schema: 1,
        operator_abi: 1,
        namespace: "angular".to_owned(),
        revision: 1,
        http_domain: None,
        descriptors: definitions.iter().map(|(output, slot, _)| Descriptor {
            name: (*slot).to_owned(),
            revision: 1,
            output: *output,
            subject: Endpoint::Declaration,
            cardinality: Cardinality::UniquePerSlot,
        }).collect(),
        rules: definitions.into_iter().map(|(_, slot, claim)| Definition {
            id: slot.to_owned(),
            native_package: WRITTEN_SHAPE_AUTHORITY.to_owned(),
            export: slot.to_owned(),
            descriptor: slot.to_owned(),
            descriptor_revision: 1,
            claim: claim.to_owned(),
            recognition: vec![Vec::new()],
        }).collect(),
    }
}

pub(crate) fn embedded_plan() -> &'static Plan<String> {
    static PLAN: OnceLock<Plan<String>> = OnceLock::new();
    PLAN.get_or_init(|| Plan::compile(
        [embedded_package()], NonZeroUsize::MIN, NonZeroUsize::MIN, |claim| Some(claim.to_owned()),
    ).expect("valid embedded written form-shape profiles"))
}

pub(crate) fn embedded_ngrx_package() -> Package {
    Package {
        schema: 1,
        operator_abi: 1,
        namespace: "ngrx".to_owned(),
        revision: 1,
        http_domain: None,
        descriptors: vec![Descriptor {
            name: NGRX_SLOT.to_owned(), revision: 1, output: Output::NgRxFactoryShape,
            subject: Endpoint::Declaration, cardinality: Cardinality::UniquePerSlot,
        }],
        rules: vec![Definition {
            id: NGRX_SLOT.to_owned(), native_package: WRITTEN_NGRX_AUTHORITY.to_owned(),
            export: NGRX_SLOT.to_owned(), descriptor: NGRX_SLOT.to_owned(), descriptor_revision: 1,
            claim: include_str!("../../angular_meta/ngrx/factory-reference.json").to_owned(),
            recognition: vec![Vec::new()],
        }],
    }
}

pub(crate) fn embedded_ngrx_plan() -> &'static Plan<String> {
    static PLAN: OnceLock<Plan<String>> = OnceLock::new();
    PLAN.get_or_init(|| Plan::compile(
        [embedded_ngrx_package()], NonZeroUsize::MIN, NonZeroUsize::MIN, |claim| Some(claim.to_owned()),
    ).expect("valid embedded NgRx factory profile"))
}
