//! Exact native Routes-root/object membership shared by providers and eager Component membership.
use crate::ir::typescript_resolution::{DeclarationId, TypeScriptAuthority};
use crate::ir::typescript_resolution::declaration_facets::{
    DeclarationFacet, ExpressionFacet, ExpressionValue,
};
#[cfg(feature = "angular")]
use crate::layers::meta::canonical_endpoint::{CanonicalEndpoint, RouteOccurrence};
#[cfg(feature = "angular")]
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};
#[cfg(feature = "angular")]
use crate::semantic_intelligence::typescript::proves_structure;

#[path = "route_guard_profile.rs"]
pub(super) mod guard_profile;

pub(super) fn contains(parent: &ExpressionFacet, child: &ExpressionFacet) -> bool {
    parent.start <= child.start && child.start < child.end && child.end <= parent.end
}

#[cfg(feature = "angular")]
fn root<'a>(authority: &'a TypeScriptAuthority, facet: &'a DeclarationFacet) -> Option<&'a DeclarationId> {
    let id = &facet.declaration;
    if !has_array_initializer(facet) {
        return None;
    }
    let (package, export) = super::bootstrap_references::route_type();
    if id.source == authority.source
        && id.source_hash == authority.source_hash
        && authority.declarations.contains(id)
    {
        if facet.type_annotation.is_some() {
            super::typed_provider_root::qualified_source_type(authority, facet, package, export)
        } else {
            super::typed_provider_root::satisfies_type(authority, facet, package, export)
        }
    } else {
        None
    }
}

/// Enrolled route projection can be applicable without any decorated class
/// in the source. Qualify the native root before requesting a plan.
#[cfg(feature = "angular")]
pub(crate) fn has_source_route_root(authority: &TypeScriptAuthority) -> bool {
    authority
        .declaration_facets
        .iter()
        .any(|facet| root(authority, facet).is_some())
}

pub(super) fn qualified_root(authority: &TypeScriptAuthority, facet: &DeclarationFacet) -> bool {
    let (package, export) = super::bootstrap_references::route_type();
    has_array_initializer(facet) && resolve_array_root_type(authority, facet, package, export).is_some()
}

fn has_array_initializer(facet: &DeclarationFacet) -> bool {
    facet.initializer
        .as_ref()
        .is_some_and(|value| matches!(value.value, ExpressionValue::Array(_)))
}

fn resolve_array_root_type<'a>(
    authority: &'a TypeScriptAuthority,
    facet: &'a DeclarationFacet,
    package: &str,
    export: &str,
) -> Option<&'a DeclarationId> {
    super::typed_provider_root::qualified_type(authority, facet, package, export)
        .or_else(|| super::typed_provider_root::satisfies_type(authority, facet, package, export))
}

#[cfg(feature = "angular")]
fn objects<'a>(
    authority: &'a TypeScriptAuthority,
    root: &'a DeclarationFacet,
    route_type: &'a DeclarationId,
    array: &'a ExpressionFacet,
    parent_path: &str,
    output: &mut Vec<RouteObject<'a>>,
) {
    let recipe = super::routing::fields::fields();
    let origin = &root.declaration;
    if !proves_structure(authority, origin, array) {
        return;
    }
    let ExpressionValue::Array(values) = &array.value else {
        return;
    };
    for object in values {
        if !contains(array, object) || !proves_structure(authority, origin, object) {
            continue;
        }
        let ExpressionValue::Object(fields) = &object.value else {
            continue;
        };
        // Spreads/computed/duplicate relevant fields cannot establish a unique object.
        let ([path, providers, children, component, lazy_component, lazy_children, resolve], opaque_field) =
            crate::semantic_intelligence::typescript::select_fields(
                fields,
                [
                    recipe.path,
                    super::route_providers::embedded_field(),
                    recipe.children,
                    super::route_targets::embedded_field(crate::semantic_intelligence::catalog::RouteTargetRole::EagerComponent),
                    super::route_targets::embedded_field(crate::semantic_intelligence::catalog::RouteTargetRole::LazyComponent),
                    super::route_targets::embedded_field(crate::semantic_intelligence::catalog::RouteTargetRole::LazyChildren),
                    super::route_resolvers::profile::embedded_field(),
                ],
            );
        if opaque_field
            || [&path, &providers, &children].iter().any(|selection| {
                matches!(selection, Err(crate::semantic_intelligence::Refusal::CompetingProof))
            })
        {
            continue;
        }
        let segment = if let Ok(path) = path {
            if !contains(object, path) {
                continue;
            }
            let Some(units) =
                authority.demanded_string_value(&origin.source, &origin.source_hash, path)
            else {
                continue;
            };
            let Ok(value) = String::from_utf16(&units) else {
                continue;
            };
            value
        } else {
            String::new()
        };
        let path = if parent_path.is_empty() {
            segment
        } else if segment.is_empty() {
            parent_path.to_owned()
        } else {
            format!("{parent_path}/{segment}")
        };
        output.push(RouteObject {
            root,
            route_type,
            object,
            fields,
            providers: providers.ok().filter(|value| contains(object, value)),
            component: component.ok().filter(|value| contains(object, value)),
            lazy_component,
            lazy_children,
            resolve,
            path: path.clone(),
        });
        if let Ok(children) = children
            && contains(object, children)
            && matches!(children.value, ExpressionValue::Array(_))
        {
            objects(authority, root, route_type, children, &path, output);
        }
    }
}

#[cfg(feature = "angular")]
pub(super) struct RouteObject<'a> {
    pub root: &'a DeclarationFacet,
    pub route_type: &'a DeclarationId,
    pub object: &'a ExpressionFacet,
    pub fields: &'a [(String, ExpressionFacet)],
    pub providers: Option<&'a ExpressionFacet>,
    pub component: Option<&'a ExpressionFacet>,
    pub lazy_component: Result<&'a ExpressionFacet, crate::semantic_intelligence::Refusal>,
    pub lazy_children: Result<&'a ExpressionFacet, crate::semantic_intelligence::Refusal>,
    pub resolve: Result<&'a ExpressionFacet, crate::semantic_intelligence::Refusal>,
    pub path: String,
}
#[cfg(feature = "angular")]
impl RouteObject<'_> {
    pub fn occurrence(&self, authority: &TypeScriptAuthority) -> RouteOccurrence {
        RouteOccurrence {
            root: (&self.root.declaration).into(),
            source: authority.source.clone(),
            source_hash: authority.source_hash.clone(),
            start: self.object.start,
            end: self.object.end,
        }
    }
    pub fn subject(&self, authority: &TypeScriptAuthority) -> EntityRef {
        let mut subject = EntityRef::new("angular", "Route", &self.path)
            .with_file(authority.source.to_string_lossy().into_owned());
        subject.canonical = Some(CanonicalEndpoint::RouteOccurrence {
            route_occurrence: self.occurrence(authority),
        });
        subject
    }
}
#[cfg(feature = "angular")]
pub(super) fn project(authority: &TypeScriptAuthority) -> Vec<RouteObject<'_>> {
    let mut objects_out = Vec::new();
    for facet in &authority.declaration_facets {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|s| s.root_facets += 1);
        if let Some(route_type) = root(authority, facet)
            && let Some(array) = &facet.initializer
        {
            objects(authority, facet, route_type, array, "", &mut objects_out);
        }
    }
    objects_out
}

#[cfg(feature = "angular")]
#[derive(Clone, Copy)]
enum FieldDemandKind {
    Ordinary,
    Mapping,
    Arrow,
}

#[cfg(feature = "angular")]
impl FieldDemandKind {
    fn covered(self, authority: &TypeScriptAuthority, generation: u32, field: &str) -> bool {
        match self {
            Self::Ordinary => authority.covers_acquisition(generation, &[field], &[]),
            Self::Mapping => authority.covers_mapping_acquisition(generation, &[field]),
            Self::Arrow => authority.covers_arrow_acquisition(generation, &[field]),
        }
    }
}

#[cfg(feature = "angular")]
pub(super) struct RouteDemand {
    slot: &'static str,
    output: crate::semantic_intelligence::catalog::Output,
    kind: FieldDemandKind,
}

#[cfg(feature = "angular")]
#[derive(Default)]
pub(crate) struct ProjectionFieldDemands {
    pub(crate) ordinary: std::collections::BTreeSet<String>,
    pub(crate) mapping: std::collections::BTreeSet<String>,
    pub(crate) arrow: std::collections::BTreeSet<String>,
}

#[cfg(feature = "angular")]
pub(super) fn uncovered_route_slots(
    authority: &TypeScriptAuthority,
    plan: &crate::semantic_intelligence::catalog::Plan<String>,
    enrolled: &super::class_role_authority::InstalledRouteProjection,
) -> Vec<RouteDemand> {
    use crate::semantic_intelligence::catalog::{Output, RouteGuardRole, RouteTargetRole, ROUTE_RESOLVER_SLOT};
    let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
    let mut demands = Vec::new();
    let mut nominate = |slot: &'static str, output, kind: FieldDemandKind| {
        if plan.route_fields(slot).any(|field| !kind.covered(authority, generation, field)) {
            demands.push(RouteDemand { slot, output, kind });
        }
    };
    if enrolled.guards_enrolled {
        for role in RouteGuardRole::ALL {
            nominate(role.slot(), Output::RouteGuardMembership(role), FieldDemandKind::Ordinary);
        }
    }
    if enrolled.resolvers_enrolled {
        nominate(ROUTE_RESOLVER_SLOT, Output::RouteResolverMembership, FieldDemandKind::Mapping);
    }
    if enrolled.providers_enrolled {
        nominate(crate::semantic_intelligence::catalog::ROUTE_PROVIDER_SLOT, Output::RouteProviderMembership, FieldDemandKind::Ordinary);
    }
    for role in RouteTargetRole::ALL {
        let applicable = if role == RouteTargetRole::LazyChildren { enrolled.children_enrolled } else { enrolled.components_enrolled };
        if applicable {
            let kind = if role == RouteTargetRole::EagerComponent { FieldDemandKind::Ordinary } else { FieldDemandKind::Arrow };
            nominate(role.slot(), Output::RouteTargetMembership(role), kind);
        }
    }
    demands
}

#[cfg(feature = "angular")]
pub(super) fn resolve_uncovered_route_fields(
    authority: &TypeScriptAuthority,
    plan: &crate::semantic_intelligence::catalog::Plan<String>,
    demands: &[RouteDemand],
    result: &mut ProjectionFieldDemands,
) {
    if demands.is_empty() {
        return;
    }
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| counts.route_demand_root_passes += 1);
    let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
    let (package, _) = super::bootstrap_references::route_type();
    let roots: std::collections::BTreeSet<_> = authority.declaration_facets.iter()
        .filter_map(|facet| root(authority, facet)).collect();
    for route_type in roots {
        let mut applicability = crate::semantic_intelligence::typescript::package_applicability(authority, route_type, package);
        for demand in demands {
            let Some(field) = super::route_field_profile::selected_field_with(plan, demand.slot, demand.output, &mut applicability) else { continue };
            if demand.kind.covered(authority, generation, field) {
                continue;
            }
            match demand.kind {
                FieldDemandKind::Ordinary => &mut result.ordinary,
                FieldDemandKind::Mapping => &mut result.mapping,
                FieldDemandKind::Arrow => &mut result.arrow,
            }.insert(field.to_owned());
        }
    }
}

/// The ordinary compilation consumes one set of source-owned route objects.
/// Preserve separate fallback ownership, canonical relationships and provider
/// relationships (providers also run when routing presentation is disabled).
#[cfg(feature = "angular")]
#[derive(Default)]
pub(crate) struct CompilationRoutes {
    pub(crate) eager_owned: Vec<(usize, usize)>,
    pub(crate) lazy_owned: Vec<(usize, usize)>,
    pub(crate) children_owned: Vec<(usize, usize)>,
    pub(crate) guard_owned: Vec<(usize, usize)>,
    pub(crate) kinds_owned: Vec<((usize, usize), &'static str)>,
    pub(crate) resolver_owned: Vec<(usize, usize)>,
    pub(crate) routing_edges: Vec<SemanticEdge>,
    pub(crate) provider_edges: Vec<SemanticEdge>,
    pub(crate) registrations:
        Option<crate::layers::meta::resolver_registrations::ResolverRegistrations>,
}

#[cfg(feature = "angular")]
pub(crate) fn compile_routes(
    authority: &TypeScriptAuthority,
    routing_enabled: bool,
    needs_ownership: bool,
    installed: Option<&super::class_role_authority::InstalledRouteProjection>,
) -> CompilationRoutes {
    let routes = project(authority);
    let mut result = CompilationRoutes::default();
    let plans = route_plans(authority, installed);
    if routing_enabled {
        if needs_ownership {
            result.eager_owned = super::route_components::owned_objects(&routes);
            result.lazy_owned = super::route_lazy_components::owned_objects(&routes);
            result.children_owned = super::route_load_children::owned_objects(&routes);
            if installed.is_none_or(|routes| !routes.guards_enrolled) {
                super::route_guards::record_ownership(&routes, &mut result);
            }
            result.resolver_owned = super::route_resolvers::owned_objects(&routes);
        }
        use crate::semantic_intelligence::catalog::RouteTargetRole;
        let resolver = plans.resolvers.map_or_else(Default::default, |plan| {
            super::route_resolvers::project_selected_with_plan(authority, &routes, plan)
        });
        result.routing_edges = resolver.edges;
        result.registrations = Some(resolver.registrations);
        if let Some(plan) = plans.guards {
            result.routing_edges.extend(super::route_guards::project_selected(authority, &routes, plan));
        }
        let targets: Vec<_> = [(RouteTargetRole::LazyChildren, plans.children), (RouteTargetRole::EagerComponent, plans.components), (RouteTargetRole::LazyComponent, plans.components)]
            .into_iter().filter_map(|(role, plan)| Some((role, plan?))).collect();
        result.routing_edges.extend(super::route_targets::project_targets(authority, &routes, &targets));
    }
    result.provider_edges = plans.providers.map_or_else(Vec::new, |plan| {
        super::route_providers::project_selected_with_plan(authority, &routes, plan)
    });
    result
}

#[cfg(feature = "angular")]
type RoutePlan<'a> = Option<&'a crate::semantic_intelligence::catalog::Plan<String>>;

#[cfg(feature = "angular")]
struct RoutePlans<'a> {
    providers: RoutePlan<'a>,
    guards: RoutePlan<'a>,
    resolvers: RoutePlan<'a>,
    components: RoutePlan<'a>,
    children: RoutePlan<'a>,
}

#[cfg(feature = "angular")]
fn route_plans<'a>(authority: &TypeScriptAuthority, installed: Option<&'a super::class_role_authority::InstalledRouteProjection>) -> RoutePlans<'a> {
    let current = installed.and_then(|routes| routes.current_for(authority));
    let guards = if installed.is_some_and(|routes| routes.guards_enrolled) { current } else { Some(guard_profile::plan()) };
    let resolvers = if installed.is_some_and(|routes| routes.resolvers_enrolled) { current } else { Some(super::route_resolvers::profile::plan()) };
    let components = if installed.is_some_and(|routes| routes.components_enrolled) { current } else { Some(super::route_targets::plan()) };
    let children = if installed.is_some_and(|routes| routes.children_enrolled) { current } else { Some(super::route_targets::plan()) };
    let providers = if installed.is_some_and(|routes| routes.providers_enrolled) { current } else { Some(super::route_providers::plan()) };
    RoutePlans { guards, resolvers, components, children, providers }
}

/// Admission can request one relationship family or several. Lazily share
/// native route ownership without evaluating irrelevant relationship families.
#[cfg(feature = "angular")]
pub(crate) struct RouteReplay<'a> {
    authority: &'a TypeScriptAuthority,
    routes: std::cell::OnceCell<Vec<RouteObject<'a>>>,
    plans: RoutePlans<'a>,
}

#[cfg(feature = "angular")]
impl<'a> RouteReplay<'a> {
    pub(crate) fn new(authority: &'a TypeScriptAuthority, installed: Option<&'a super::class_role_authority::InstalledRouteProjection>) -> Self {
        let plans = route_plans(authority, installed);
        Self {
            authority,
            routes: std::cell::OnceCell::new(),
            plans,
        }
    }

    fn routes(&self) -> &[RouteObject<'a>] {
        self.routes.get_or_init(|| project(self.authority))
    }

    pub(crate) fn resolvers(&self) -> super::route_resolvers::ResolverProjection {
        self.plans.resolvers.map_or_else(Default::default, |plan| {
            super::route_resolvers::project_selected_with_plan(self.authority, self.routes(), plan)
        })
    }

    pub(crate) fn guards(&self, relation: SemanticRelation) -> Vec<SemanticEdge> {
        self.plans.guards.map_or_else(Vec::new, |plan| {
            super::route_guards::project_relation(self.authority, self.routes(), relation, plan)
        })
    }

    pub(crate) fn all_guards(&self) -> Vec<SemanticEdge> {
        self.plans.guards.map_or_else(Vec::new, |plan| {
            super::route_guards::project_selected(self.authority, self.routes(), plan)
        })
    }

    pub(crate) fn children(&self) -> Vec<SemanticEdge> {
        self.plans.children.map_or_else(Vec::new, |plan| super::route_targets::project_selected(self.authority, self.routes(), crate::semantic_intelligence::catalog::RouteTargetRole::LazyChildren, plan))
    }

    pub(crate) fn eager(&self) -> Vec<SemanticEdge> {
        self.plans.components.map_or_else(Vec::new, |plan| super::route_targets::project_selected(self.authority, self.routes(), crate::semantic_intelligence::catalog::RouteTargetRole::EagerComponent, plan))
    }

    pub(crate) fn lazy(&self) -> Vec<SemanticEdge> {
        self.plans.components.map_or_else(Vec::new, |plan| super::route_targets::project_selected(self.authority, self.routes(), crate::semantic_intelligence::catalog::RouteTargetRole::LazyComponent, plan))
    }

    pub(crate) fn all_components(&self) -> Vec<SemanticEdge> {
        use crate::semantic_intelligence::catalog::RouteTargetRole;
        self.plans.components.map_or_else(Vec::new, |plan| {
            super::route_targets::project_targets(self.authority, self.routes(), &[(RouteTargetRole::EagerComponent, plan), (RouteTargetRole::LazyComponent, plan)])
        })
    }

    pub(crate) fn providers(&self) -> Vec<SemanticEdge> {
        self.plans.providers.map_or_else(Vec::new, |plan| super::route_providers::project_selected_with_plan(self.authority, self.routes(), plan))
    }
}
