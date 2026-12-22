// src/angular_meta/routing.rs
//
// Routing Meta-Layer — Phase 4 of the Angular Ecosystem Deepening.
//
// Detects and compresses Angular Router constructs — `Routes` arrays,
// `RouterModule.forRoot`/`forChild`, lazy `loadComponent`/`loadChildren`,
// route guards, and resolvers — in Angular TypeScript files.
//
// # Purely additive
//
// The Routing meta-layer never modifies existing TS compression output.
// It only appends a `// --- Φ Routing Meta ---` block below the existing
// compacted class. Non-Routing files pay zero overhead (import-gate
// detection via `@angular/router`).

type WrittenGuardOwnership<'a> = (&'a [(usize, usize)], &'a [((usize, usize), &'static str)]);

use crate::angular_meta::phi::PhiMarker;
use crate::compression::Fidelity;
use std::path::Path;

mod extract_guards;
#[cfg(test)]
mod extraction_metrics;
mod structured;
pub(super) mod fields;

// Guard/resolver extraction moved to `routing/extract_guards.rs`; the entry
// helpers stay module-internal (`pub(super)`) and are used here.
use extract_guards::{extract_guards, extract_resolvers};

// ---------------------------------------------------------------------------
// RouteKind — single source of truth for Routing marker vocabulary
// ---------------------------------------------------------------------------

/// Every known `Φ` marker kind for Angular Router constructs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RouteKind {
    Route,
    Guard,
    Resolver,
}

impl PhiMarker for RouteKind {
    /// The `Φ` marker prefix for this kind.
    fn marker_prefix(self) -> &'static str {
        match self {
            Self::Route => "Φroute:",
            Self::Guard => "Φguard:",
            Self::Resolver => "Φresolver:",
        }
    }

    /// The human-readable expansion.
    fn expansion(self) -> &'static str {
        match self {
            Self::Route => "Route",
            Self::Guard => "Guard",
            Self::Resolver => "Resolver",
        }
    }

    /// All variants in a canonical order.
    fn all_in_expand_order() -> &'static [RouteKind] {
        &[
            Self::Resolver, // Φresolver: (10 chars)
            Self::Guard,    // Φguard:    (7 chars)
            Self::Route,    // Φroute:    (7 chars)
        ]
    }

    /// Look up a [`RouteKind`] by its marker token string.
    fn from_token(token: &str) -> Option<RouteKind> {
        match token {
            "Φroute" => Some(Self::Route),
            "Φguard" => Some(Self::Guard),
            "Φresolver" => Some(Self::Resolver),
            _ => None,
        }
    }

    /// Returns the token string.
    fn token(self) -> &'static str {
        match self {
            Self::Route => "Φroute",
            Self::Guard => "Φguard",
            Self::Resolver => "Φresolver",
        }
    }
}

// ---------------------------------------------------------------------------
// Data structures
// ---------------------------------------------------------------------------

// Keep the established written output order independent of catalog rule order.
fn written_guard_fields() -> [&'static str; 4] {
    static FIELDS: std::sync::OnceLock<[&'static str; 4]> = std::sync::OnceLock::new();
    *FIELDS.get_or_init(|| {
        ["activate", "load", "deactivate", "match"].map(fields::guard_field)
    })
}

/// A single route declaration.
#[derive(Debug, Clone)]
pub struct RouteDecl {
    /// Private parser origin for selective eager migration; never a route identity.
    pub(crate) eager_object_span: (usize, usize),
    /// The route path (e.g. `"users"`, `""`, `"**"`).
    pub path: String,
    /// The eagerly-loaded component (e.g. `UserListComponent`).
    pub component: Option<String>,
    /// The lazily-loaded component (e.g. `() => import('./user-detail')`).
    pub load_component: Option<String>,
    /// The lazily-loaded children module (e.g. `() => import('./users')`).
    pub load_children: Option<String>,
    /// A declaration-proven lazy Component target.
    pub resolved_load_component: Option<LazyRouteTarget>,
    /// A declaration-proven lazy Module or route-configuration target.
    pub resolved_load_children: Option<LazyRouteTarget>,
    /// Guard names applied to this route (e.g. `AuthGuard`).
    pub guards: Vec<String>,
    /// Counts in written guard order retain each branch before flattening.
    pub(crate) guard_counts: [usize; 4],
    /// Resolver names applied to this route (e.g. `UserResolver`).
    pub resolvers: Vec<String>,
}

/// A declaration-proven lazy route target.
#[derive(Debug, Clone)]
pub struct LazyRouteTarget {
    pub entity_type: &'static str,
    pub name: String,
}

impl LazyRouteTarget {
    fn new(entity_type: &'static str, name: String) -> Self {
        Self { entity_type, name }
    }
}

/// A standalone guard declaration (class or function).
#[derive(Debug, Clone)]
pub struct GuardDecl {
    /// The guard name (e.g. `AuthGuard`).
    pub name: String,
    /// The guard kind (e.g. `CanActivate`, `CanLoad`, `CanDeactivate`).
    pub kind: String,
}

/// A standalone resolver declaration.
#[derive(Debug, Clone)]
pub struct ResolverDecl {
    /// The resolver name (e.g. `UserResolver`).
    pub name: String,
}

/// The complete Routing shape extracted from a file.
#[derive(Debug, Clone, Default)]
pub struct RouteShape {
    pub routes: Vec<RouteDecl>,
    pub semantic_dependencies: Vec<crate::layers::meta::semantic::SemanticDependency>,
    pub guards: Vec<GuardDecl>,
    pub resolvers: Vec<ResolverDecl>,
}

impl RouteShape {
    /// Returns `true` if there are no routing artifacts to emit.
    pub fn is_empty(&self) -> bool {
        self.routes.is_empty() && self.guards.is_empty() && self.resolvers.is_empty()
    }

    /// Convert this Routing shape into structured semantic edges
    /// (Phase 1 of the Semantic Relationship Model).
    ///
    /// Produces:
    /// - Route → `RouteMapsTo` → Component (one per route with a component)
    /// - Route → `GuardedBy` → Guard (one per guard per route)
    /// - Route → `ResolvedBy` → Resolver (one per resolver per route)
    pub fn to_semantic_edges(&self) -> Vec<crate::layers::meta::semantic::SemanticEdge> {
        self.to_semantic_edges_selective(&[])
    }

    pub(crate) fn to_semantic_edges_selective(
        &self,
        owned: &[(usize, usize)],
    ) -> Vec<crate::layers::meta::semantic::SemanticEdge> {
        self.to_semantic_edges_with_ownership(owned, &[])
    }

    pub(crate) fn to_semantic_edges_with_ownership(
        &self,
        owned: &[(usize, usize)],
        lazy_owned: &[(usize, usize)],
    ) -> Vec<crate::layers::meta::semantic::SemanticEdge> {
        self.to_semantic_edges_all_ownership(owned, lazy_owned, &[])
    }

    pub(crate) fn to_semantic_edges_all_ownership(
        &self,
        owned: &[(usize, usize)],
        lazy_owned: &[(usize, usize)],
        children_owned: &[(usize, usize)],
    ) -> Vec<crate::layers::meta::semantic::SemanticEdge> {
        self.to_semantic_edges_guard_ownership(owned, lazy_owned, children_owned, &[])
    }

    pub(crate) fn to_semantic_edges_guard_ownership(
        &self,
        owned: &[(usize, usize)],
        lazy_owned: &[(usize, usize)],
        children_owned: &[(usize, usize)],
        guard_owned: &[(usize, usize)],
    ) -> Vec<crate::layers::meta::semantic::SemanticEdge> {
        self.to_semantic_edges_guard_kinds_ownership(
            owned,
            lazy_owned,
            children_owned,
            guard_owned,
            &[],
        )
    }
    pub(crate) fn to_semantic_edges_guard_kinds_ownership(
        &self,
        owned: &[(usize, usize)],
        lazy_owned: &[(usize, usize)],
        children_owned: &[(usize, usize)],
        guard_owned: &[(usize, usize)],
        kinds_owned: &[((usize, usize), &'static str)],
    ) -> Vec<crate::layers::meta::semantic::SemanticEdge> {
        self.to_semantic_edges_resolver_ownership(
            Some(owned),
            Some(lazy_owned),
            Some(children_owned),
            Some((guard_owned, kinds_owned)),
            Some(&[]),
        )
    }
    pub(crate) fn to_semantic_edges_resolver_ownership(
        &self,
        owned: Option<&[(usize, usize)]>,
        lazy_owned: Option<&[(usize, usize)]>,
        children_owned: Option<&[(usize, usize)]>,
        written_guards: Option<WrittenGuardOwnership<'_>>,
        resolver_owned: Option<&[(usize, usize)]>,
    ) -> Vec<crate::layers::meta::semantic::SemanticEdge> {
        use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};

        let mut edges = Vec::new();
        for route in &self.routes {
            let route_entity = EntityRef::new("angular", "Route", &route.path);

            // Route → RouteMapsTo → Component
            if let Some(ref comp) = route.component
                && owned.is_some_and(|owned| !owned.contains(&route.eager_object_span))
            {
                edges.push(SemanticEdge {
                    relation: fields::fields().component_relation,
                    subject: route_entity.clone(),
                    object: EntityRef::new("angular", "Component", comp),
                    layer: "angular",
                    call_evidence: None,
                });
            }

            if let Some(target) = &route.resolved_load_component
                && lazy_owned.is_some_and(|owned| !owned.contains(&route.eager_object_span))
            {
                edges.push(SemanticEdge {
                    relation: fields::fields().component_relation,
                    subject: route_entity.clone(),
                    object: EntityRef::new("angular", target.entity_type, &target.name),
                    layer: "angular",
                    call_evidence: None,
                });
            }

            if let Some(target) = &route.resolved_load_children
                && children_owned.is_some_and(|owned| !owned.contains(&route.eager_object_span))
            {
                edges.push(SemanticEdge {
                    relation: fields::fields().children_relation,
                    subject: route_entity.clone(),
                    object: EntityRef::new("angular", target.entity_type, &target.name),
                    layer: "angular",
                    call_evidence: None,
                });
            }

            if let Some((guard_owned, kinds_owned)) = written_guards {
                let mut offset = 0;
                for (index, (field, count)) in written_guard_fields().into_iter().zip(route.guard_counts).enumerate() {
                    let suppressed = (index == 0
                        && guard_owned.contains(&route.eager_object_span))
                        || kinds_owned.contains(&(route.eager_object_span, field));
                    for guard in &route.guards[offset..offset + count] {
                        if suppressed {
                            continue;
                        }
                        edges.push(SemanticEdge {
                            relation: SemanticRelation::GuardedBy,
                            subject: route_entity.clone(),
                            object: EntityRef::new("angular", "Guard", guard),
                            layer: "angular",
                            call_evidence: None,
                        });
                    }
                    offset += count;
                }
            }

            // Route → ResolvedBy → Resolver
            for resolver in route
                .resolvers
                .iter()
                .filter(|_| resolver_owned.is_some_and(|owned| !owned.contains(&route.eager_object_span)))
            {
                edges.push(SemanticEdge {
                    relation: fields::fields().resolver_relation,
                    subject: route_entity.clone(),
                    object: EntityRef::new("angular", "Resolver", resolver),
                    layer: "angular",
                    call_evidence: None,
                });
            }
        }

        // Guard declarations
        for guard in &self.guards {
            edges.push(SemanticEdge {
                relation: SemanticRelation::Defines,
                subject: EntityRef::new("angular", "Guard", &guard.name),
                object: EntityRef::new("angular", "Guard", &guard.kind),
                layer: "angular",
                call_evidence: None,
            });
        }

        // Resolver declarations
        for resolver in &self.resolvers {
            edges.push(SemanticEdge {
                relation: SemanticRelation::Defines,
                subject: EntityRef::new("angular", "Resolver", &resolver.name),
                object: EntityRef::new("angular", "Guard", "Resolve"),
                layer: "angular",
                call_evidence: None,
            });
        }

        edges
    }

    /// Render the full `Φ Routing Meta` block at the given fidelity.
    pub fn render(&self, fidelity: Fidelity) -> String {
        if self.is_empty() {
            return String::new();
        }
        let mut s = String::new();
        s.push_str("// --- Φ Routing Meta ---\n");

        // Routes
        for route in &self.routes {
            match fidelity {
                Fidelity::Low => {
                    s.push_str(&format!("  Φroute:{}\n", route.path));
                }
                Fidelity::Medium | Fidelity::High | Fidelity::Edit | Fidelity::Verbatim => {
                    let mut parts: Vec<String> = Vec::new();
                    if let Some(ref c) = route.component {
                        parts.push(format!("component={}", c));
                    }
                    if let Some(ref lc) = route.load_component {
                        parts.push(format!("loadComponent={}", lc));
                    }
                    if let Some(ref lch) = route.load_children {
                        parts.push(format!("loadChildren={}", lch));
                    }
                    if !route.guards.is_empty() {
                        parts.push(format!("guards=[{}]", route.guards.join(",")));
                    }
                    if !route.resolvers.is_empty() {
                        parts.push(format!("resolvers=[{}]", route.resolvers.join(",")));
                    }
                    if parts.is_empty() {
                        s.push_str(&format!("  Φroute:{}\n", route.path));
                    } else {
                        s.push_str(&format!("  Φroute:{} {}\n", route.path, parts.join(" ")));
                    }
                }
            }
        }

        // Guards
        for guard in &self.guards {
            match fidelity {
                Fidelity::Low => {
                    s.push_str(&format!("  Φguard:{}\n", guard.name));
                }
                Fidelity::Medium | Fidelity::High | Fidelity::Edit | Fidelity::Verbatim => {
                    s.push_str(&format!("  Φguard:{} {}\n", guard.name, guard.kind));
                }
            }
        }

        // Resolvers
        for resolver in &self.resolvers {
            s.push_str(&format!("  Φresolver:{}\n", resolver.name));
        }

        s
    }
}

// ---------------------------------------------------------------------------
// Detection — import gate
// ---------------------------------------------------------------------------

/// Check whether the source file uses Angular Router.
/// Returns true if the file imports from `@angular/router`.
pub fn has_router_imports(source: &str) -> bool {
    source.contains(fields::fields().router_package)
}

// ---------------------------------------------------------------------------
// Extraction
// ---------------------------------------------------------------------------

/// Extract the Routing shape from a source file.
pub fn extract_route_shape(source: &str, fidelity: Fidelity) -> Option<RouteShape> {
    extract_route_shape_at(source, fidelity, None)
}

/// Extract routes with optional declaration-path authority for lazy targets.
pub fn extract_route_shape_at(
    source: &str,
    fidelity: Fidelity,
    declaring_path: Option<&Path>,
) -> Option<RouteShape> {
    let lexical_regions = crate::meta_util::LexicalRegions::new(source);
    extract_route_shape_with_tree(source, fidelity, &lexical_regions, declaring_path, None)
}

pub(crate) fn extract_route_shape_with_tree(
    source: &str,
    _fidelity: Fidelity,
    lexical_regions: &crate::meta_util::LexicalRegions,
    declaring_path: Option<&Path>,
    tree: Option<&tree_sitter::Tree>,
) -> Option<RouteShape> {
    #[cfg(test)]
    extraction_metrics::record_extraction();

    if !has_router_imports(source) {
        return None;
    }
    let (routes, semantic_dependencies) = structured::extract(source, declaring_path, tree);
    let mut shape = RouteShape {
        routes,
        semantic_dependencies,
        ..RouteShape::default()
    };

    extract_guards(source, &mut shape, lexical_regions);
    extract_resolvers(source, &mut shape, lexical_regions);

    (!shape.is_empty()).then_some(shape)
}

#[cfg(all(test, feature = "angular"))]
pub(crate) use extraction_metrics::{extraction_count, parse_count, reset_extraction_count};
// ---------------------------------------------------------------------------
// Expansion
// ---------------------------------------------------------------------------

/// Expand every recognised Routing `Φ` marker in a line back to its
/// human-readable form.
pub fn expand_phi_in_line(line: &str) -> String {
    crate::angular_meta::phi::expand_phi_in_line::<RouteKind>(line)
}

/// Expand a single Routing `Φ` marker token.
pub fn expand_phi(token: &str) -> Option<&'static str> {
    crate::angular_meta::phi::expand_phi::<RouteKind>(token)
}

#[cfg(test)]
#[path = "../tests/angular_meta/routing.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/angular_meta/routing_issue_139.rs"]
mod routing_issue_139;

impl RouteShape {
    pub(super) fn append_meta_section(&self, block: &mut super::MetaBlock, fidelity: Fidelity) {
        let route_block = self.render(fidelity);
        if !route_block.is_empty() {
            let mut route_lines: Vec<String> = route_block.lines().map(|l| l.to_string()).collect();
            let header = if route_lines
                .first()
                .map(|l| l.starts_with("// ---"))
                .unwrap_or(false)
            {
                route_lines.remove(0)
            } else {
                "// --- Φ Routing Meta ---".to_string()
            };
            block.sections.push(super::MetaSection {
                header,
                lines: route_lines,
            });
        }
    }
}
