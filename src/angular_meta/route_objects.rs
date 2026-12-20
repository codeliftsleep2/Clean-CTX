//! Exact native Routes-root/object membership shared by providers and eager Component membership.
use crate::ir::typescript_resolution::{DeclarationId, TypeScriptAuthority};
use crate::ir::typescript_resolution::declaration_facets::{
    DeclarationFacet, ExpressionFacet, ExpressionValue,
};
#[cfg(feature = "angular")]
use crate::layers::meta::canonical_endpoint::{CanonicalEndpoint, RouteOccurrence};
#[cfg(feature = "angular")]
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};

#[path = "route_guard_profile.rs"]
pub(super) mod guard_profile;

pub(super) fn contains(parent: &ExpressionFacet, child: &ExpressionFacet) -> bool {
    parent.start <= child.start && child.start < child.end && child.end <= parent.end
}

#[cfg(feature = "angular")]
fn structure(authority: &TypeScriptAuthority, value: &ExpressionFacet) -> bool {
    authority.admits_demanded_structure(&authority.source, &authority.source_hash, value)
}

#[cfg(feature = "angular")]
pub(super) fn unique<'a>(
    fields: &'a [(String, ExpressionFacet)],
    name: &str,
) -> Option<&'a ExpressionFacet> {
    crate::semantic_intelligence::typescript::select_field(fields, name).ok()
}

#[cfg(feature = "angular")]
fn root<'a>(authority: &'a TypeScriptAuthority, facet: &'a DeclarationFacet) -> Option<&'a DeclarationId> {
    let id = &facet.declaration;
    let (package, export) = super::bootstrap_references::route_type();
    if id.source == authority.source
        && id.source_hash == authority.source_hash
        && authority.declarations.contains(id)
        && (facet.type_annotation.is_none()
            || super::typed_provider_root::admits(authority, facet, package, export))
    {
        qualified_root_type(authority, facet)
    } else {
        None
    }
}

pub(super) fn qualified_root(authority: &TypeScriptAuthority, facet: &DeclarationFacet) -> bool {
    qualified_root_type(authority, facet).is_some()
}

fn qualified_root_type<'a>(authority: &'a TypeScriptAuthority, facet: &'a DeclarationFacet) -> Option<&'a DeclarationId> {
    if !facet
        .initializer
        .as_ref()
        .is_some_and(|value| matches!(value.value, ExpressionValue::Array(_)))
    {
        return None;
    }
    let (package, export) = super::bootstrap_references::route_type();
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
    if !structure(authority, array) {
        return;
    }
    let ExpressionValue::Array(values) = &array.value else {
        return;
    };
    for object in values {
        if !contains(array, object) || !structure(authority, object) {
            continue;
        }
        let ExpressionValue::Object(fields) = &object.value else {
            continue;
        };
        // Spreads/computed/duplicate relevant fields cannot establish a unique object.
        let [path, providers, children, component, lazy_component, lazy_children, resolve] =
            crate::semantic_intelligence::typescript::select_fields(
                fields,
                [
                    recipe.path,
                    recipe.providers,
                    recipe.children,
                    recipe.component,
                    recipe.lazy_component,
                    recipe.lazy_children,
                    recipe.resolve,
                ],
            );
        if fields.iter().any(|(name, _)| name.is_empty())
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
                authority.demanded_string_value(&authority.source, &authority.source_hash, path)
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
pub(crate) fn uncovered_guard_fields(
    authority: &TypeScriptAuthority,
    plan: &crate::semantic_intelligence::catalog::Plan<String>,
) -> std::collections::BTreeSet<String> {
    use crate::semantic_intelligence::catalog::RouteGuardRole;
    let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
    let uncovered: std::collections::BTreeSet<_> = plan.guard_fields.iter()
        .map(String::as_str)
        .filter(|field| !authority.covers_acquisition(generation, &[*field], &[]))
        .collect();
    if uncovered.is_empty() {
        return Default::default();
    }
    let roots: std::collections::BTreeSet<_> = authority.declaration_facets.iter()
        .filter_map(|facet| root(authority, facet)).collect();
    roots.into_iter().flat_map(|route_type| {
        super::route_guards::resolve_recipes(authority, route_type, plan, &RouteGuardRole::ALL)
    }).filter_map(|(field, _)| uncovered.contains(field).then(|| field.to_owned())).collect()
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
    guards: Option<&super::class_role_authority::InstalledProjection>,
) -> CompilationRoutes {
    let routes = project(authority);
    let mut result = CompilationRoutes::default();
    if routing_enabled {
        if needs_ownership {
            result.eager_owned = super::route_components::owned_objects(&routes);
            result.lazy_owned = super::route_lazy_components::owned_objects(&routes);
            result.children_owned = super::route_load_children::owned_objects(&routes);
            super::route_guards::record_ownership(&routes, &mut result);
            result.resolver_owned = super::route_resolvers::owned_objects(&routes);
        }
        let resolver = super::route_resolvers::project_selected(authority, &routes);
        result.routing_edges = resolver.edges;
        result.registrations = Some(resolver.registrations);
        if let Some(plan) = guard_plan(authority, guards) {
            result.routing_edges.extend(super::route_guards::project_selected(authority, &routes, plan));
        }
        result.routing_edges.extend(super::route_load_children::project_selected(authority, &routes));
        result.routing_edges.extend(super::route_components::project_selected(authority, &routes));
        result.routing_edges.extend(super::route_lazy_components::project_selected(authority, &routes));
    }
    result.provider_edges = super::route_providers::project_selected(authority, &routes);
    result
}

#[cfg(feature = "angular")]
fn guard_plan<'a>(authority: &TypeScriptAuthority, guards: Option<&'a super::class_role_authority::InstalledProjection>) -> Option<&'a crate::semantic_intelligence::catalog::Plan<String>> {
    match guards {
        Some(installed) => installed.current_for(authority),
        None => Some(guard_profile::plan()),
    }
}

/// Admission can request one relationship family or several. Lazily share
/// native route ownership without evaluating irrelevant relationship families.
#[cfg(feature = "angular")]
pub(crate) struct RouteReplay<'a> {
    authority: &'a TypeScriptAuthority,
    routes: std::cell::OnceCell<Vec<RouteObject<'a>>>,
    guards: Option<&'a crate::semantic_intelligence::catalog::Plan<String>>,
}

#[cfg(feature = "angular")]
impl<'a> RouteReplay<'a> {
    pub(crate) fn new(authority: &'a TypeScriptAuthority, guards: Option<&'a super::class_role_authority::InstalledProjection>) -> Self {
        Self {
            authority,
            routes: std::cell::OnceCell::new(),
            guards: guard_plan(authority, guards),
        }
    }

    fn routes(&self) -> &[RouteObject<'a>] {
        self.routes.get_or_init(|| project(self.authority))
    }

    pub(crate) fn resolvers(&self) -> super::route_resolvers::ResolverProjection {
        super::route_resolvers::project_selected(self.authority, self.routes())
    }

    pub(crate) fn guards(&self, relation: SemanticRelation) -> Vec<SemanticEdge> {
        self.guards.map_or_else(Vec::new, |plan| {
            super::route_guards::project_relation(self.authority, self.routes(), relation, plan)
        })
    }

    pub(crate) fn all_guards(&self) -> Vec<SemanticEdge> {
        self.guards.map_or_else(Vec::new, |plan| {
            super::route_guards::project_selected(self.authority, self.routes(), plan)
        })
    }

    pub(crate) fn children(&self) -> Vec<SemanticEdge> {
        super::route_load_children::project_selected(self.authority, self.routes())
    }

    pub(crate) fn eager(&self) -> Vec<SemanticEdge> {
        super::route_components::project_selected(self.authority, self.routes())
    }

    pub(crate) fn lazy(&self) -> Vec<SemanticEdge> {
        super::route_lazy_components::project_selected(self.authority, self.routes())
    }

    pub(crate) fn providers(&self) -> Vec<SemanticEdge> {
        super::route_providers::project_selected(self.authority, self.routes())
    }
}
