use crate::{
    angular_meta::{
        class_role_authority::declaration_role, decorators::ClassKind,
        module_metadata::canonical::project_selected,
    },
    ir::typescript_resolution::{
        TypeScriptAuthority,
        declaration_facets::{DeclarationFacet, DecoratorFacet},
    },
    layers::meta::{
        canonical_endpoint::{CanonicalDeclaration, CanonicalEndpoint},
        semantic::{SemanticEdge, SemanticRelation},
    },
};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Difference {
    pub(super) agreed: usize,
    pub(super) missing: usize,
    pub(super) extra: usize,
    pub(super) unresolved: usize,
}

#[derive(Eq, Hash, PartialEq)]
struct Fact<'a> {
    relation: SemanticRelation,
    subject: &'a CanonicalEndpoint,
    subject_role: &'a str,
    object: &'a CanonicalEndpoint,
    object_role: &'a str,
}

fn fact(edge: &SemanticEdge) -> Option<Fact<'_>> {
    if edge.layer != "angular"
        || edge.subject.domain != "angular"
        || edge.object.domain != "angular"
        || !matches!(
            edge.relation,
            SemanticRelation::DeclaresInModule
                | SemanticRelation::ImportsModule
                | SemanticRelation::ExportsFromModule
        )
    {
        return None;
    }
    Some(Fact {
        relation: edge.relation,
        subject: edge.subject.canonical.as_ref()?,
        subject_role: edge.subject.entity_type,
        object: edge.object.canonical.as_ref()?,
        object_role: edge.object.entity_type,
    })
}

pub(super) fn compare<'a>(
    authority: &TypeScriptAuthority,
    edges: &[SemanticEdge],
    roles: &HashMap<CanonicalDeclaration, ClassKind>,
    uncertain_roles: &HashSet<CanonicalDeclaration>,
    absent_roles: &HashSet<CanonicalDeclaration>,
    owners: impl IntoIterator<Item = (&'a DeclarationFacet, &'a DecoratorFacet, ClassKind)>,
) -> Difference {
    let mut eligible = HashSet::new();
    let mut projected = Vec::new();
    for (owner, decorator, role) in owners {
        let projection = project_selected(authority, owner, decorator, role, None, |id| {
            if id.source == authority.source {
                roles.get(&id.into()).copied()
            } else {
                declaration_role(authority, id)
            }
        });
        if projection.unresolved_spreads.is_empty() {
            eligible.insert(CanonicalDeclaration::from(&owner.declaration));
            projected.extend(projection.edges);
        }
    }
    let mut actual = HashSet::new();
    let mut unresolved = HashSet::new();
    for fact in edges.iter().filter_map(fact) {
        let CanonicalEndpoint::Declaration { declaration, .. } = fact.subject else {
            continue;
        };
        if declaration.source != authority.source
            || declaration.source_hash != authority.source_hash
        {
            continue;
        }
        // A proved role removal rules out these role-dependent facts even
        // when the other endpoint or the written projection is uncertain.
        if absent_roles.contains(declaration)
            || matches!(fact.object, CanonicalEndpoint::Declaration { declaration, .. }
                if absent_roles.contains(declaration))
        {
            actual.insert(fact);
            continue;
        }
        if !eligible.contains(declaration)
            || matches!(fact.object, CanonicalEndpoint::Declaration { declaration, .. }
                if uncertain_roles.contains(declaration))
        {
            unresolved.insert(fact);
        } else {
            actual.insert(fact);
        }
    }
    let proposed: HashSet<_> = projected.iter().filter_map(fact).collect();
    Difference {
        agreed: actual.intersection(&proposed).count(),
        missing: actual.difference(&proposed).count(),
        extra: proposed.difference(&actual).count(),
        unresolved: unresolved.len(),
    }
}
