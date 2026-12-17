use super::{Shadow, reload};
#[cfg(feature = "csharp")]
use crate::ir::csharp_resolution::{
    attribute_references::{AttributeReference, AttributeReferences},
    evaluated_references::{EvaluatedReferences, ReferenceOwner},
};
use crate::{
    ir::invocation_evidence::SourceSpan,
    layers::meta::{
        canonical_endpoint::{CanonicalDeclaration, InvocationOccurrence as CanonicalInvocation},
        http::Method,
    },
    semantic_intelligence::{
        catalog::{Atom, Output, receipt::CatalogClaimReceipt},
        recognition::Evidence,
    },
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[cfg(feature = "csharp")]
#[path = "shadow_http_deployment.rs"]
mod deployment;

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Binding {
    consumer: CanonicalInvocation,
    destination: CanonicalDeclaration,
    project: PathBuf,
    service: String,
    domain_revision: u64,
}

#[cfg(feature = "csharp")]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReferenceEnrollment {
    path: PathBuf,
    sha256: [u8; 32],
    symbols: Option<PinnedSymbolLog>,
    deployment: Option<PinnedSymbolLog>,
    compiled_image: Option<PinnedSymbolLog>,
    #[serde(default)]
    build_inputs: Vec<crate::layers::meta::semantic::SemanticDependency>,
}

#[cfg(feature = "csharp")]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PinnedSymbolLog {
    path: PathBuf,
    sha256: [u8; 32],
}

#[cfg(feature = "csharp")]
pub(super) struct ReferenceEvidence {
    evaluated: EvaluatedReferences,
    symbols: Option<AttributeReferences>,
    deployment: Option<deployment::Deployment>,
    inputs: Vec<crate::layers::meta::semantic::SemanticDependency>,
    runtime_inputs: Vec<crate::layers::meta::semantic::SemanticDependency>,
}

#[cfg(feature = "csharp")]
struct CapturedReference<'a> {
    target: &'a str,
    ownership: &'a ReferenceOwner,
    attribute: &'a AttributeReference,
    action_operation: Option<(&'a str, &'a str)>,
}

#[cfg(feature = "csharp")]
struct EndpointMethodProof<'a> {
    method: Method,
    claims: Vec<CatalogClaimReceipt>,
    reference: CapturedReference<'a>,
}

#[cfg(feature = "csharp")]
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
enum DeploymentProof {
    Clr(Box<ClrDeploymentProof>),
    #[cfg(feature = "java")]
    Jvm(Box<JvmDeploymentProof>),
}

#[cfg(feature = "csharp")]
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ClrDeploymentProof {
    registration: deployment::ObservedRegistration,
    endpoint_claims: Vec<CatalogClaimReceipt>,
    authority_inputs: Vec<crate::layers::meta::semantic::SemanticDependency>,
    attribute: AttributeReference,
    reference_owner: ReferenceOwner,
    image_path: PathBuf,
}

#[cfg(all(feature = "csharp", feature = "java"))]
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct JvmDeploymentProof {
    jvm_registration: JvmRegistration,
    endpoint_claims: Vec<CatalogClaimReceipt>,
    authority_inputs: Vec<crate::layers::meta::semantic::SemanticDependency>,
}

#[cfg(all(feature = "csharp", feature = "java"))]
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct JvmRegistration {
    pub(super) declaration: CanonicalDeclaration,
    pub(super) binary_owner: String,
    pub(super) method_name: String,
    pub(super) descriptor: String,
    pub(super) method: Method,
    pub(super) route_template: String,
    pub(super) image: crate::layers::meta::semantic::SemanticDependency,
    pub(super) runtime_configuration: crate::layers::meta::semantic::SemanticDependency,
}

#[cfg(feature = "csharp")]
impl DeploymentProof {
    fn claims_removed_by(&self, active: &super::store::Snapshot<String>) -> bool {
        let claims = match self {
            Self::Clr(proof) => &proof.endpoint_claims,
            #[cfg(feature = "java")]
            Self::Jvm(proof) => &proof.endpoint_claims,
        };
        claims.iter().any(|claim| claim.removed_by(active))
    }

    fn reproved_by(&self, current: &Self) -> bool {
        let (old_claims, new_claims) = match (self, current) {
            (Self::Clr(old), Self::Clr(new))
                if old.registration == new.registration
                    && old.authority_inputs == new.authority_inputs
                    && old.attribute == new.attribute
                    && old.reference_owner == new.reference_owner
                    && old.image_path == new.image_path =>
            {
                (&old.endpoint_claims, &new.endpoint_claims)
            }
            #[cfg(feature = "java")]
            (Self::Jvm(old), Self::Jvm(new))
                if old.jvm_registration == new.jvm_registration
                    && old.authority_inputs == new.authority_inputs =>
            {
                (&old.endpoint_claims, &new.endpoint_claims)
            }
            #[cfg(feature = "java")]
            _ => return false,
            #[cfg(not(feature = "java"))]
            (Self::Clr(_), Self::Clr(_)) => return false,
        };
        !old_claims.is_empty()
            && old_claims
                .iter()
                .all(|old| new_claims.iter().any(|new| old.reproved_by(new)))
    }

    fn append_source_witnesses<'a>(
        &'a self,
        paths: &mut Vec<(&'a str, Option<&'a str>)>,
    ) -> Option<()> {
        let authority_inputs = match self {
            Self::Clr(proof) => {
                paths.push((
                    proof.image_path.to_str()?,
                    Some(proof.registration.image_hash()),
                ));
                paths.push((
                    proof.attribute.assembly.to_str()?,
                    Some(&proof.attribute.assembly_hash),
                ));
                &proof.authority_inputs
            }
            #[cfg(feature = "java")]
            Self::Jvm(proof) => {
                for input in [
                    &proof.jvm_registration.image,
                    &proof.jvm_registration.runtime_configuration,
                ] {
                    paths.push((&input.file_path, Some(input.source_hash.as_deref()?)));
                }
                &proof.authority_inputs
            }
        };
        paths.extend(
            authority_inputs
                .iter()
                .map(|input| (input.file_path.as_str(), input.source_hash.as_deref())),
        );
        Some(())
    }
}

#[cfg(feature = "csharp")]
impl CapturedReference<'_> {
    fn prove(&self, package: &str, atom: &Atom) -> Evidence {
        let (identity, version) = match self.ownership {
            ReferenceOwner::Package {
                id,
                resolved_version,
            } => (id, resolved_version),
            ReferenceOwner::FrameworkPack {
                framework,
                pack_version,
                ..
            } => (framework, pack_version),
        };
        match atom {
            Atom::PackageExport if identity.eq_ignore_ascii_case(package) => Evidence::Proved,
            Atom::ExactVersion(expected) if version == expected => Evidence::Proved,
            Atom::PackageExport | Atom::ExactVersion(_) => Evidence::Disproved,
            Atom::WrittenBoolean { .. } => Evidence::Unknown,
        }
    }
}

#[cfg(feature = "csharp")]
impl ReferenceEvidence {
    fn runtime_inputs_current<'a>(
        &'a self,
        verified: &mut HashMap<&'a str, Option<String>>,
    ) -> bool {
        self.runtime_inputs.iter().all(|input| {
            verified
                .entry(input.file_path.as_str())
                .or_insert_with(|| {
                    crate::layers::meta::semantic::SemanticDependency::read_hash(&input.file_path)
                })
                .as_deref()
                == input.source_hash.as_deref()
        })
    }

    fn complete_partition_witnesses<'a>(
        &'a self,
        binding: &Binding,
        project: crate::ir::csharp_resolution::evaluated_references::ProjectSources<'_>,
        verified: &mut HashMap<&'a str, Option<String>>,
        checked: &mut Option<bool>,
    ) -> Option<Vec<crate::layers::meta::semantic::SemanticDependency>> {
        use crate::layers::meta::semantic::SemanticDependency;
        if !self.inputs.iter().any(|input| {
            input.source_hash.is_some()
                && crate::dictionary::path::canonical_identity_key(&input.file_path)
                    == project.project.to_string_lossy()
        }) {
            return None;
        }
        let symbols = self.symbols.as_ref()?;
        let identity = symbols.compilation_identity()?;
        let deployment = self.deployment.as_ref()?;
        let path = self.evaluated.compilation_output()?.to_str()?;
        let hash = verified
            .entry(path)
            .or_insert_with(|| SemanticDependency::read_hash(path))
            .clone()?;
        if !deployment.complete_for_image(&binding.service, identity, &hash)
            || !self.runtime_inputs_current(verified)
            || !symbols.compilation_current(
                identity,
                project.sources,
                self.inputs.iter(),
                verified,
                checked,
            )
        {
            return None;
        }
        Some(
            self.inputs
                .iter()
                .cloned()
                .chain(self.runtime_inputs.iter().cloned())
                .chain(symbols.compilation_dependencies())
                .chain([SemanticDependency {
                    file_path: path.to_owned(),
                    source_hash: Some(hash),
                }])
                .collect(),
        )
    }

    #[cfg(all(test, feature = "dotnet"))]
    fn endpoint_method<'a>(
        &'a self,
        plan: &super::super::Plan<String>,
        domain_revision: u64,
        fact: &crate::dotnet_meta::semantic::aspnet_http::EndpointFact<'_>,
        verified: &mut HashMap<&'a str, Option<String>>,
    ) -> Option<EndpointMethodProof<'a>> {
        let mut slots = endpoint::method_slots(plan, fact.attribute_identity.as_str())
            .filter(|(_, _, output)| *output == (Output::HttpEndpoint { domain_revision }))
            .peekable();
        slots.peek()?;
        let reference = self.bind(fact.action.source.to_str()?, fact, verified)?;
        let (method, claims) =
            endpoint::reconcile_method(plan, &fact.attribute_identity, slots, &reference).ok()?;
        Some(EndpointMethodProof {
            method,
            claims,
            reference,
        })
    }

    #[cfg(all(test, feature = "dotnet"))]
    fn deployment_matches<'a>(
        &'a self,
        plan: &super::super::Plan<String>,
        binding: &Binding,
        fact: &crate::dotnet_meta::semantic::aspnet_http::EndpointFact<'_>,
        request: (Method, &[&str]),
        verified: &mut HashMap<&'a str, Option<String>>,
        checked: &mut Option<bool>,
    ) -> Option<DeploymentProof> {
        let proof = self.endpoint_method(plan, binding.domain_revision, fact, verified)?;
        if fact.method != proof.method {
            return None;
        }
        self.prove_deployment(binding, fact, request, &proof, verified, checked)
    }

    fn prove_deployment<'a>(
        &'a self,
        binding: &Binding,
        fact: &crate::dotnet_meta::semantic::aspnet_http::EndpointOccurrence<'_>,
        request: (Method, &[&str]),
        proof: &EndpointMethodProof<'a>,
        verified: &mut HashMap<&'a str, Option<String>>,
        checked: &mut Option<bool>,
    ) -> Option<DeploymentProof> {
        if fact.action != binding.destination || proof.method != request.0 {
            return None;
        }
        let deployment = self.deployment.as_ref()?;
        let output = self.evaluated.compilation_output()?;
        let path = output.to_str()?;
        let project = self
            .evaluated
            .project_sources(&binding.project, fact.action.source.to_str()?)?;
        let bound = &proof.reference;
        if bound.target != project.target.framework {
            return None;
        }
        let (operation, identity) = bound.action_operation?;
        let symbols = self.symbols.as_ref()?;
        if !self.runtime_inputs_current(verified)
            || !symbols.compilation_current(
                identity,
                project.sources,
                self.inputs.iter(),
                verified,
                checked,
            )
        {
            return None;
        }
        verified
            .entry(path)
            .or_insert_with(|| crate::layers::meta::semantic::SemanticDependency::read_hash(path))
            .as_deref()
            .and_then(|hash| {
                let (method, request_path) = request;
                let matched = deployment.proves_operation(
                    &binding.service,
                    operation,
                    identity,
                    hash,
                    method,
                    &fact.shape(),
                );
                let registration = matched
                    .then(|| deployment.unique_registration(operation, method, request_path))
                    .flatten();
                if matched {
                    tracing::trace!(
                        target: "clean_ctx::semantic_http",
                        service = binding.service.as_str(),
                        registration_inventory_complete = deployment.covers_registrations(),
                        registration = ?registration,
                        endpoint_receipts = ?proof.claims,
                        "HTTP deployment operation evidence"
                    );
                }
                let registration = registration?.to_observed();
                let action = endpoint::ClrActionEvidence::capture(proof);
                Some(DeploymentProof::Clr(Box::new(ClrDeploymentProof {
                    registration,
                    endpoint_claims: action.claims,
                    authority_inputs: self
                        .inputs
                        .iter()
                        .cloned()
                        .chain(self.runtime_inputs.iter().cloned())
                        .chain(symbols.compilation_dependencies())
                        .collect(),
                    attribute: action.reference,
                    reference_owner: action.reference_owner,
                    image_path: output.into(),
                })))
            })
    }

    #[cfg(all(test, feature = "dotnet"))]
    fn bind<'a>(
        &'a self,
        owner: &str,
        fact: &crate::dotnet_meta::semantic::aspnet_http::EndpointFact<'_>,
        verified: &mut HashMap<&'a str, Option<String>>,
    ) -> Option<CapturedReference<'a>> {
        if fact.action.source.to_str() != Some(owner) {
            return None;
        }
        self.bind_occurrence(
            owner,
            &fact.action.source_hash,
            fact.attribute,
            fact.attribute_identity.as_str(),
            (fact.action.start, fact.action.end),
            verified,
        )
    }

    #[cfg(all(test, feature = "dotnet"))]
    fn bind_occurrence<'a>(
        &'a self,
        owner: &str,
        revision: &str,
        attribute: crate::ir::csharp_resolution::CSharpSourceSpan,
        identity: &str,
        action: (usize, usize),
        verified: &mut HashMap<&'a str, Option<String>>,
    ) -> Option<CapturedReference<'a>> {
        self.bind_selected_occurrence(
            owner,
            revision,
            attribute,
            |captured| captured == identity,
            action,
            verified,
        )
    }

    fn bind_selected_occurrence<'a>(
        &'a self,
        owner: &str,
        revision: &str,
        attribute: crate::ir::csharp_resolution::CSharpSourceSpan,
        demands_type: impl FnOnce(&str) -> bool,
        action: (usize, usize),
        verified: &mut HashMap<&'a str, Option<String>>,
    ) -> Option<CapturedReference<'a>> {
        let native = self.symbols.as_ref()?.bind_evaluated_reference(
            &self.evaluated,
            owner,
            revision,
            attribute,
            demands_type,
            verified,
        )?;
        Some(CapturedReference {
            target: native.target_framework,
            ownership: native.reference_owner,
            attribute: native.occurrence,
            action_operation: native.occurrence.action_operation(action.0, action.1),
        })
    }
}

#[cfg(feature = "csharp")]
#[path = "shadow_http_enrollment.rs"]
mod enrollment;
#[cfg(feature = "csharp")]
pub(super) use enrollment::load_references;

struct AdmittedBinding {
    binding: Binding,
    revision: String,
}

#[derive(Default)]
pub(super) struct Bindings(HashMap<CanonicalInvocation, HashMap<u64, AdmittedBinding>>);

impl Bindings {
    pub(super) fn admit(
        definitions: Vec<Binding>,
        scope: &crate::workspace::scope::WorkspaceScope,
    ) -> Option<Self> {
        let allowed = |path: &Path| {
            path.is_absolute() && path.to_str().is_some_and(|path| scope.admits(path))
        };
        let mut indexed = HashMap::<_, HashMap<_, _>>::new();
        for binding in definitions {
            if binding.domain_revision == 0
                || binding.service.trim().is_empty()
                || !allowed(&binding.project)
                || !allowed(&binding.consumer.source)
                || !allowed(&binding.destination.source)
                || (!binding
                    .project
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("csproj"))
                    && !binding.names_jvm_project_file()
                    && !binding.destination.source.starts_with(&binding.project))
                || binding.consumer.source_hash.is_empty()
                || binding.destination.source_hash.is_empty()
                || binding.consumer.start >= binding.consumer.end
                || binding.destination.start >= binding.destination.end
            {
                return None;
            }
            let revision = crate::cache::content_hash(&serde_json::to_vec(&binding).ok()?);
            let consumer = binding.consumer.clone();
            let domain_revision = binding.domain_revision;
            if indexed
                .entry(consumer)
                .or_default()
                .insert(domain_revision, AdmittedBinding { binding, revision })
                .is_some()
            {
                return None;
            }
        }
        Some(Self(indexed))
    }

    fn get(
        &self,
        invocation: &CanonicalInvocation,
        domain_revision: u64,
    ) -> Option<&AdmittedBinding> {
        self.0.get(invocation)?.get(&domain_revision)
    }
}

impl Binding {
    fn names_jvm_project_file(&self) -> bool {
        cfg!(feature = "java")
            && crate::mcp::acquisition::SourceKind::from_path(&self.destination.source)
                == Some(crate::mcp::acquisition::SourceKind::Java)
            && self
                .project
                .file_name()
                .is_some_and(|name| name == "pom.xml")
            && self
                .project
                .parent()
                .is_some_and(|root| self.destination.source.starts_with(root))
    }
}

#[cfg(test)]
#[path = "../../tests/semantic_intelligence/http_shadow_bindings.rs"]
mod tests;

#[path = "shadow_http_consumer.rs"]
mod consumer;
pub(crate) use consumer::Observer;

#[cfg(feature = "csharp")]
#[path = "shadow_http_endpoint.rs"]
mod endpoint;
#[cfg(feature = "csharp")]
pub(crate) use endpoint::{
    MvcActionSnapshot, mvc_action_plan_identity, project_mvc_generation, reprove_mvc_actions,
};
#[cfg(feature = "csharp")]
#[path = "shadow_http_batch.rs"]
mod batch;
#[cfg(feature = "csharp")]
pub(super) type MembershipGuard = std::sync::Arc<dyn Fn() -> bool + Send + Sync>;
#[cfg(feature = "csharp")]
pub(crate) use batch::prepare_restore_artifacts;
#[cfg(feature = "csharp")]
pub(crate) use batch::{
    DurableHttpObservation, prepare_artifact, prepare_batch, restore_project_sources,
};

#[cfg(feature = "csharp")]
pub(crate) fn capture_requested(owner: &Path) -> bool {
    tracing::enabled!(target: "clean_ctx::semantic_http", tracing::Level::TRACE)
        || owner
            .to_str()
            .is_some_and(|owner| reader().is_some_and(|reader| reader.admits(owner)))
}

pub(super) fn reader() -> Option<&'static reload::Reader> {
    static READER: OnceLock<Option<reload::Reader>> = OnceLock::new();
    READER
        .get_or_init(|| {
            let path = std::env::var_os("CLEAN_CTX_SEMANTIC_SHADOW_PROFILE")?;
            let ticket =
                std::env::var_os("CLEAN_CTX_SEMANTIC_SHADOW_RELOAD_TICKET").map(PathBuf::from);
            let result = reload::Reader::open(Path::new(&path), ticket);
            if result.is_none() {
                tracing::warn!("Semantic shadow catalog enrollment was refused");
            }
            result
        })
        .as_ref()
}
