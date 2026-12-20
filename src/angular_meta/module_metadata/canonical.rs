//! Angular interpretation of demanded native declaration/composition facets.
use super::ModuleProjection;
use crate::angular_meta::{class_role_authority as roles, decorators::ClassKind};
use crate::ir::typescript_resolution::declaration_facets::{
    DeclarationFacet, DecoratorFacet, ExpressionFacet, ExpressionValue,
};
use crate::ir::typescript_resolution::{DeclarationId, Resolution, TypeScriptAuthority};
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};
use std::collections::{BTreeMap, BTreeSet};

/// Project composition from an admitted operation and a selected written
/// decorator. Both callers retain the same native composition algorithm.
pub(crate) fn project_selected(
    authority: &TypeScriptAuthority,
    owner: &DeclarationFacet,
    decorator: &DecoratorFacet,
    owner_kind: ClassKind,
    mut embedded: Option<&mut roles::RoleEvidence<'_>>,
    mut target_role: impl FnMut(&DeclarationId) -> Option<ClassKind>,
) -> ModuleProjection {
    let mut result = ModuleProjection::default();
    let component = match owner_kind {
        ClassKind::Component => true,
        ClassKind::Module => false,
        _ => return result,
    };
    let [argument] = decorator.arguments.as_slice() else {
        return result;
    };
    let Some(fields) = object(authority, argument, &mut BTreeSet::new()) else {
        return result;
    };
    if component
        && super::standalone::eligible_fields(
            authority,
            &owner.declaration,
            decorator,
            fields,
            embedded.as_deref_mut(),
        ) != Some(true)
    {
        return result;
    }
    // A declaration may appear in both declarations and exports. Its exact
    // role evidence is shared, while each written relationship is retained.
    let mut target_roles = BTreeMap::new();
    let recipe = super::metadata_fields();
    let router = crate::angular_meta::routing::fields::fields();
    use crate::semantic_intelligence::{Refusal, typescript};
    let selections = if component {
        [
            Err(Refusal::MissingProof),
            typescript::select_field(fields, recipe.imports),
            Err(Refusal::MissingProof),
        ]
    } else {
        typescript::select_fields(fields, [recipe.declarations, recipe.imports, recipe.exports])
    };
    for (selection, relation) in selections.into_iter().zip([
        SemanticRelation::DeclaresInModule,
        SemanticRelation::ImportsModule,
        SemanticRelation::ExportsFromModule,
    ]) {
        let Ok(value) = selection else {
            continue;
        };
        let mut leaves = BTreeSet::new();
        collect(
            authority,
            value,
            &mut BTreeSet::new(),
            &mut leaves,
            &mut result.unresolved_spreads,
        );
        for id in leaves {
            let kind = *target_roles.entry(id.clone()).or_insert_with(|| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|work| {
                    work.angular_composition_target_roles += 1
                });
                let role = match embedded.as_deref_mut() {
                    Some(cache) if id != owner.declaration => cache.declaration(&id),
                    _ => target_role(&id),
                };
                role.or_else(|| {
                    roles::public_api(authority, &id, router.router_package, router.router_module)
                        .then_some(ClassKind::Module)
                })
            });
            if component
                && kind != Some(ClassKind::Module)
                && match embedded.as_deref_mut() {
                    Some(cache) => cache.standalone(&id),
                    None => super::standalone::eligible(authority, &id),
                } != Some(true)
            {
                continue;
            }
            let kind = match kind {
                Some(ClassKind::Component) => "Component",
                Some(ClassKind::Directive) => "Directive",
                Some(ClassKind::Pipe) => "Pipe",
                Some(ClassKind::Module) => "Module",
                _ => continue,
            };
            let mut subject = EntityRef::new(
                "angular",
                if component { "Component" } else { "Module" },
                &owner.declaration.name,
            );
            subject.file = Some(owner.declaration.source.to_string_lossy().into_owned());
            subject.canonical = Some(endpoint(
                &owner.declaration,
                Some((decorator.start, decorator.end)),
            ));
            let mut object = EntityRef::new("angular", kind, &id.name);
            object.file = Some(id.source.to_string_lossy().into_owned());
            object.canonical = Some(endpoint(&id, None));
            result.edges.push(SemanticEdge {
                relation,
                subject,
                object,
                layer: "angular",
                call_evidence: None,
            });
        }
    }
    result
}

#[cfg(feature = "angular")]
pub(super) fn object<'a>(
    authority: &'a TypeScriptAuthority,
    mut expression: &'a ExpressionFacet,
    active: &mut BTreeSet<DeclarationId>,
) -> Option<&'a [(String, ExpressionFacet)]> {
    loop {
        match &expression.value {
            ExpressionValue::Object(fields) => return Some(fields),
            ExpressionValue::Reference(Resolution::Resolved(id)) if active.insert(id.clone()) => {
                expression = authority.declaration_facet(id)?.initializer.as_ref()?;
            }
            _ => return None,
        }
    }
}

#[cfg(feature = "angular")]
fn collect(
    authority: &TypeScriptAuthority,
    expression: &ExpressionFacet,
    active: &mut BTreeSet<DeclarationId>,
    leaves: &mut BTreeSet<DeclarationId>,
    unresolved: &mut Vec<String>,
) {
    match &expression.value {
        ExpressionValue::Array(items) => {
            for item in items {
                collect(authority, item, active, leaves, unresolved);
            }
        }
        ExpressionValue::Spread(value) => collect(authority, value, active, leaves, unresolved),
        ExpressionValue::Reference(Resolution::Resolved(id)) => {
            if !active.insert(id.clone()) {
                unresolved.push(format!("Cyclic composition: {}", id.name));
                return;
            }
            if let Some(initializer) = authority
                .declaration_facet(id)
                .and_then(|facet| facet.initializer.as_ref())
            {
                collect(authority, initializer, active, leaves, unresolved);
            } else {
                leaves.insert(id.clone());
            }
            active.remove(id);
        }
        // Preserve the established router module factory forms, using actual
        // RouterModule package/export identity rather than written import text.
        ExpressionValue::Call(function, _) => {
            let router = crate::angular_meta::routing::fields::fields();
            if let ExpressionValue::Member(object, member) = &function.value
                && crate::angular_meta::routing::fields::is_registration_method(member)
                && let ExpressionValue::Reference(Resolution::Resolved(id)) = &object.value
                && roles::public_api(authority, id, router.router_package, router.router_module)
            {
                leaves.insert(id.clone());
            }
        }
        _ => unresolved.push(format!(
            "Unproven composition site {}..{}",
            expression.start, expression.end
        )),
    }
}

#[cfg(feature = "angular")]
fn endpoint(
    id: &DeclarationId,
    site: Option<(usize, usize)>,
) -> crate::layers::meta::canonical_endpoint::CanonicalEndpoint {
    crate::layers::meta::canonical_endpoint::CanonicalEndpoint::Declaration {
        declaration: id.into(),
        site,
    }
}
