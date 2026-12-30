//! Declarative catalog wire model. Admission converts it to typed dispatch.
use crate::layers::meta::semantic::MemberRelationship;
use serde::{Deserialize, Serialize};

pub(super) const SCHEMA: u32 = 1;
pub(super) const OPERATOR_ABI: u32 = 1;
pub(crate) const MEMBER_RELATIONSHIP_SLOT: &str = "angular:member-signal";
pub(crate) const CLR_TYPE_AUTHORITY: &str = "clr:known-external";
pub(crate) const CLR_BASE_SLOT: &str = "dotnet:base-role";
pub(crate) const CLR_ATTRIBUTE_SLOT: &str = "dotnet:attribute-role";
pub(crate) const CLR_ENTITY_PROPERTY_SLOT: &str = "dotnet:entity-property";
pub(crate) const CLR_WRITTEN_INVOCATION_SLOT: &str = "dotnet:written-generic-invocation";
pub(crate) const CLR_WRITTEN_AUTHORITY: &str = "clr:written-invocation";
pub(crate) const ROUTE_RESOLVER_SLOT: &str = "angular:route-resolver-membership";
pub(crate) const ROUTE_PROVIDER_SLOT: &str = "angular:route-provider-membership";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BaseRole {
    DbContext,
    MappingProfile,
    Hub,
    Controller,
}

impl BaseRole {
    pub(crate) fn from_claim(claim: &str) -> Option<Self> {
        Some(match claim {
            "db_context" => Self::DbContext,
            "mapping_profile" => Self::MappingProfile,
            "hub" => Self::Hub,
            "controller" => Self::Controller,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AttributeRole {
    Controller,
    Route,
    TestClass,
}

impl AttributeRole {
    pub(crate) fn from_claim(claim: &str) -> Option<Self> {
        Some(match claim {
            "controller" => Self::Controller,
            "route" => Self::Route,
            "test_class" => Self::TestClass,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Package {
    pub schema: u32,
    pub operator_abi: u32,
    pub namespace: String,
    pub revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_domain: Option<HttpRoutePolicy>,
    pub descriptors: Vec<Descriptor>,
    pub rules: Vec<Definition>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HttpRoutePolicy {
    FixedSegments,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Descriptor {
    pub name: String,
    pub revision: u64,
    pub output: Output,
    pub subject: Endpoint,
    pub cardinality: Cardinality,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Endpoint {
    Declaration,
    Invocation,
    Property,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Cardinality {
    UniquePerSlot,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Output {
    Classification,
    NativeTypeClassification,
    NativePropertyGenericArgument,
    WrittenGenericInvocation,
    MemberRelationships,
    RouteGuardMembership(RouteGuardRole),
    RouteResolverMembership,
    RouteProviderMembership,
    RouteTargetMembership(RouteTargetRole),
    ReactiveFormsShape,
    FormlyShape,
    NgRxFactoryShape,
    JvmAnnotationClassification(crate::semantic_intelligence::JvmAnnotationTarget),
    HttpConsumerToEndpoint(HttpRelationship),
    HttpEndpoint { domain_revision: u64 },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RouteTargetRole {
    EagerComponent,
    LazyComponent,
    LazyChildren,
}

impl RouteTargetRole {
    pub(crate) fn slot(self) -> &'static str {
        match self {
            Self::EagerComponent => "angular:route-eager-component",
            Self::LazyComponent => "angular:route-lazy-component",
            Self::LazyChildren => "angular:route-lazy-children",
        }
    }

    #[cfg(feature = "angular")]
    pub(crate) const ALL: [Self; 3] = [Self::EagerComponent, Self::LazyComponent, Self::LazyChildren];

    #[cfg(feature = "angular")]
    pub(crate) fn relation(self) -> crate::layers::meta::semantic::SemanticRelation {
        use crate::layers::meta::semantic::SemanticRelation;
        match self {
            Self::EagerComponent | Self::LazyComponent => SemanticRelation::RouteMapsTo,
            Self::LazyChildren => SemanticRelation::LoadsChildren,
        }
    }
}

impl Output {
    pub(super) fn requires_native_type_identity(self) -> bool {
        matches!(self, Self::NativeTypeClassification | Self::NativePropertyGenericArgument)
    }
}

/// Existing route-to-guard relation contracts. Each role owns an independent
/// rule slot; a missing or competing recipe cannot suppress another role.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RouteGuardRole {
    Activate,
    Match,
    Deactivate,
    Load,
    ActivateChild,
}

impl RouteGuardRole {
    pub(crate) fn slot(self) -> &'static str {
        match self {
            Self::Activate => "angular:route-guard-activate",
            Self::Match => "angular:route-guard-match",
            Self::Deactivate => "angular:route-guard-deactivate",
            Self::Load => "angular:route-guard-load",
            Self::ActivateChild => "angular:route-guard-activate-child",
        }
    }

    #[cfg(feature = "angular")]
    pub(crate) const ALL: [Self; 5] = [Self::Activate, Self::Match, Self::Deactivate, Self::Load, Self::ActivateChild];

    #[cfg(feature = "angular")]
    pub(crate) fn relation(self) -> crate::layers::meta::semantic::SemanticRelation {
        use crate::layers::meta::semantic::SemanticRelation;
        match self {
            Self::Activate => SemanticRelation::GuardedBy,
            Self::Match => SemanticRelation::GuardedByCanMatch,
            Self::Deactivate => SemanticRelation::GuardedByCanDeactivate,
            Self::Load => SemanticRelation::GuardedByCanLoad,
            Self::ActivateChild => SemanticRelation::GuardedByCanActivateChild,
        }
    }

    #[cfg(feature = "angular")]
    pub(crate) fn contains_relation(relation: crate::layers::meta::semantic::SemanticRelation) -> bool {
        Self::ALL.iter().any(|role| role.relation() == relation)
    }
}

/// Ordered relationships emitted for an independently qualified member occurrence.
#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MemberRecipe {
    pub(crate) relationships: Vec<MemberRelationship>,
    pub(crate) required: bool,
    pub(crate) written_required: bool,
}

/// Projection of a selected, independently proved property type operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PropertyRecipe {
    pub(crate) owner: BaseRole,
    pub(crate) argument: usize,
    pub(crate) relation: crate::layers::meta::semantic::SemanticRelation,
}

impl PropertyRecipe {
    pub(super) fn decode(claim: &str) -> Option<Self> {
        use crate::layers::meta::semantic::SemanticRelation;
        let recipe: Self = serde_json::from_str(claim).ok()?;
        matches!((recipe.owner, recipe.relation), (BaseRole::DbContext, SemanticRelation::HasEntity))
            .then_some(recipe)
    }
}

/// Ordered written operands independently qualified by an invocation capture.
/// The recipe supplies presentation roles, never an external method identity.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WrittenGenericRecipe {
    pub(crate) owner: BaseRole,
    outputs: Vec<WrittenGenericOutput>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WrittenGenericOutput {
    argument: usize,
    relation: crate::layers::meta::semantic::SemanticRelation,
}

impl WrittenGenericRecipe {
    #[cfg(feature = "csharp")]
    pub(crate) fn project<'a>(
        &self,
        arguments: &crate::ir::invocation_evidence::WrittenTypeArguments<'a>,
    ) -> Vec<(
        crate::layers::meta::semantic::SemanticRelation,
        crate::ir::invocation_evidence::SourceSpan,
        &'a str,
    )> {
        self.outputs.iter().filter_map(|output| {
            let (span, written) = arguments.get(output.argument)?;
            Some((output.relation, span, written))
        }).collect()
    }

    pub(super) fn decode(claim: &str) -> Option<Self> {
        use crate::layers::meta::semantic::SemanticRelation::{MapsFrom, MapsTo};
        let recipe: Self = serde_json::from_str(claim).ok()?;
        let valid = recipe.owner == BaseRole::MappingProfile && matches!(recipe.outputs.as_slice(),
            [WrittenGenericOutput { relation: MapsFrom, .. } | WrittenGenericOutput { relation: MapsTo, .. }]
            | [WrittenGenericOutput { relation: MapsFrom, .. }, WrittenGenericOutput { relation: MapsTo, .. }]
            | [WrittenGenericOutput { relation: MapsTo, .. }, WrittenGenericOutput { relation: MapsFrom, .. }]);
        valid.then_some(recipe)
    }

    pub(super) fn valid_rule(&self, rule: &Definition) -> bool {
        rule.native_package == CLR_WRITTEN_AUTHORITY && exact_arity_clauses(
            rule,
            Atom::WrittenInvocationIdentity,
            |atom| match atom { Atom::WrittenGenericArity(arity) => Some(*arity), _ => None },
            |arity| self.outputs.iter().all(|output| output.argument < arity),
        )
    }
}

impl MemberRecipe {
    pub(crate) fn canonical_claim(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    pub(crate) fn decode(claim: &str) -> Option<Self> {
        use MemberRelationship::{Input, Output};
        let recipe: Self = serde_json::from_str(claim).ok()?;
        let valid = matches!(
            recipe.relationships.as_slice(),
            [Input | Output] | [Input, Output] | [Output, Input]
        );
        (valid && (!recipe.written_required || recipe.required)).then_some(recipe)
    }
}

/// Shadow-only contract. Domain revision is independent of the owning
/// knowledge package and descriptor revisions.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HttpRelationship {
    pub domain_revision: u64,
    pub destination: Endpoint,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Definition {
    pub id: String,
    pub native_package: String,
    pub export: String,
    pub descriptor: String,
    pub descriptor_revision: u64,
    pub claim: String,
    pub recognition: Vec<Vec<Condition>>,
}

/// These slots interpret qualified CLR type identities. They carry neither
/// package ownership nor assembly-version evidence.
pub(super) fn valid_native_type_rule(rule: &Definition, property: Option<PropertyRecipe>) -> bool {
    let valid_claim = match rule.descriptor.as_str() {
        CLR_BASE_SLOT => BaseRole::from_claim(&rule.claim).is_some(),
        CLR_ATTRIBUTE_SLOT => AttributeRole::from_claim(&rule.claim).is_some(),
        CLR_ENTITY_PROPERTY_SLOT => property.is_some(),
        _ => false,
    };
    valid_claim && rule.native_package == CLR_TYPE_AUTHORITY && exact_arity_clauses(
        rule,
        Atom::NativeTypeIdentity,
        |atom| match atom { Atom::NativeArity(arity) => Some(*arity), _ => None },
        |arity| match rule.descriptor.as_str() {
                CLR_BASE_SLOT => true,
                CLR_ATTRIBUTE_SLOT => arity == 0,
                CLR_ENTITY_PROPERTY_SLOT => property.is_some_and(|recipe| recipe.argument < arity),
                _ => false,
        },
    )
}

// Exact identity is a prerequisite of dispatch. Each recognition alternative
// must independently bound the operands it can select.
fn exact_arity_clauses(rule: &Definition, identity: Atom, arity_of: impl Fn(&Atom) -> Option<usize>, valid_arity: impl Fn(usize) -> bool) -> bool {
    !rule.recognition.is_empty() && rule.recognition.iter().all(|clause| {
        let Some(arity) = clause.iter().filter(|term| !term.negated).find_map(|term| arity_of(&term.atom)) else {
            return false;
        };
        valid_arity(arity) && clause.iter().all(|term| {
            arity_of(&term.atom).map_or_else(|| term.atom == identity && !term.negated,
                |expected| (expected == arity) != term.negated)
        })
    })
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Condition {
    pub atom: Atom,
    pub negated: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub(crate) enum Atom {
    PackageExport,
    NativeTypeIdentity,
    NativeArity(usize),
    WrittenInvocationIdentity,
    WrittenGenericArity(usize),
    ExactVersion(String),
    WrittenBoolean { property: String, value: bool },
    WrittenString { property: String, value: String },
    WrittenPresence { property: String },
    JvmAnnotationBoolean {
        member: String,
        value: bool,
        #[serde(default)]
        allow_default: bool,
    },
    JvmAnnotationString {
        member: String,
        value: String,
        #[serde(default)]
        allow_default: bool,
    },
    JvmFieldDescriptor(String),
}

impl Atom {
    #[cfg(feature = "angular")]
    pub(super) fn reference_applicability(
        &self,
        identity: super::Evidence,
        version: &str,
    ) -> super::Evidence {
        use super::Evidence;
        match self {
            Self::PackageExport => identity,
            Self::ExactVersion(required) if required == version => Evidence::Proved,
            Self::ExactVersion(_) => Evidence::Disproved,
            Self::WrittenBoolean { .. }
            | Self::WrittenString { .. }
            | Self::WrittenPresence { .. }
            | Self::JvmAnnotationBoolean { .. }
            | Self::JvmAnnotationString { .. }
            | Self::JvmFieldDescriptor(_)
            | Self::NativeTypeIdentity
            | Self::NativeArity(_)
            | Self::WrittenInvocationIdentity
            | Self::WrittenGenericArity(_) => Evidence::Unknown,
        }
    }

    pub(super) fn supported_by(&self, output: Output, rule: &Definition) -> bool {
        if output == Output::NgRxFactoryShape {
            return false;
        }
        if matches!(output, Output::ReactiveFormsShape | Output::FormlyShape) {
            return cfg!(feature = "angular") && matches!(self, Self::ExactVersion(_));
        }
        if output.requires_native_type_identity() {
            return matches!(self, Self::NativeTypeIdentity | Self::NativeArity(_));
        }
        if output == Output::WrittenGenericInvocation {
            return matches!(self, Self::WrittenInvocationIdentity | Self::WrittenGenericArity(_));
        }
        match self {
            Self::NativeTypeIdentity | Self::NativeArity(_) | Self::WrittenInvocationIdentity | Self::WrittenGenericArity(_) => false,
            Self::JvmFieldDescriptor(descriptor) => {
                #[cfg(all(feature = "angular", feature = "spring_boot"))]
                {
                    matches!(output, Output::JvmAnnotationClassification(crate::semantic_intelligence::JvmAnnotationTarget::Field))
                        && super::java_descriptor::field_descriptor_valid(descriptor)
                }
                #[cfg(not(all(feature = "angular", feature = "spring_boot")))]
                {
                    let _ = descriptor;
                    false
                }
            }
            Self::JvmAnnotationBoolean { member, .. } | Self::JvmAnnotationString { member, .. } => {
                (cfg!(all(feature = "angular", feature = "csharp", feature = "java"))
                    && matches!(output, Output::HttpEndpoint { .. })
                    || cfg!(all(feature = "angular", feature = "spring_boot"))
                        && matches!(output, Output::JvmAnnotationClassification(_)))
                    && !member.is_empty()
                    && !member.chars().any(char::is_whitespace)
            }
            Self::WrittenBoolean { .. } => output == Output::Classification,
            Self::WrittenString { .. } | Self::WrittenPresence { .. } => {
                #[cfg(feature = "angular")]
                {
                    use crate::angular_meta::class_role_authority::{CORE, SLOT};
                    output == Output::Classification
                        && rule.descriptor == SLOT
                        && rule.native_package == CORE
                }
                #[cfg(not(feature = "angular"))]
                {
                    let _ = rule;
                    false
                }
            }
            _ => true,
        }
    }

    pub(super) fn written_property(&self) -> Option<&str> {
        match self {
            Self::WrittenBoolean { property, .. }
            | Self::WrittenString { property, .. }
            | Self::WrittenPresence { property } => Some(property),
            _ => None,
        }
    }
}

#[cfg(feature = "angular")]
pub(super) fn role_fields(package: &Package) -> impl Iterator<Item = &str> {
    use crate::angular_meta::class_role_authority::{CORE, SLOT};
    package
        .rules
        .iter()
        .filter(|rule| rule.native_package == CORE && rule.descriptor == SLOT)
        .flat_map(|rule| rule.recognition.iter().flatten())
        .filter_map(|condition| condition.atom.written_property())
}
