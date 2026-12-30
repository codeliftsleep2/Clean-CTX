//! Receipt-owned annotation identity and member qualification.
use super::{AnnotationObservation, Member, MemberValue};
use crate::semantic_intelligence::{catalog::Atom, recognition::Evidence};

pub(super) fn member_reader<'a>(
    occurrence: &'a super::Occurrence,
) -> impl FnMut(&str) -> Option<&'a Member> {
    let mut seen = std::collections::HashMap::new();
    move |name| {
        if let Some(value) = seen.get(name) {
            return *value;
        }
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|work| work.jvm_annotation_member_reads += 1);
        let value = occurrence.members.get(name);
        seen.insert(name.to_owned(), value);
        value
    }
}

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

#[cfg(all(test, feature = "spring_boot"))]
pub(super) fn resolve_role<'a>(
    plan: &'a crate::semantic_intelligence::catalog::Plan<String>,
    observation: AnnotationObservation<'a>,
) -> Option<NativeRole<'a>> {
    resolve_role_with_members(plan, observation, member_reader(observation.occurrence))
}

#[cfg(feature = "spring_boot")]
pub(super) fn resolve_role_with_members<'a>(
    plan: &'a crate::semantic_intelligence::catalog::Plan<String>,
    observation: AnnotationObservation<'a>,
    mut read_member: impl FnMut(&str) -> Option<&'a Member>,
) -> Option<NativeRole<'a>> {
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
            |atom| annotation_applicability(observation, atom, &mut read_member),
        )
        .ok()?;
    let recipe = plan.jvm_role_recipe(&resolved.primary.claim)?;
    Some(NativeRole {
        observation,
        recipe,
        resolved,
        revision: plan.jvm_role_revision(target)?,
    })
}

/// Role claims carry their exact compiler annotation observation and catalog
/// rule origins until the consuming projection completes.
#[cfg(feature = "spring_boot")]
pub(super) struct NativeRole<'a> {
    pub(super) observation: AnnotationObservation<'a>,
    pub(super) recipe: &'a crate::spring_meta::annotations::JvmRoleRecipe,
    pub(super) resolved: crate::semantic_intelligence::catalog::Resolved<'a, String>,
    pub(super) revision: crate::semantic_intelligence::catalog::ClassificationRevision,
}

#[cfg(feature = "spring_boot")]
impl super::Occurrence {
    fn qualified_method_owner(
        &self,
        owner: &super::TypeOwner,
        written: &crate::ir::java_field_evidence::JavaDeclarationSyntax,
        source: &str,
    ) -> Option<&super::MethodOwner> {
        let method = self.method_owner()?;
        (owner.owns(method)
            && written.annotation == (self.span.0..self.span.1)
            && written.declaration == (method.start..method.end)
            && written.enclosing_type.as_ref() == Some(&(owner.start..owner.end))
            && source.get(written.name.clone()) == Some(method.name.as_str()))
            .then_some(method)
    }
}

/// Select individually qualified field-role observations for diagnostics.
/// Two written occurrences for one role remain competing, even when both
/// resolve through the same catalog definition.
#[cfg(feature = "spring_boot")]
pub(super) fn unique_field_roles<'a, 'capture>(
    roles: &'a [NativeRole<'capture>],
) -> impl Iterator<Item = &'a NativeRole<'capture>> {
    use crate::spring_meta::annotations::AnnotationKind;
    use crate::semantic_intelligence::WrittenProperty;
    let mut fields = std::collections::BTreeMap::new();
    for role in roles {
        let Some(field) = role.observation.occurrence.field_owner() else { continue };
        let slot = match role.recipe.role {
            AnnotationKind::Autowired => 0,
            AnnotationKind::Value => 1,
            _ => continue,
        };
        fields
            .entry((field.start, field.end, field.binary_type.as_str(), field.name.as_str(), slot))
            .or_insert_with(WrittenProperty::default)
            .record(Some(role));
    }
    fields.into_values().filter_map(WrittenProperty::unique)
}

#[cfg(feature = "spring_boot")]
pub(super) fn metadata_relationships(
    roles: &[NativeRole<'_>],
    source: &str,
    owner: &str,
    revision: &str,
    syntax: &crate::ir::java_field_evidence::JavaMetadataSyntax,
    fidelity: crate::compression::Fidelity,
    mut emit: impl FnMut(crate::layers::meta::semantic::SemanticEdge, &[&NativeRole<'_>]),
) {
    use super::TypeOwner;
    use crate::layers::meta::{
        canonical_endpoint::{CanonicalDeclaration, CanonicalEndpoint},
        semantic::{EntityRef, SemanticRelation},
    };
    use crate::spring_meta::annotations::{AnnotationKind, JvmProjection};
    use crate::semantic_intelligence::WrittenProperty;

    if roles.is_empty() {
        return;
    }

    let declaration =
        |start: usize, end: usize, name: &str, declaration_kind: &str| CanonicalDeclaration {
            source: owner.into(),
            source_hash: revision.to_owned(),
            start,
            end,
            name: name.to_owned(),
            kind: declaration_kind.to_owned(),
        };
    let attach_declaration = |entity: &mut EntityRef, declaration| {
        entity.file = Some(owner.to_owned());
        entity.canonical = Some(CanonicalEndpoint::Declaration {
            declaration,
            site: None,
        });
    };
    type TypeEvidence<'a, 'capture> = (&'capture TypeOwner, &'a NativeRole<'capture>, Option<&'a str>);
    struct TypeRole<'a, 'capture> {
        kind: AnnotationKind,
        occurrences: WrittenProperty<TypeEvidence<'a, 'capture>>,
    }
    let mut owners: std::collections::BTreeMap<&str, Vec<TypeRole<'_, '_>>> =
        std::collections::BTreeMap::new();
    let mut methods = std::collections::HashMap::new();
    let mut declarations = std::collections::HashMap::new();
    let include_fields = crate::spring_meta::semantic::includes_autowired(fidelity);
    let field_roles: Vec<_> = if include_fields { unique_field_roles(roles).collect() } else { Vec::new() };
    let mut enclosing_demands = std::collections::HashSet::new();
    for &role in &field_roles {
        if let (Some(field), Some(JvmProjection::DeclaredFieldType { owner_role, alternate_owner_role, .. })) =
            (role.observation.occurrence.field_owner(), role.recipe.projection)
        {
            enclosing_demands.insert((field.binary_type.as_str(), owner_role));
            if let Some(alternate) = alternate_owner_role {
                enclosing_demands.insert((field.binary_type.as_str(), alternate));
            }
        }
    }
    let declaration_key = |occurrence: &super::Occurrence, start, end| {
        (occurrence.span.0, occurrence.span.1, start, end)
    };
    for role in roles {
        let occurrence = role.observation.occurrence;
        if role.recipe.projects_configuration_properties() && let Some(ty) = occurrence.type_owner() {
            enclosing_demands.insert((ty.binary_type.as_str(), role.recipe.role));
        }
        if let Some(method) = occurrence.method_owner() {
            // The admitted method role vocabulary currently has one role.
            *methods.entry((method.start, method.end)).or_insert(0usize) += 1;
            if let Some(owner_role) = role.recipe.bean_owner_role() {
                enclosing_demands.insert((method.binary_type.as_str(), owner_role));
                declarations.entry(declaration_key(occurrence, method.start, method.end))
                    .or_insert_with(WrittenProperty::default);
            }
        }
    }
    for role in roles {
        let occurrence = role.observation.occurrence;
        if let Some(ty) = occurrence.type_owner()
            && enclosing_demands.contains(&(ty.binary_type.as_str(), role.recipe.role))
        {
            declarations.entry(declaration_key(occurrence, ty.start, ty.end))
                .or_insert_with(WrittenProperty::default);
        }
    }
    if !declarations.is_empty() {
        for declaration in &syntax.declarations {
            if let Some(needed) = declarations.get_mut(&(declaration.annotation.start, declaration.annotation.end,
                declaration.declaration.start, declaration.declaration.end)) {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|work| work.jvm_requested_declaration_operands += 1);
                needed.record(Some(declaration));
            }
        }
    }
    let written_declaration = |occurrence: &super::Occurrence, start, end| {
        declarations.get(&declaration_key(occurrence, start, end))?
            .unique_ref().copied()
    };
    for role in roles {
        let Some(ty) = role.observation.occurrence.type_owner() else {
            continue;
        };
        let key = declaration_key(role.observation.occurrence, ty.start, ty.end);
        let Some(written) = declarations.get(&key) else { continue };
        let label = written.unique_ref().copied()
            .filter(|declaration| declaration.enclosing_type.is_none())
            .and_then(|declaration| source.get(declaration.name.clone()));
        let classified = owners.entry(ty.binary_type.as_str()).or_default();
        // The type role vocabulary bounds the number of distinct entries.
        // Multiple written occurrences of one role cannot establish a unique
        // subject, even when their semantic classifications agree.
        if let Some(prior) = classified
            .iter_mut()
            .find(|prior| prior.kind == role.recipe.role)
        {
            prior.occurrences.record(Some((ty, role, label)));
        } else {
            let mut occurrences = WrittenProperty::default();
            occurrences.record(Some((ty, role, label)));
            classified.push(TypeRole {
                kind: role.recipe.role,
                occurrences,
            });
        }
    }
    for role in roles {
        match role.recipe.projection {
            _ if role.recipe.projects_configuration_properties() => {
                let Some(ty) = role.observation.occurrence.type_owner() else {
                    continue;
                };
                let Some((_, selected, Some(label))) = owners
                    .get(ty.binary_type.as_str())
                    .and_then(|classified| {
                        classified
                            .iter()
                            .find(|entry| entry.kind == role.recipe.role)
                    })
                    .and_then(|entry| entry.occurrences.unique_ref())
                    .copied()
                else { continue };
                if !std::ptr::eq(selected, role) { continue; }
                let Some(mut edge) = role.recipe.edge(label, label) else { continue };
                let endpoint = declaration(ty.start, ty.end, label, "type_declaration");
                attach_declaration(&mut edge.subject, endpoint.clone());
                attach_declaration(&mut edge.object, endpoint);
                emit(edge, &[role]);
            }
            Some(JvmProjection::EnclosingType {
                relation: SemanticRelation::BeanProduces,
                ..
            }) => {
                let Some(owner_role) = role.recipe.bean_owner_role() else { continue };
                let Some(method) = role.observation.occurrence.method_owner() else {
                    continue;
                };
                if methods.get(&(method.start, method.end)) != Some(&1) {
                    continue;
                }
                // Declaring type is established separately from HTTP's
                // narrower inheritance qualification.
                let Some((ty, enclosing, Some(label))) = owners
                    .get(method.binary_type.as_str())
                    .and_then(|classified| classified.iter().find(|entry| entry.kind == owner_role))
                    .and_then(|entry| entry.occurrences.unique_ref().copied())
                else {
                    continue;
                };
                let occurrence = role.observation.occurrence;
                let Some(written) = written_declaration(occurrence, method.start, method.end)
                else { continue };
                let Some(method) = occurrence.qualified_method_owner(ty, written, source) else { continue };
                let Some(mut edge) = role.recipe.edge(label, &method.name) else { continue };
                attach_declaration(
                    &mut edge.subject,
                    declaration(ty.start, ty.end, label, "type_declaration"),
                );
                attach_declaration(
                    &mut edge.object,
                    declaration(method.start, method.end, &method.name, "method_declaration"),
                );
                emit(edge, &[enclosing, role]);
            }
            _ => {}
        }
    }
    let mut written_fields = None;
    let mut field_owners = std::collections::HashMap::new();
    for &role in &field_roles {
        let occurrence = role.observation.occurrence;
        let Some(field) = occurrence.field_owner() else { continue };
        let origin = &role.resolved.primary.origin;
        let equivalent_origins = &role.resolved.equivalent_origins;
        tracing::trace!(target: "clean_ctx::semantic_java", owner, revision,
            annotation_span = ?occurrence.span, field_span = ?(field.start, field.end),
            declaring_type = %field.binary_type, field = %field.name,
            descriptor = ?field.descriptor, role = ?role.recipe.role,
            artifact = %role.observation.dependency.artifact,
            version = %role.observation.dependency.version,
            ?origin, ?equivalent_origins,
            "Qualified JVM field observation");
        let Some(JvmProjection::DeclaredFieldType {
            relation: SemanticRelation::Autowired,
            owner_role,
            alternate_owner_role,
        }) = role.recipe.projection else { continue };
        let matching = field_owners.entry((field.binary_type.as_str(), owner_role, alternate_owner_role))
            .or_insert_with(|| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|work| work.jvm_field_owner_selections += 1);
                owners.get(field.binary_type.as_str()).into_iter().flatten()
                    .filter(|entry| role.recipe.field_owner_matches(entry.kind))
                    .filter_map(|entry| match entry.occurrences.unique_ref().copied() {
                        Some((owner, enclosing, Some(label))) => Some((owner, enclosing, label)),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            });
        let Some((ty, _, label)) = matching.first().copied() else { continue };
        if matching.iter().any(|(other, _, _)| *other != ty)
            || ty.start > field.start || field.end > ty.end
        {
            continue;
        }
        // Compiler erasure proves a declared type, not a runtime bean
        // or a canonical destination declaration. Keep the ordinary display
        // endpoint and retain the full field descriptor in role provenance.
        let written_fields = written_fields.get_or_insert_with(|| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|work| work.jvm_field_syntax_indexes += 1);
            let mut index: std::collections::HashMap<_, _> = field_roles.iter()
                .filter(|role| matches!(role.recipe.projection, Some(JvmProjection::DeclaredFieldType {
                    relation: SemanticRelation::Autowired, ..
                })))
                .filter_map(|role| {
                    let occurrence = role.observation.occurrence;
                    let field = occurrence.field_owner()?;
                    Some(((occurrence.span.0, occurrence.span.1, field.name.as_str()), WrittenProperty::default()))
                }).collect();
            for field in &syntax.fields {
                let Some(name) = source.get(field.name.clone()) else { continue };
                if let Some(needed) = index.get_mut(&(field.annotation.start, field.annotation.end, name)) {
                    #[cfg(test)]
                    crate::work_observations_af_perf_002::update(|work| work.jvm_requested_field_operands += 1);
                    needed.record(Some(field));
                }
            }
            index
        });
        let (annotation_start, annotation_end) = role.observation.occurrence.span;
        let Some(syntax) = written_fields.get(&(annotation_start, annotation_end, field.name.as_str()))
            .and_then(|occurrence| occurrence.unique_ref().copied())
        else { continue };
        let Some(written_type) = occurrence.qualified_display_type(ty, syntax, source) else { continue };
        let Some(mut edge) = role.recipe.edge(label, written_type) else { continue };
        attach_declaration(&mut edge.subject, declaration(ty.start, ty.end, label, "type_declaration"));
        let mut provenance: Vec<_> = matching.iter().map(|(_, enclosing, _)| *enclosing).collect();
        provenance.push(role);
        emit(edge, &provenance);
    }
}
