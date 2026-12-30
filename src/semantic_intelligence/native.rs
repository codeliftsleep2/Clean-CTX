//! The private receipt fields are visible only to this module and its adapters.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Refusal {
    MissingProof,
    DifferentIdentity,
    #[cfg(any(feature = "typescript", feature = "csharp"))]
    CandidateLimit,
    #[cfg(any(feature = "typescript", feature = "csharp"))]
    RecognitionLimit,
    #[cfg(any(feature = "typescript", feature = "csharp"))]
    UndeterminedApplicability,
    #[cfg(any(feature = "typescript", feature = "csharp"))]
    NoApplicableRule,
    #[cfg(feature = "typescript")]
    Stale,
    #[cfg(any(feature = "typescript", feature = "csharp"))]
    CompetingProof,
    #[cfg(feature = "typescript")]
    IncompatibleAuthority,
    #[cfg(feature = "typescript")]
    OutsideScope,
}

#[cfg(feature = "typescript")]
pub(crate) struct ExactEvidence<'a, Identity: ?Sized, Proof: ?Sized> {
    identity: &'a Identity,
    proof: &'a Proof,
}

#[cfg(feature = "typescript")]
impl<'a, Identity: ?Sized, Proof: ?Sized> ExactEvidence<'a, Identity, Proof> {
    pub(super) fn identity(&self) -> &'a Identity {
        self.identity
    }

    pub(super) fn proof(&self) -> &'a Proof {
        self.proof
    }
}

#[cfg(feature = "typescript")]
#[path = "native_typescript_fields.rs"]
mod typescript_fields;

#[cfg(feature = "typescript")]
pub(crate) mod typescript {
    use super::{ExactEvidence, Refusal};
    use crate::ir::typescript_resolution::declaration_facets::{ExpressionFacet, ExpressionValue};

    /// Select a unique written field within a native object facet. The
    /// caller qualifies the object and the selected occurrence.
    pub(crate) fn select_field<'a>(
        fields: &'a [(String, ExpressionFacet)],
        name: &str,
    ) -> Result<&'a ExpressionFacet, Refusal> {
        crate::semantic_intelligence::select_unique(fields.iter().filter(|(key, _)| key == name))
            .map(|(_, value)| value)
    }

    pub(crate) use super::typescript_fields::{
        has_unique_declaration_facet, proves_const_initializer, proves_reference, proves_structure,
        select_fields,
    };
    #[cfg(feature = "angular")]
    pub(crate) use super::typescript_fields::{
        declared_initializer, immutable_boolean, immutable_initializer, select_named_fields, source_package_versions,
    };

    use crate::ir::typescript_resolution::{DeclarationId, Resolution, TypeScriptAuthority, Witness};
    #[cfg(feature = "angular")]
    use crate::ir::typescript_resolution::{
        declaration_facets::{DeclarationFacet, DecoratorFacet},
        demanded_occurrences::{DemandedOccurrence, DemandedValue},
    };

    #[cfg(feature = "angular")]
    pub(crate) type PropertySelection<'a> = (&'a ExpressionFacet, &'a DemandedOccurrence);

    #[cfg(feature = "angular")]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum WrittenLiteral<'a> {
        Boolean(bool),
        String(&'a [u16]),
    }

    #[cfg(feature = "angular")]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum WrittenField<T> {
        Absent,
        Present(T),
    }

    #[cfg(feature = "angular")]
    pub(crate) type LiteralField<'a> = WrittenField<Option<WrittenLiteral<'a>>>;

    #[cfg(feature = "angular")]
    pub(crate) type PropertyField<'a> = WrittenField<Option<PropertySelection<'a>>>;

    /// A native decorator occurrence bound to its retained declaration and
    /// operation. Operand qualification cannot substitute a different facet.
    #[cfg(feature = "angular")]
    pub(crate) struct BoundDecorator<'a> {
        operation: Operation<'a>,
        owner: &'a DeclarationId,
        decorator: &'a DecoratorFacet,
    }

    /// A current borrowed capture pinned to a source and native input generation.
    /// Individual lookups retain their own proof requirements.
    #[derive(Clone, Copy)]
    pub(crate) struct Operation<'a> {
        authority: &'a TypeScriptAuthority,
        generation: u32,
    }

    impl<'a> Operation<'a> {
        pub(crate) fn open(
            authority: &'a TypeScriptAuthority,
            source: &str,
            expected_generation: u32,
            scope: Option<&crate::workspace::scope::WorkspaceScope>,
        ) -> Result<Self, Refusal> {
            // Authorize the asserting source. The native adapter, which
            // already witnessed consumed dependencies, owns target identity.
            if let Some(scope) = scope
                && !authority
                    .source
                    .to_str()
                    .is_some_and(|source| scope.admits(source))
            {
                return Err(Refusal::OutsideScope);
            }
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
            let operation = Self {
                authority,
                generation: expected_generation,
            };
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
            self.authority
                .covers_acquisition(self.generation, fields, apis)
                .then_some(())
                .ok_or(Refusal::MissingProof)
        }

        #[cfg(feature = "angular")]
        pub(crate) fn bind_decorator(
            &self,
            facet_index: usize,
            facet: &DeclarationFacet,
            decorator_index: usize,
        ) -> Result<BoundDecorator<'a>, Refusal> {
            let retained = self
                .authority
                .declaration_facets
                .get(facet_index)
                .filter(|retained| std::ptr::eq(*retained, facet))
                .ok_or(Refusal::MissingProof)?;
            let decorator = retained
                .decorators
                .get(decorator_index)
                .ok_or(Refusal::MissingProof)?;
            Ok(BoundDecorator {
                operation: *self,
                owner: &retained.declaration,
                decorator,
            })
        }

        pub(crate) fn authority(&self) -> &'a TypeScriptAuthority {
            self.authority
        }
    }

    #[cfg(feature = "angular")]
    impl<'a> BoundDecorator<'a> {
        pub(crate) fn decorator(&self) -> &'a DecoratorFacet {
            self.decorator
        }

        /// Select one source-owned written property and its exact demanded
        /// occurrence. The value still requires operator-specific qualification.
        /// Incomplete or competing written structures supply no selection.
        pub(crate) fn written_property(
            &self,
            property: &str,
        ) -> Result<Option<PropertyField<'a>>, Refusal> {
            let owner = self.owner;
            let decorator = self.decorator;
            let authority = self.operation.authority;
            if owner.source != authority.source || owner.source_hash != authority.source_hash {
                return Err(Refusal::DifferentIdentity);
            }
            self.operation.require_acquisition(&[property], &[])?;
            let [object] = decorator.arguments.as_slice() else {
                return Ok(None);
            };
            let ExpressionValue::Object(fields) = &object.value else {
                return Ok(None);
            };
            if decorator.start > object.start
                || object.end > decorator.end
                || fields.iter().any(|(key, _)| key.is_empty())
            {
                return Ok(None);
            }
            let value = match select_field(fields, property) {
                Ok(value) => Some(value),
                Err(Refusal::MissingProof) => None,
                Err(_) => return Ok(None),
            };
            let Ok([Ok(structure), occurrence]) = authority.select_demanded_slots(
                &owner.source,
                &owner.source_hash,
                [
                    (object.start, object.end),
                    value.map_or((0, 0), |value| (value.start, value.end)),
                ],
            ) else {
                return Ok(None);
            };
            Ok(
                TypeScriptAuthority::matches_demanded_structure(object, structure).then(|| {
                    match value {
                        Some(value) => {
                            WrittenField::Present(occurrence.ok().map(|site| (value, site)))
                        }
                        None => WrittenField::Absent,
                    }
                }),
            )
        }

        /// Qualify a literal once for all predicates over this written field.
        pub(crate) fn written_literal(
            &self,
            property: &str,
        ) -> Result<Option<LiteralField<'a>>, Refusal> {
            let (value, occurrence) = match self.written_property(property)? {
                Some(WrittenField::Present(Some(selection))) => selection,
                Some(WrittenField::Present(None)) => return Ok(Some(WrittenField::Present(None))),
                Some(WrittenField::Absent) => return Ok(Some(WrittenField::Absent)),
                None => return Ok(None),
            };
            let DemandedValue::Literal { kind, text } = &occurrence.value else {
                return Ok(Some(WrittenField::Present(None)));
            };
            Ok(Some(WrittenField::Present(match &value.value {
                ExpressionValue::Boolean(actual) => {
                    let spelling = if *actual { "true" } else { "false" };
                    (kind == spelling && text == spelling)
                        .then_some(WrittenLiteral::Boolean(*actual))
                }
                ExpressionValue::StringValue(units) if kind == "string" => {
                    (crate::ir::typescript_resolution::string_literal::decode(text).as_deref()
                        == Some(units.as_slice()))
                    .then_some(WrittenLiteral::String(units))
                }
                _ => None,
            })))
        }
    }

    /// The written span and resolved declaration are borrowed from the same
    /// native lookup. This lookup conveys no reference completeness.
    pub(crate) fn value_reference(
        authority: &TypeScriptAuthority,
        span: crate::ir::invocation_evidence::SourceSpan,
    ) -> Result<ExactEvidence<'_, DeclarationId, DeclarationId>, Refusal> {
        let declaration = authority
            .value_reference_at(span)
            .ok_or(Refusal::MissingProof)?;
        Ok(ExactEvidence {
            identity: declaration,
            proof: declaration,
        })
    }

    /// Select the unique written type-reference occurrence. Value references
    /// and declared-return-member evidence cannot fill a type-evidence gap.
    pub(crate) fn type_reference(
        authority: &TypeScriptAuthority,
        span: crate::ir::invocation_evidence::SourceSpan,
    ) -> Result<ExactEvidence<'_, DeclarationId, DeclarationId>, Refusal> {
        let (_, _, resolution) = crate::semantic_intelligence::select_unique(
            authority
                .type_reference_sites
                .iter()
                .filter(|(start, end, _)| *start == span.start_byte() && *end == span.end_byte()),
        )?;
        let declaration = match resolution {
            Resolution::Resolved(declaration) => declaration,
            Resolution::Ambiguous(_) => return Err(Refusal::CompetingProof),
            _ => return Err(Refusal::MissingProof),
        };
        Ok(ExactEvidence {
            identity: declaration,
            proof: declaration,
        })
    }

    /// Reconcile the demanded expression and the retained lexical reference
    /// at the same written occurrence. This is a snapshot proof, not an
    /// assertion about the current authority or package applicability.
    pub(crate) fn demanded_value_reference<'a>(
        authority: &'a TypeScriptAuthority,
        expression: &ExpressionFacet,
    ) -> Result<ExactEvidence<'a, DeclarationId, DeclarationId>, Refusal> {
        let ExpressionValue::Reference(Resolution::Resolved(expected)) = &expression.value else {
            return Err(Refusal::MissingProof);
        };
        let span =
            crate::ir::invocation_evidence::SourceSpan::new(expression.start, expression.end)
                .map_err(|_| Refusal::MissingProof)?;
        let demanded = authority
            .demanded_reference_at(
                &authority.source,
                &authority.source_hash,
                expression.start,
                expression.end,
            )
            .ok_or(Refusal::MissingProof)?;
        if demanded != expected || value_reference(authority, span)?.identity() != demanded {
            return Err(Refusal::DifferentIdentity);
        }
        Ok(ExactEvidence {
            identity: demanded,
            proof: demanded,
        })
    }

    #[cfg(feature = "angular")]
    pub(crate) fn written_string(
        source: &str,
        span: crate::ir::invocation_evidence::SourceSpan,
    ) -> Option<String> {
        crate::ir::typescript_resolution::string_value::decode(
            source.get(span.start_byte()..span.end_byte())?,
        )
    }

    /// An adapter-owned package observation is scoped to the exact native
    /// declaration. The manifest witness is retained with the version.
    #[derive(Clone, Copy)]
    pub(crate) struct PackageObservation<'a> {
        endpoint: &'a DeclarationId,
        version: &'a str,
        witness: &'a Witness,
    }

    impl<'a> PackageObservation<'a> {
        #[cfg(feature = "angular")]
        pub(crate) fn version(&self) -> &'a str {
            self.version
        }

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
            if package.declaration != *endpoint
                || package.name != package_name
                || !matches!(&package.public_export, Resolution::Resolved(id) if id == endpoint)
            {
                return None;
            }
            let version = package
                .version
                .as_deref()
                .filter(|version| !version.is_empty())?;
            let witness = authority.witnesses.iter().find(|witness| {
                matches!(witness, Witness::Content { path, hash }
                    if path == &package.manifest && hash == &package.manifest_hash)
            })?;
            Some((&package.declaration, version, witness))
        });
        let (endpoint, version, witness) =
            crate::semantic_intelligence::reconcile_equivalent(candidates)?;
        Ok(PackageObservation {
            endpoint,
            version,
            witness,
        })
    }

    pub(crate) fn package_export<'a>(
        authority: &'a TypeScriptAuthority,
        endpoint: &DeclarationId,
        package_name: &str,
    ) -> Result<ExactEvidence<'a, DeclarationId, Witness>, Refusal> {
        let observation = package_observation(authority, endpoint, package_name)?;
        Ok(ExactEvidence {
            identity: observation.endpoint,
            proof: observation.witness(),
        })
    }

    /// Delay admission until dispatch selects a relevant key. Share the
    /// resulting native observation across every version operand in the slot.
    pub(crate) fn package_applicability<'a>(
        authority: &'a TypeScriptAuthority,
        endpoint: &'a DeclarationId,
        package_name: &'a str,
    ) -> impl FnMut(Option<&str>) -> crate::semantic_intelligence::recognition::Evidence + 'a {
        use crate::semantic_intelligence::recognition::Evidence;

        let mut observed = None;
        move |version| match observed
            .get_or_insert_with(|| package_observation(authority, endpoint, package_name))
        {
            Ok(observation) => observation.applies(endpoint, version),
            Err(_) => Evidence::Unknown,
        }
    }
}

#[cfg(feature = "csharp")]
pub(crate) mod csharp {
    use crate::ir::csharp_resolution::{
        CSharpResolution, CSharpResolutionEvidence, CSharpResolvedAttribute, CSharpTypeIdentity, CSharpTypeIdentityOrigin,
        ResolvedProperty,
    };

    pub(crate) struct QualifiedPropertyArgument<'a> {
        pub(crate) identity: &'a CSharpTypeIdentity,
        pub(crate) written: &'a str,
        pub(crate) evidence: &'a [CSharpResolutionEvidence],
    }

    /// Borrow the complete native identity, including generic arity, from a
    /// compilation-owned resolution. Currentness belongs to the compilation
    /// owner; a known external identity alone supplies no package version.
    pub(crate) fn external_type_identity(
        resolution: &CSharpResolution<CSharpTypeIdentity>,
    ) -> Option<&CSharpTypeIdentity> {
        match resolution {
            CSharpResolution::Resolved { identity, .. }
                if identity.origin == CSharpTypeIdentityOrigin::KnownExternal =>
            {
                Some(identity)
            }
            _ => None,
        }
    }

    /// Interpret one exact native type receipt. This authority is deliberately
    /// separate from package export and version claims.
    pub(crate) fn native_type_role<'a>(
        plan: &'a crate::semantic_intelligence::catalog::Plan<String>,
        resolution: &CSharpResolution<CSharpTypeIdentity>,
        slot: &str,
    ) -> Option<&'a str> {
        let established = native_type_claim(plan, resolution, slot, crate::semantic_intelligence::catalog::Output::NativeTypeClassification)?;
        Some(established.primary.claim.as_str())
    }

    pub(crate) fn select_native_property_argument<'a, 'evidence>(
        plan: &'a crate::semantic_intelligence::catalog::Plan<String>,
        property: &'evidence ResolvedProperty,
        slot: &str,
    ) -> Option<(QualifiedPropertyArgument<'evidence>, crate::semantic_intelligence::catalog::Resolved<'a, String>)> {
        let established = native_type_claim(
            plan,
            &property.type_resolution,
            slot,
            crate::semantic_intelligence::catalog::Output::NativePropertyGenericArgument,
        )?;
        let recipe = plan.property_recipe(&established.primary.claim)?;
        Some((property_generic_argument(property, recipe.argument)?, established))
    }

    fn native_type_claim<'a>(
        plan: &'a crate::semantic_intelligence::catalog::Plan<String>,
        resolution: &CSharpResolution<CSharpTypeIdentity>,
        slot: &str,
        output: crate::semantic_intelligence::catalog::Output,
    ) -> Option<crate::semantic_intelligence::catalog::Resolved<'a, String>> {
        use crate::semantic_intelligence::{
            catalog::{Atom, CLR_TYPE_AUTHORITY},
            recognition::Evidence,
        };
        let identity = external_type_identity(resolution)?;
        plan.resolve(
            CLR_TYPE_AUTHORITY, &identity.qualified_name, slot,
            output,
            |atom| match atom {
                Atom::NativeTypeIdentity => Evidence::Proved,
                Atom::NativeArity(arity) if *arity == identity.generic_arity => Evidence::Proved,
                Atom::NativeArity(_) => Evidence::Disproved,
                _ => Evidence::Unknown,
            },
        ).ok()
    }

    /// A compilation-owned attribute type resolution, distinct from constructor
    /// identity or a currentness assertion about a persisted compilation.
    pub(crate) fn external_attribute_identity(attribute: &CSharpResolvedAttribute) -> Option<&str> {
        external_type_identity(&attribute.resolution)
            .filter(|identity| identity.generic_arity == 0)
            .map(|identity| identity.qualified_name.as_str())
    }

    /// Select a resolved generic argument of an exact property declaration.
    /// The native receiver and argument are independently qualified.
    fn property_generic_argument(
        property: &ResolvedProperty,
        index: usize,
    ) -> Option<QualifiedPropertyArgument<'_>> {
        let CSharpResolution::Resolved { identity, evidence, .. } = &property.type_resolution else {
            return None;
        };
        if property.arguments.len() != identity.generic_arity
            || property.span.start_byte < property.owner_span.start_byte
            || property.span.end_byte > property.owner_span.end_byte
            || property.type_span.start_byte < property.span.start_byte
            || property.type_span.end_byte > property.span.end_byte
            || property.type_span.start_byte >= property.type_span.end_byte
            || !evidence.iter().any(|proof| proof.file == property.file && proof.span == property.type_span)
        {
            return None;
        }
        let argument = property.arguments.get(index)?;
        if !argument.requested {
            return None;
        }
        let CSharpResolution::Resolved { identity, evidence, .. } = &argument.resolution else {
            return None;
        };
        if argument.span.start_byte >= argument.span.end_byte
            || property.type_span.start_byte > argument.span.start_byte
            || argument.span.end_byte > property.type_span.end_byte
        {
            return None;
        }
        let mut use_proved = false;
        let mut declaration_proved = identity.origin != CSharpTypeIdentityOrigin::AdmittedSource;
        for proof in evidence {
            let local = proof.file == property.file && proof.span == argument.span;
            use_proved |= local;
            declaration_proved |= !local;
            if use_proved && declaration_proved {
                return Some(QualifiedPropertyArgument { identity, written: &argument.written, evidence });
            }
        }
        None
    }

    /// Select the retained positional string from its exact written attribute.
    /// The caller owns source revision and compilation currentness checks.
    pub(crate) fn attribute_positional_string<'a>(
        attribute: &CSharpResolvedAttribute,
        file: &str,
        source: &'a str,
    ) -> Option<(&'a str, (usize, usize))> {
        let (start, end) = attribute.positional_string?;
        (!attribute.without_arguments
            && attribute.file == file
            && attribute.span.start_byte < start
            && start <= end
            && end < attribute.span.end_byte)
            .then_some(())?;
        Some((source.get(start..end)?, (start, end)))
    }
}
