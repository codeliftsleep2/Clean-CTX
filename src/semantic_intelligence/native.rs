//! The private receipt fields are visible only to this module and its adapters.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Refusal {
    MissingProof,
    DifferentIdentity,
    #[cfg(feature = "typescript")]
    CandidateLimit,
    #[cfg(feature = "typescript")]
    RecognitionLimit,
    #[cfg(feature = "typescript")]
    UndeterminedApplicability,
    #[cfg(feature = "typescript")]
    Stale,
    #[cfg(feature = "typescript")]
    CompetingProof,
    #[cfg(feature = "typescript")]
    IncompatibleAuthority,
}

pub(crate) struct ExactEvidence<'a, Identity: ?Sized, Proof: ?Sized> {
    identity: &'a Identity,
    proof: &'a Proof,
}

impl<'a, Identity: ?Sized, Proof: ?Sized> ExactEvidence<'a, Identity, Proof> {
    pub(super) fn identity(&self) -> &'a Identity {
        self.identity
    }

    pub(super) fn proof(&self) -> &'a Proof {
        self.proof
    }
}

#[cfg(feature = "typescript")]
pub(crate) mod typescript {
    use super::{ExactEvidence, Refusal};
    use crate::ir::typescript_resolution::{
        DeclarationId, Resolution, TypeScriptAuthority, Witness,
    };

    /// A current borrowed capture pinned to a source and native input generation.
    /// Individual lookups retain their own proof requirements.
    pub(crate) struct Operation<'a> {
        authority: &'a TypeScriptAuthority,
        generation: u32,
    }

    impl<'a> Operation<'a> {
        pub(crate) fn open(
            authority: &'a TypeScriptAuthority,
            source: &str,
            expected_generation: u32,
        ) -> Result<Self, Refusal> {
            if expected_generation != crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION {
                return Err(Refusal::IncompatibleAuthority);
            }
            if !authority.capture_current
                || authority.disposition.is_some()
                || authority.source_hash != crate::cache::content_hash(source.as_bytes())
                || !authority.witnesses.iter().all(Witness::current)
            {
                return Err(Refusal::Stale);
            }
            let operation = Self { authority, generation: expected_generation };
            if authority.has_acquisition_scope() {
                operation.require_acquisition(&[], &[])?;
            }
            Ok(operation)
        }

        pub(crate) fn require_acquisition(
            &self,
            fields: &[&str],
            apis: &[(&str, &str)],
        ) -> Result<(), Refusal> {
            self.authority.covers_acquisition(self.generation, fields, apis)
                .then_some(())
                .ok_or(Refusal::MissingProof)
        }

        pub(crate) fn authority(&self) -> &'a TypeScriptAuthority {
            self.authority
        }
    }

    /// The written span and resolved declaration are borrowed from the same
    /// native lookup. This lookup conveys no reference completeness.
    #[cfg(feature = "angular")]
    pub(crate) fn value_reference(
        authority: &TypeScriptAuthority,
        span: crate::ir::invocation_evidence::SourceSpan,
    ) -> Result<ExactEvidence<'_, DeclarationId, DeclarationId>, Refusal> {
        let declaration = authority.value_reference_at(span).ok_or(Refusal::MissingProof)?;
        Ok(ExactEvidence { identity: declaration, proof: declaration })
    }

    #[cfg(feature = "angular")]
    pub(crate) fn written_string(source: &str, span: crate::ir::invocation_evidence::SourceSpan) -> Option<String> {
        crate::ir::typescript_resolution::string_value::decode(
            source.get(span.start_byte()..span.end_byte())?,
        )
    }

    /// An adapter-owned package observation is scoped to the exact native
    /// declaration. The manifest witness is retained with the version.
    pub(crate) struct PackageObservation<'a> {
        endpoint: &'a DeclarationId,
        version: &'a str,
        witness: &'a Witness,
    }

    impl<'a> PackageObservation<'a> {
        pub(crate) fn witness(&self) -> &'a Witness {
            self.witness
        }

        pub(crate) fn applies(
            &self,
            endpoint: &DeclarationId,
            version: Option<&str>,
        ) -> crate::semantic_intelligence::recognition::Evidence {
            use crate::semantic_intelligence::recognition::Evidence;

            if self.endpoint != endpoint {
                Evidence::Unknown
            } else if version.is_none_or(|version| self.version == version) {
                Evidence::Proved
            } else {
                Evidence::Disproved
            }
        }
    }

    /// Select a witnessed package record inside the supplied native snapshot.
    /// This establishes package identity within that snapshot. Its caller owns
    /// the snapshot freshness boundary.
    pub(crate) fn package_observation<'a>(
        authority: &'a TypeScriptAuthority,
        endpoint: &DeclarationId,
        package_name: &str,
    ) -> Result<PackageObservation<'a>, Refusal> {
        let candidates = authority.package_exports.iter().filter_map(|package| {
            if package.declaration != *endpoint || package.name != package_name
                || !matches!(&package.public_export, Resolution::Resolved(id) if id == endpoint)
            {
                return None;
            }
            let version = package.version.as_deref().filter(|version| !version.is_empty())?;
            let witness = authority.witnesses.iter().find(|witness| {
                matches!(witness, Witness::Content { path, hash }
                    if path == &package.manifest && hash == &package.manifest_hash)
            })?;
            Some((&package.declaration, version, witness))
        });
        let (endpoint, version, witness) = crate::semantic_intelligence::reconcile_equivalent(candidates)?;
        Ok(PackageObservation { endpoint, version, witness })
    }

    pub(crate) fn package_export<'a>(
        authority: &'a TypeScriptAuthority,
        endpoint: &DeclarationId,
        package_name: &str,
    ) -> Result<ExactEvidence<'a, DeclarationId, Witness>, Refusal> {
        let observation = package_observation(authority, endpoint, package_name)?;
        Ok(ExactEvidence { identity: observation.endpoint, proof: observation.witness() })
    }

    pub(crate) fn package_applicability(
        authority: &TypeScriptAuthority,
        endpoint: &DeclarationId,
        package_name: &str,
        version: Option<&str>,
    ) -> crate::semantic_intelligence::recognition::Evidence {
        use crate::semantic_intelligence::recognition::Evidence;

        match package_observation(authority, endpoint, package_name) {
            Ok(observation) => observation.applies(endpoint, version),
            Err(_) => Evidence::Unknown,
        }
    }
}

#[cfg(all(feature = "csharp", feature = "dotnet"))]
pub(crate) mod csharp {
    use super::{ExactEvidence, Refusal};
    use crate::ir::csharp_resolution::{
        CSharpResolution, CSharpResolvedAttribute, CSharpTypeIdentityOrigin,
    };

    /// A compilation-owned attribute type resolution, distinct from constructor
    /// identity or a currentness assertion about a persisted compilation.
    pub(crate) fn external_attribute(
        attribute: &CSharpResolvedAttribute,
    ) -> Result<ExactEvidence<'_, str, CSharpResolvedAttribute>, Refusal> {
        match &attribute.resolution {
            CSharpResolution::Resolved { identity, .. }
                if identity.generic_arity == 0
                    && identity.origin == CSharpTypeIdentityOrigin::KnownExternal =>
            {
                Ok(ExactEvidence { identity: &identity.qualified_name, proof: attribute })
            }
            _ => Err(Refusal::MissingProof),
        }
    }
}
