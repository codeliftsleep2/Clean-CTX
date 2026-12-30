// src/layers/meta/semantic.rs
//
// Semantic relationship types shared by all meta-layers.
//
// Meta-layers discover framework-specific relationships while parsing a
// source file (injects, routes, dispatches, ...). Today those relationships
// are flattened into Phi text markers only. This module defines the
// structured SemanticEdge form so the same discovery can feed the IR
// InferenceLayer and (later) a workspace index.
//
// Identity model (semantic plan U1): an entity is identified by
// (domain, entity_type, name). The originating file is metadata, NOT part
// of the identity -- the same entity referenced from another file must
// compare equal.
//
// Semantic edges are structural facts: implicit confidence 1.0, provenance
// tracked via `layer`. They coexist with InferenceEdges (which carry
// explicit confidence + InferenceSource) in the InferenceLayer. There is no
// InferenceSource field on SemanticEdge (plan section 7, item 9).
//
// Tier discipline: this module must NEVER import from `crate::ir` -- ir
// imports from here, never the reverse (import-cycle mitigation in the
// semantic plan).

/// External source state consulted while deriving a semantic projection.
#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct SemanticDependency {
    pub file_path: String,
    pub source_hash: Option<String>,
}

impl SemanticDependency {
    pub fn current(file_path: String) -> Self {
        let source_hash = Self::read_hash(&file_path);
        Self {
            file_path,
            source_hash,
        }
    }

    pub fn is_current(&self) -> bool {
        Self::read_hash(&self.file_path) == self.source_hash
    }

    pub(crate) fn read_hash(path: &str) -> Option<String> {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| counts.semantic_dependency_hash_reads += 1);
        std::fs::read(path)
            .ok()
            .map(|bytes| crate::cache::content_hash(&bytes))
    }

    pub(crate) fn revisions_current<'a>(
        revisions: impl IntoIterator<Item = (&'a str, Option<&'a str>)>,
    ) -> bool {
        Self::revisions_current_in(revisions, &mut std::collections::HashMap::new())
    }

    /// Share observations across dependency groups within one operation.
    pub(crate) fn revisions_current_in<'a>(
        revisions: impl IntoIterator<Item = (&'a str, Option<&'a str>)>,
        observed: &mut std::collections::HashMap<&'a str, Option<String>>,
    ) -> bool {
        revisions.into_iter().all(|(path, expected)| {
            observed
                .entry(path)
                .or_insert_with(|| Self::read_hash(path))
                .as_deref()
                == expected
        })
    }

    pub(crate) fn revision(&self) -> (&str, Option<&str>) {
        (self.file_path.as_str(), self.source_hash.as_deref())
    }

    pub(crate) fn all_current(dependencies: &[Self]) -> bool {
        Self::revisions_current(dependencies.iter().map(Self::revision))
    }

    /// Confirm that every required revision was recorded before consulting
    /// the filesystem. Unrelated historical witnesses do not enter this check.
    #[cfg(feature = "angular")]
    pub(crate) fn recorded_current<'a, Required>(recorded: &[Self], required: Required) -> bool
    where
        Required: IntoIterator<Item = &'a Self>,
        Required::IntoIter: Clone,
    {
        let required = required.into_iter();
        if required.clone().next().is_none() {
            return true;
        }
        let recorded: std::collections::HashSet<_> = recorded
            .iter()
            .map(|dependency| {
                (dependency.file_path.as_str(), dependency.source_hash.as_deref())
            })
            .collect();
        required.clone().all(|dependency| {
            recorded.contains(&(
                dependency.file_path.as_str(),
                dependency.source_hash.as_deref(),
            ))
        }) && Self::revisions_current(required.map(Self::revision))
    }
}
/// A structured reference to a framework entity.
///
/// `PartialEq`/`Hash` cover only (domain, entity_type, name) -- `file` is
/// excluded so identity matching works across files (plan U1/U2).
#[derive(Debug, Clone, serde::Serialize)]
pub struct EntityRef {
    /// Framework domain (e.g. "angular", "ngrx", "dotnet", "spring").
    pub domain: &'static str,
    /// Entity kind (e.g. "Component", "Service", "Action").
    pub entity_type: &'static str,
    /// Entity name (e.g. "UserComponent", "UserService").
    pub name: String,
    /// Originating file (pipeline file_id). None for local-only entities.
    pub file: Option<String>,
    /// Internal canonical evidence; presentation equality and JSON stay unchanged.
    #[serde(skip)]
    pub(crate) canonical: Option<super::canonical_endpoint::CanonicalEndpoint>,
}

/// Provenance marker for a self-`Defines` registration record that represents
/// an independently proven semantic role, not source declaration authority.
/// The workspace write boundary consumes these records as occurrences only;
/// they never enter the relationship graph.
pub const SEMANTIC_ROLE_REGISTRATION_LAYER: &str = "semantic-role";

impl EntityRef {
    /// Build an entity reference with no file provenance.
    pub fn new(domain: &'static str, entity_type: &'static str, name: impl Into<String>) -> Self {
        Self {
            domain,
            entity_type,
            name: name.into(),
            file: None,
            canonical: None,
        }
    }

    /// Builder: attach the originating file (pipeline `file_id`).
    pub fn with_file(mut self, file: String) -> Self {
        self.file = Some(file);
        self
    }
}

impl PartialEq for EntityRef {
    fn eq(&self, other: &Self) -> bool {
        self.domain == other.domain
            && self.entity_type == other.entity_type
            && self.name == other.name
    }
}

impl Eq for EntityRef {}

impl std::hash::Hash for EntityRef {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.domain.hash(state);
        self.entity_type.hash(state);
        self.name.hash(state);
    }
}

/// The typed relationship between two entities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize, serde::Serialize)]
pub enum SemanticRelation {
    // ---- Angular ----
    /// A written native bootstrap call references this Component at argument 0.
    DeclaresBootstrapRoot,
    /// A written native legacy bootstrap call names this exact NgModule argument.
    DeclaresBootstrapModule,
    /// A written native bootstrap call references this named config at argument 1.
    UsesApplicationConfig,
    /// Written named native config inputs; no evaluated provider union.
    IncludesApplicationConfig,
    /// A written native provideRouter call names this route configuration.
    ProvidesRouteConfig,
    /// Component injects a Service via constructor/DI.
    Injects,
    /// An Angular declaration registers a provider token in its own scope.
    RegistersProvider,
    /// A Component declares a token through its viewProviders metadata position.
    RegistersViewProvider,
    /// A proven provider token is implemented by a class reference.
    ProviderUsesClass,
    /// A proven provider token is produced by a factory reference.
    ProviderUsesFactory,
    /// A proven provider token is backed by a value reference or literal.
    ProviderUsesValue,
    /// A provider occurrence aliases its token to another token; no satisfaction implied.
    ProviderUsesExisting,
    /// Component declares an `@Input` field.
    HasInput,
    /// Component declares an `@Output` field.
    HasOutput,
    /// Component binds a model (ngModel / forms model).
    HasModel,
    /// Component exposes a CSS selector.
    HasSelector,
    /// Component references a template.
    HasTemplate,
    /// Component references a stylesheet.
    HasStyle,
    /// NgModule declares a component/directive/pipe.
    DeclaresInModule,
    /// NgModule or standalone Component imports an eligible module/declaration.
    ImportsModule,
    /// NgModule re-exports from another module.
    ExportsFromModule,
    /// A route maps to a component.
    RouteMapsTo,
    /// Canonical canActivate written use; noncanonical older rows remain legacy.
    GuardedBy,
    /// Exact resolve written use for canonical routes; no key or execution certification.
    ResolvedBy,
    // ---- NgRx ----
    /// A component/effect dispatches an action.
    Dispatches,
    /// An exact NgRx store configuration registers a reducer declaration.
    RegistersReducer,
    /// A neutral TypeScript object member takes its value from a declaration.
    ReferencesValue,
    /// A component/effect selects from the store.
    Selects,
    /// An effect handles an action.
    HandlesAction,
    /// An effect calls a service method.
    CallsService,
    /// A component/effect has a store reference.
    HasStore,
    /// An action triggers a reducer state transition.
    TriggersReducer,
    /// An effect produces/dispatches a success/failure action.
    ProducesAction,
    // ---- .NET / cross-domain testing ----
    /// A controller exposes an action method.
    ControllerAction,
    /// A controller/action has a route attribute.
    HasRoute,
    /// A DbContext exposes an entity set.
    HasEntity,
    /// An entity relates to another entity.
    EntityRelationship,
    /// An AutoMapper profile maps from a source type.
    MapsFrom,
    /// An AutoMapper profile maps to a destination type.
    MapsTo,
    /// A SignalR hub method targets a client method.
    HubMethodTargets,
    /// A test artifact exercises a production class/SUT.
    Tests,
    // ---- Spring ----
    /// A controller autowires a service.
    Autowired,
    /// A controller endpoint maps to a handler.
    EndpointMapsTo,
    /// A configuration class produces a bean.
    BeanProduces,
    /// A properties class backs a `@ConfigurationProperties` binding.
    ConfigurationProperties,
    // ---- Generic ----
    /// A class extends another.
    Extends,
    /// A class implements an interface.
    Implements,
    /// A module/file defines an entity.
    Defines,
    /// One symbol calls another.
    Calls,
    /// A class names a type in a source-language base list without enough
    /// local evidence to classify the relationship as `Extends` or
    /// `Implements`. Its object is an unresolved `builtin / TypeRef`.
    HasBaseType,
    /// A class declares a constructor parameter with the written type.
    ///
    /// This is a source-signature fact, not proof of runtime dependency
    /// injection or container registration. Its object is an unresolved
    /// `builtin / TypeRef` identity.
    HasConstructorParameterType,
    // Appended to preserve existing enum variant positions and named JSON values.
    /// Exact written canMatch use; no runtime applicability or callable certification.
    GuardedByCanMatch,
    /// Exact written canDeactivate use.
    GuardedByCanDeactivate,
    /// Exact written canLoad use; no runtime/version/deprecation claim.
    GuardedByCanLoad,
    /// Exact written canActivateChild use; no inherited applicability claim.
    GuardedByCanActivateChild,
    /// A route lazily loads a declaration-proven Module or route configuration.
    LoadsChildren,
}

/// Call-specific evidence carried by a `Calls` semantic edge.
///
/// Arity is EDGE EVIDENCE, never entity identity: it participates in edge
/// occurrence identity (`WorkspaceIndex`) but never in `EntityKey`, and it is
/// never encoded into an entity name. The explicit argument count is what the
/// call site actually wrote — extension-method receivers are excluded and
/// optional/`params` compatibility is not evaluated.
///
/// It is a WRITTEN-shape count, never an arity proof, and `has_spread` is what
/// keeps that distinction visible: `foo(a)` and `foo(...args)` both report
/// `explicit_arg_count = 1`, but only the first is exact — the second expands
/// at run time into an unknown number of arguments. The qualifier participates
/// in edge-occurrence identity too, so those two facts can never collapse into
/// a single occurrence.
///
/// No consumer may treat `explicit_arg_count` as proof of exact
/// runtime/declaration arity compatibility on its own, and no consumer may
/// classify an arity resolution as uniquely resolved from this count alone.
/// Exact-arity reasoning requires `has_spread == false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize, serde::Serialize)]
pub struct CallEvidence {
    /// Number of explicitly written argument nodes at the call site. A spread
    /// argument (`foo(...args)`) counts once; its expanded count is unknown.
    pub explicit_arg_count: usize,

    /// Whether at least one written argument expands at run time.
    ///
    /// `true` means `explicit_arg_count` is a written-node count and never the
    /// runtime/declared arity, so it must not be read as exact-arity evidence.
    /// `false` means every written argument is exactly one argument. Skipped
    /// when `false`, so an exact call edge keeps its byte-identical serialized
    /// shape and the qualifier appears only where it actually matters.
    #[serde(default, skip_serializing_if = "spread_is_absent")]
    pub has_spread: bool,
}

impl CallEvidence {
    /// Build call evidence from an observed written argument count and its
    /// spread qualifier.
    pub fn new(explicit_arg_count: usize, has_spread: bool) -> Self {
        Self {
            explicit_arg_count,
            has_spread,
        }
    }
}

/// `skip_serializing_if` predicate for [`CallEvidence::has_spread`]: an exact
/// call edge must serialize exactly as it did before the qualifier existed.
fn spread_is_absent(has_spread: &bool) -> bool {
    !has_spread
}

/// A structured semantic relationship between two entities.
///
/// Semantic edges are structural facts discovered by meta-layer parsing:
/// implicit confidence 1.0, no InferenceSource, provenance carried in
/// `layer` (e.g. "angular", "ngrx"). Duplicates are NOT removed during
/// per-file extraction -- deduplication happens at the workspace index
/// boundary (plan U2).
#[derive(Debug, Clone, serde::Serialize)]
pub struct SemanticEdge {
    /// The typed relationship.
    pub relation: SemanticRelation,
    /// Source entity.
    pub subject: EntityRef,
    /// Target entity.
    pub object: EntityRef,
    /// Provenance layer (e.g. "angular", "ngrx", "dotnet", "spring").
    pub layer: &'static str,
    /// Optional relation-specific evidence. `None` for every relation that
    /// carries none (all framework relations today); `Some` for
    /// `SemanticRelation::Calls`, whose occurrence identity additionally
    /// depends on the observed written argument count AND its spread
    /// qualifier.
    ///
    /// Skipped when absent so the serialized shape of existing (non-call)
    /// edges is unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call_evidence: Option<CallEvidence>,
}

/// The relationships that project a declaration's input or output field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub(crate) enum MemberRelationship {
    #[serde(rename = "HasInput")]
    Input,
    #[serde(rename = "HasOutput")]
    Output,
}

impl MemberRelationship {
    pub(crate) fn project(self, subject: EntityRef, field: &str) -> SemanticEdge {
        let (relation, entity_type) = match self {
            Self::Input => (SemanticRelation::HasInput, "InputField"),
            Self::Output => (SemanticRelation::HasOutput, "OutputField"),
        };
        let layer = subject.domain;
        SemanticEdge {
            relation,
            subject,
            object: EntityRef::new(layer, entity_type, field),
            layer,
            call_evidence: None,
        }
    }
}

#[cfg(any(feature = "angular", feature = "csharp"))]
type ExactEndpointKey<'a> = (
    &'a crate::layers::meta::semantic::EntityRef,
    &'a Option<String>,
    &'a Option<crate::layers::meta::canonical_endpoint::CanonicalEndpoint>,
);
#[cfg(any(feature = "angular", feature = "csharp"))]
pub(crate) type ExactEdgeKey<'a> = (SemanticRelation, &'static str, ExactEndpointKey<'a>, ExactEndpointKey<'a>);

#[cfg(any(feature = "angular", feature = "csharp"))]
pub(crate) fn exact_edge_key(edge: &SemanticEdge) -> ExactEdgeKey<'_> {
    (
        edge.relation,
        edge.layer,
        (&edge.subject, &edge.subject.file, &edge.subject.canonical),
        (&edge.object, &edge.object.file, &edge.object.canonical),
    )
}

#[cfg(feature = "angular")]
pub(crate) fn admits_exact_subset<'a>(
    projected: &[SemanticEdge],
    edges: impl Iterator<Item = &'a SemanticEdge>,
) -> bool {
    let expected: std::collections::HashSet<_> = projected.iter().map(exact_edge_key).collect();
    edges.into_iter().all(|edge| edge.call_evidence.is_none() && expected.contains(&exact_edge_key(edge)))
}

#[cfg(feature = "angular")]
pub(crate) fn admits_complete_relation(projected: &[SemanticEdge], edges: &[SemanticEdge], relation: SemanticRelation) -> bool {
    let expected: std::collections::HashSet<_> = projected.iter().map(exact_edge_key).collect();
    let mut actual = std::collections::HashSet::new();
    for edge in edges.iter().filter(|edge| edge.relation == relation) {
        if edge.call_evidence.is_some() { return false; }
        actual.insert(exact_edge_key(edge));
    }
    actual == expected
}

#[cfg(test)]
#[path = "../../tests/layers/meta/semantic.rs"]
mod tests;
