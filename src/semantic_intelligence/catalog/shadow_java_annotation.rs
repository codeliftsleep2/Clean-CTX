//! Receipt-owned annotation identity and member qualification.
use super::{AnnotationObservation, Member, MemberValue};
use crate::semantic_intelligence::{catalog::Atom, recognition::Evidence};

pub(super) fn annotation_applicability<'a>(
    observation: AnnotationObservation<'a>,
    atom: &Atom,
    mut read: impl FnMut(&str) -> Option<&'a Member>,
) -> Evidence {
    let mut observed_value =
        |member: &str, allow_default| read(member)?.eligible_value(allow_default);
    let comparison = match atom {
        Atom::JvmAnnotationBoolean {
            member,
            value,
            allow_default,
        } => match observed_value(member, *allow_default) {
            Some(MemberValue::Boolean(actual)) => actual == value,
            _ => return Evidence::Unknown,
        },
        Atom::JvmAnnotationString {
            member,
            value,
            allow_default,
        } => match observed_value(member, *allow_default) {
            Some(MemberValue::String(actual)) => actual == value,
            _ => return Evidence::Unknown,
        },
        Atom::JvmFieldDescriptor(expected) => {
            let Some(actual) = observation
                .occurrence
                .field_owner()
                .and_then(|field| field.descriptor.as_ref())
            else {
                return Evidence::Unknown;
            };
            actual == expected
        }
        _ => {
            return atom.reference_applicability(Evidence::Proved, &observation.dependency.version);
        }
    };
    if comparison {
        Evidence::Proved
    } else {
        Evidence::Disproved
    }
}

#[cfg(feature = "spring_boot")]
pub(super) fn resolve_role<'a>(
    plan: &'a crate::semantic_intelligence::catalog::Plan<String>,
    observation: AnnotationObservation<'a>,
) -> Option<(
    &'a crate::spring_meta::annotations::JvmRoleRecipe,
    crate::semantic_intelligence::catalog::Resolved<'a, String>,
)> {
    use super::AnnotationOwner;
    use crate::semantic_intelligence::{JvmAnnotationTarget, catalog::Output};
    let target = match observation.occurrence.owner.as_ref()? {
        AnnotationOwner::Type(_) => JvmAnnotationTarget::Type,
        AnnotationOwner::Method(_) => JvmAnnotationTarget::Method,
        AnnotationOwner::Field(_) => JvmAnnotationTarget::Field,
    };
    let resolved = plan
        .resolve(
            &observation.dependency.artifact,
            &observation.occurrence.name,
            crate::spring_meta::annotations::native_role_slot(target),
            Output::JvmAnnotationClassification(target),
            |atom| {
                annotation_applicability(observation, atom, |member| {
                    observation.occurrence.members.get(member)
                })
            },
        )
        .ok()?;
    let recipe = plan.jvm_role_recipe(&resolved.primary.claim)?;
    Some((recipe, resolved))
}

/// Role claims carry their exact compiler annotation observation and catalog
/// rule origins until the consuming projection completes.
#[cfg(feature = "spring_boot")]
pub(super) struct NativeRole<'a> {
    pub(super) observation: AnnotationObservation<'a>,
    pub(super) recipe: &'a crate::spring_meta::annotations::JvmRoleRecipe,
    pub(super) resolved: crate::semantic_intelligence::catalog::Resolved<'a, String>,
}

#[cfg(feature = "spring_boot")]
pub(super) fn metadata_relationships(
    roles: &[NativeRole<'_>],
    source: &str,
    owner: &str,
    revision: &str,
    mut emit: impl FnMut(crate::layers::meta::semantic::SemanticEdge, &[&NativeRole<'_>]),
) {
    use super::TypeOwner;
    use crate::layers::meta::{
        canonical_endpoint::{CanonicalDeclaration, CanonicalEndpoint},
        semantic::{EntityRef, SemanticEdge, SemanticRelation},
    };
    use crate::spring_meta::annotations::{AnnotationKind, JvmProjection};

    let declaration =
        |start: usize, end: usize, name: &str, declaration_kind: &str| CanonicalDeclaration {
            source: owner.into(),
            source_hash: revision.to_owned(),
            start,
            end,
            name: name.to_owned(),
            kind: declaration_kind.to_owned(),
        };
    let entity = |kind, label: &str, declaration| {
        let mut value = EntityRef::new("spring", kind, label).with_file(owner.to_owned());
        value.canonical = Some(CanonicalEndpoint::Declaration {
            declaration,
            site: None,
        });
        value
    };
    struct TypeRole<'a, 'capture> {
        kind: AnnotationKind,
        unique: Option<(&'capture TypeOwner, &'a NativeRole<'capture>)>,
    }
    let mut owners: std::collections::BTreeMap<&str, Vec<TypeRole<'_, '_>>> =
        std::collections::BTreeMap::new();
    let mut methods = std::collections::HashMap::new();
    let mut labels = std::collections::BTreeMap::new();
    for role in roles {
        if let Some(method) = role.observation.occurrence.method_owner() {
            // The admitted method role vocabulary currently has one role.
            // Count exact written occurrences before projecting the relation.
            *methods.entry((method.start, method.end)).or_insert(0usize) += 1;
        }
        let Some(ty) = role.observation.occurrence.type_owner() else {
            continue;
        };
        let classified = owners.entry(ty.binary_type.as_str()).or_default();
        // The type role vocabulary bounds the number of distinct entries.
        // Multiple written occurrences of one role cannot establish a unique
        // subject, even when their semantic classifications agree.
        if let Some(prior) = classified
            .iter_mut()
            .find(|prior| prior.kind == role.recipe.role)
        {
            prior.unique = None;
        } else {
            classified.push(TypeRole {
                kind: role.recipe.role,
                unique: Some((ty, role)),
            });
        }
    }
    let mut type_entity = |kind, ty: &TypeOwner| {
        let label = (*labels.entry((ty.start, ty.end)).or_insert_with(|| {
            source
                .get(ty.start..ty.end)
                .and_then(crate::spring_meta::annotations::written_class_head)
                .and_then(|(_, name)| name)
        }))?;
        // The compiler establishes the declaration. Written source selection
        // supplies its ordinary presentation label only.
        Some(entity(
            kind,
            label,
            declaration(ty.start, ty.end, label, "type_declaration"),
        ))
    };
    for role in roles {
        match role.recipe.projection {
            Some(JvmProjection::SameDeclaration {
                relation: SemanticRelation::ConfigurationProperties,
            }) => {
                let Some(ty) = role.observation.occurrence.type_owner() else {
                    continue;
                };
                if owners
                    .get(ty.binary_type.as_str())
                    .and_then(|classified| {
                        classified
                            .iter()
                            .find(|entry| entry.kind == role.recipe.role)
                    })
                    .and_then(|entry| entry.unique)
                    .is_none()
                {
                    continue;
                }
                let Some(subject) = type_entity("Configuration", ty) else {
                    continue;
                };
                let Some(object) = type_entity("Properties", ty) else {
                    continue;
                };
                emit(
                    SemanticEdge {
                        subject,
                        object,
                        relation: SemanticRelation::ConfigurationProperties,
                        layer: "spring",
                        call_evidence: None,
                    },
                    &[role],
                );
            }
            Some(JvmProjection::EnclosingType {
                relation: SemanticRelation::BeanProduces,
                owner_role,
            }) => {
                let Some(method) = role.observation.occurrence.method_owner() else {
                    continue;
                };
                if methods.get(&(method.start, method.end)) != Some(&1) {
                    continue;
                }
                // Declaring type is established separately from HTTP's
                // narrower inheritance qualification.
                let Some((ty, enclosing)) = owners
                    .get(method.binary_type.as_str())
                    .and_then(|classified| classified.iter().find(|entry| entry.kind == owner_role))
                    .and_then(|entry| entry.unique)
                else {
                    continue;
                };
                if ty.start > method.start || method.end > ty.end {
                    continue;
                }
                let Some(subject) = type_entity("Configuration", ty) else {
                    continue;
                };
                let object = entity(
                    "Bean",
                    &method.name,
                    declaration(method.start, method.end, &method.name, "method_declaration"),
                );
                emit(
                    SemanticEdge {
                        subject,
                        object,
                        relation: SemanticRelation::BeanProduces,
                        layer: "spring",
                        call_evidence: None,
                    },
                    &[enclosing, role],
                );
            }
            _ => {}
        }
    }
}
