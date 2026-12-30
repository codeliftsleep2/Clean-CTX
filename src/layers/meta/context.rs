//! Borrowed, compilation-scoped evidence shared by meta-layers.

use std::path::Path;

use crate::compression::Fidelity;
use crate::config::CleanCtxConfig;
use crate::layers::meta::semantic::SemanticEdge;
use crate::meta_util::LexicalRegions;

use super::MetaLayerOutput;

/// Parser-owned first-base evidence for one structured class declaration.
/// Framework layers may classify only the exact written forms they support.
pub struct StructuredClassBase {
    pub owner: String,
    pub written: String,
}

/// Marker and semantic results produced by one applicable meta-layer.
#[derive(Debug, Default)]
pub struct MetaLayerEvaluation {
    pub output: Option<MetaLayerOutput>,
    pub semantic_edges: Vec<SemanticEdge>,
    pub semantic_dependencies: Vec<crate::layers::meta::semantic::SemanticDependency>,
}

/// Additive owned transport; the existing public evaluation shape stays intact.
#[derive(Debug, Default)]
pub struct MetaLayerOwnedEvaluation {
    #[cfg(all(feature = "angular", feature = "csharp"))]
    pub(crate) http_requests: Vec<crate::angular_meta::rx::RequestFact>,
    pub(crate) resolver_registration_scope: Option<bool>,
    pub evaluation: MetaLayerEvaluation,
    pub(crate) resolver_registrations: Option<super::resolver_registrations::ResolverRegistrations>,
}

impl From<MetaLayerEvaluation> for MetaLayerOwnedEvaluation {
    fn from(evaluation: MetaLayerEvaluation) -> Self {
        Self {
            #[cfg(all(feature = "angular", feature = "csharp"))]
            http_requests: Vec::new(),
            evaluation,
            resolver_registrations: None,
            resolver_registration_scope: None,
        }
    }
}

/// Immutable inputs and shared lexical evidence for one meta-layer pass.
pub struct MetaLayerContext<'a> {
    #[cfg(feature = "typescript")]
    pub(crate) typescript_authority:
        Option<&'a crate::ir::typescript_resolution::TypeScriptAuthority>,
    pub source: &'a str,
    pub path: &'a Path,
    pub class_captures: &'a [String],
    pub paired_class_captures: &'a [(String, String)],
    /// Parser-owned declaration identifiers when a language provides them.
    pub structured_declarations: Option<&'a [(String, String)]>,
    /// Parser-owned first class-base references when a language provides them.
    pub structured_class_bases: Option<&'a [StructuredClassBase]>,
    /// Class-role decisions borrow the current C# compilation and its plan.
    #[cfg(feature = "dotnet")]
    pub(crate) csharp_roles: Option<&'a crate::dotnet_meta::semantic::RoleDecisions<'a>>,
    #[cfg(feature = "dotnet")]
    pub(crate) csharp_class_sites: Option<&'a [Option<crate::ir::csharp_resolution::CSharpSourceSpan>]>,
    pub fidelity: Fidelity,
    pub config: Option<&'a CleanCtxConfig>,
    pub lexical_regions: &'a LexicalRegions,
    /// Compiler-owned evidence; absence means no upstream parse was supplied.
    pub(crate) invocation_evidence:
        Option<&'a crate::ir::invocation_evidence::InvocationEvidenceView<'a>>,
    #[cfg(feature = "spring_boot")]
    pub(crate) spring_applicable: Option<bool>,
    #[cfg(feature = "spring_boot")]
    pub(crate) spring_class_offsets: Option<&'a [usize]>,
    #[cfg(feature = "spring_boot")]
    pub(crate) spring_field_parity: Option<&'a crate::spring_meta::annotations::FieldParity<'a>>,
    #[cfg(feature = "angular")]
    pub(crate) typescript_tree: Option<&'a tree_sitter::Tree>,
    #[cfg(feature = "angular")]
    pub(crate) installed_angular_roles:
        Option<&'a crate::angular_meta::class_role_authority::InstalledRolePlan>,
    #[cfg(feature = "angular")]
    pub(crate) written_shape_witnesses_current: Option<bool>,
    #[cfg(feature = "typescript")]
    pub(crate) angular_initializers:
        Option<&'a [crate::angular_meta::inject_evidence::ClassInitializerEvidence]>,
    #[cfg(feature = "typescript")]
    pub(crate) ngrx_service_dispatches:
        Option<&'a [crate::angular_meta::ngrx::service_owners::ServiceDispatch]>,
    #[cfg(feature = "typescript")]
    pub(crate) ngrx_constructor_dispatches:
        Option<&'a [crate::angular_meta::ngrx::constructors::ConstructorDispatch]>,
    #[cfg(feature = "typescript")]
    pub(crate) ngrx_legacy_transitions:
        Option<&'a [crate::angular_meta::ngrx::transitions::LegacyTransition]>,
    #[cfg(feature = "typescript")]
    pub(crate) ngrx_legacy_discriminants:
        Option<&'a [crate::angular_meta::ngrx::discriminants::LegacyDiscriminantEvidence]>,
    #[cfg(feature = "typescript")]
    pub(crate) ngrx_class_actions:
        Option<&'a [crate::angular_meta::ngrx::legacy::ClassActionEvidence]>,
    #[cfg(feature = "typescript")]
    pub(crate) ngrx_selector_declarations:
        Option<&'a [crate::angular_meta::ngrx::selector_declarations::SelectorDeclarationEvidence]>,
}

impl<'a> MetaLayerContext<'a> {
    pub fn new(
        source: &'a str,
        path: &'a Path,
        class_captures: &'a [String],
        paired_class_captures: &'a [(String, String)],
        fidelity: Fidelity,
        config: Option<&'a CleanCtxConfig>,
        lexical_regions: &'a LexicalRegions,
    ) -> Self {
        Self {
            source,
            path,
            class_captures,
            paired_class_captures,
            #[cfg(feature = "typescript")]
            typescript_authority: None,
            structured_declarations: None,
            structured_class_bases: None,
            #[cfg(feature = "dotnet")]
            csharp_roles: None,
            #[cfg(feature = "dotnet")]
            csharp_class_sites: None,
            fidelity,
            config,
            lexical_regions,
            invocation_evidence: None,
            #[cfg(feature = "spring_boot")]
            spring_applicable: None,
            #[cfg(feature = "spring_boot")]
            spring_class_offsets: None,
            #[cfg(feature = "spring_boot")]
            spring_field_parity: None,
            #[cfg(feature = "angular")]
            typescript_tree: None,
            #[cfg(feature = "angular")]
            installed_angular_roles: None,
            #[cfg(feature = "angular")]
            written_shape_witnesses_current: None,
            #[cfg(feature = "typescript")]
            angular_initializers: None,
            #[cfg(feature = "typescript")]
            ngrx_class_actions: None,
            #[cfg(feature = "typescript")]
            ngrx_selector_declarations: None,
            #[cfg(feature = "typescript")]
            ngrx_legacy_transitions: None,
            #[cfg(feature = "typescript")]
            ngrx_legacy_discriminants: None,
            #[cfg(feature = "typescript")]
            ngrx_constructor_dispatches: None,
            #[cfg(feature = "typescript")]
            ngrx_service_dispatches: None,
        }
    }
}
