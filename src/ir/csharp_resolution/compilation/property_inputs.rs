//! Native property and generic argument evidence from the compilation capture.
use super::{AttributeInput, ClassInput, attribute_inputs::{AttributeCaptures, direct_attributes}, resolve_direct_base, with_attribute_evidence};
use crate::compression::capture_pipeline::CapturedNode;
use crate::ir::csharp_resolution::{
    CSharpResolution, CSharpResolutionEvidence, CSharpResolutionReason, CSharpSourceSpan,
    CSharpTypeIdentity, CSharpTypeIdentityOrigin,
};
use crate::ir::csharp_symbols::{CSharpSourceSymbolIndex, CSharpSymbolComposition, CSharpSymbolKey};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Native dispatch requirements, compiled by the semantic consumer. The
/// resolver uses these only to select argument evidence, never as proof.
#[derive(Default)]
pub(crate) struct PropertyArgumentDemands {
    by_identity: BTreeMap<String, BTreeMap<usize, BTreeSet<usize>>>,
    terminals: BTreeSet<String>,
}

impl PropertyArgumentDemands {
    pub(crate) fn insert(&mut self, identity: &str, arity: usize, argument: usize) {
        self.by_identity.entry(identity.to_owned()).or_default().entry(arity).or_default().insert(argument);
        self.terminals.insert(identity.rsplit('.').next().unwrap_or(identity).to_owned());
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.by_identity.is_empty()
    }

    pub(crate) fn indices(&self, identity: &CSharpTypeIdentity) -> Option<&BTreeSet<usize>> {
        self.by_identity.get(&identity.qualified_name)?.get(&identity.generic_arity)
    }

    /// Candidate nomination only. An unqualified receiver may later become a
    /// known external type when a competing declaration is removed.
    fn may_match(&self, written: &str, scope: &super::Scope) -> bool {
        self.matches_type_head(written)
            || super::super::aliases::alias_dependency_targets(written, &scope.aliases)
                .iter().any(|target| self.matches_type_head(target))
    }

    fn matches_type_head(&self, written: &str) -> bool {
        let head = written.split('<').next().unwrap_or_default().trim();
        if let Some(qualified) = head.strip_prefix("global::") {
            return self.matches_qualified_head(qualified);
        }
        if head.contains('.') {
            return self.matches_qualified_head(head);
        }
        self.terminals.contains(head.trim_start_matches('@'))
    }

    fn matches_qualified_head(&self, head: &str) -> bool {
        if head.contains(char::is_whitespace) {
            let mut segments = head.split('.').map(str::trim);
            let mut normalized = String::with_capacity(head.len());
            normalized.push_str(segments.next().unwrap_or_default());
            for segment in segments {
                normalized.push('.');
                normalized.push_str(segment);
            }
            return self.by_identity.contains_key(&normalized);
        }
        self.by_identity.contains_key(head)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum PropertyDemand<'a> {
    None,
    Selected(&'a PropertyArgumentDemands),
    #[cfg(any(test, feature = "dotnet"))]
    WrittenAttributes {
        names: &'a [&'a str],
        external: &'a [CSharpTypeIdentity],
    },
    #[cfg(feature = "dotnet")]
    SelectedWithAttributes {
        demands: &'a PropertyArgumentDemands,
        names: &'a [&'a str],
        external: &'a [CSharpTypeIdentity],
    },
    #[cfg(test)]
    All,
}

#[cfg(any(test, feature = "dotnet"))]
type WrittenAttributeFilter<'a> = (&'a [&'a str], &'a [CSharpTypeIdentity]);

impl<'a> PropertyDemand<'a> {
    fn selected(self) -> Option<&'a PropertyArgumentDemands> {
        match self {
            Self::Selected(demands) => Some(demands),
            #[cfg(feature = "dotnet")]
            Self::SelectedWithAttributes { demands, .. } => Some(demands),
            _ => None,
        }
    }

    #[cfg(any(test, feature = "dotnet"))]
    fn written_attributes(self) -> Option<WrittenAttributeFilter<'a>> {
        match self {
            Self::WrittenAttributes { names, external } => Some((names, external)),
            #[cfg(feature = "dotnet")]
            Self::SelectedWithAttributes { names, external, .. } => Some((names, external)),
            _ => None,
        }
    }

    #[cfg(feature = "dotnet")]
    pub(crate) fn with_attribute_demand(self, other: Self) -> Self {
        match (self, other) {
            (Self::Selected(demands), Self::WrittenAttributes { names, external }) =>
                Self::SelectedWithAttributes { demands, names, external },
            (Self::None, attributes) => attributes,
            (selected, _) => selected,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PropertyInput {
    name: String,
    span: CSharpSourceSpan,
    written_type: String,
    type_span: CSharpSourceSpan,
    arguments: Vec<(CSharpSourceSpan, String)>,
    attributes: Vec<AttributeInput>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct PropertyInputs {
    properties: Vec<PropertyInput>,
    type_parameters: Vec<String>,
    fields: Vec<WrittenField>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct WrittenField {
    pub(crate) members: BTreeMap<usize, String>,
    pub(crate) attributes: BTreeMap<(usize, usize), WrittenFieldAttribute>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WrittenFieldAttribute {
    pub(crate) name: String,
    pub(crate) bare: bool,
    members: Vec<super::WrittenAttributeMember>,
}

impl WrittenFieldAttribute {
    #[cfg(feature = "dotnet")]
    pub(crate) fn member(&self, name: &str) -> Option<&super::WrittenAttributeMember> {
        unique_named_member(&self.members, name)
    }
}

impl PropertyInputs {
    #[cfg(any(test, feature = "dotnet"))]
    pub(super) fn written_fields(&self, demand: PropertyDemand<'_>) -> Vec<WrittenField> {
        let Some((names, _)) = demand.written_attributes() else {
            return Vec::new();
        };
        self.fields.iter().filter(|field| {
            field.attributes.values().any(|attribute| names.contains(&attribute.name.as_str()))
        })
            .cloned().collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedProperty {
    pub file: String,
    pub owner_span: CSharpSourceSpan,
    pub name: String,
    pub span: CSharpSourceSpan,
    pub type_span: CSharpSourceSpan,
    pub(super) type_requested: bool,
    pub written_type: String,
    pub type_resolution: CSharpResolution<CSharpTypeIdentity>,
    pub arguments: Vec<ResolvedTypeArgument>,
    attributes: Vec<AttributeInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PropertyAttributeIdentity {
    resolution: CSharpResolution<CSharpTypeIdentity>,
    possible_external: Option<std::sync::Arc<[String]>>,
}

impl ResolvedProperty {
    #[cfg(feature = "dotnet")]
    pub(crate) fn known_attribute_positional_string(
        &self,
        identity_name: &str,
    ) -> Option<(usize, usize)> {
        self.unique_known_attribute(identity_name)?.positional_string
    }

    #[cfg(feature = "dotnet")]
    pub(crate) fn known_attribute_member_string(
        &self,
        identity_name: &str,
        member_name: &str,
    ) -> Option<(usize, usize)> {
        unique_named_member(&self.unique_known_attribute(identity_name)?.named_members, member_name)?.string
    }

    #[cfg(feature = "dotnet")]
    fn unique_known_attribute(&self, identity_name: &str) -> Option<&AttributeInput> {
        let mut attributes = self.attributes.iter().filter(|attribute| {
            !attribute.explicit_target && attribute.property_identity.as_ref().is_some_and(|proof| {
                match &proof.resolution {
                    CSharpResolution::Resolved { identity, .. } =>
                        identity.origin == CSharpTypeIdentityOrigin::KnownExternal
                            && identity.qualified_name == identity_name,
                    _ => proof.possible_external.as_deref().is_some_and(|names| {
                        names.iter().any(|name| name == identity_name)
                    }),
                }
            })
        });
        let attribute = attributes.next()?;
        if attributes.next().is_some() {
            return None;
        }
        matches!(
            attribute.property_identity.as_ref().map(|proof| &proof.resolution),
            Some(CSharpResolution::Resolved { .. })
        ).then_some(attribute)
    }

    #[cfg(feature = "dotnet")]
    pub(crate) fn written_attribute_identity(
        &self,
        span: CSharpSourceSpan,
    ) -> Option<&CSharpResolution<CSharpTypeIdentity>> {
        self.attributes.iter().find(|attribute| attribute.span == span)?.property_identity.as_ref()
            .map(|proof| &proof.resolution)
    }

    #[cfg(any(test, feature = "dotnet"))]
    pub(crate) fn written_attribute_member(
        &self,
        attribute_name: &str,
        member_name: &str,
    ) -> Option<&super::WrittenAttributeMember> {
        unique_named_member(&self.unique_written_attribute(attribute_name)?.named_members, member_name)
    }

    #[cfg(feature = "dotnet")]
    pub(crate) fn bare_written_attribute(&self, attribute_name: &str) -> Option<CSharpSourceSpan> {
        let attribute = self.unique_written_attribute(attribute_name)?;
        attribute.without_arguments.then_some(attribute.span)
    }

    #[cfg(any(test, feature = "dotnet"))]
    fn unique_written_attribute(&self, attribute_name: &str) -> Option<&AttributeInput> {
        let mut attributes = self.attributes.iter()
            .filter(|attribute| !attribute.explicit_target && attribute.written == attribute_name);
        let attribute = attributes.next()?;
        attributes.next().is_none().then_some(attribute)
    }

    pub(crate) fn written_attributes(&self) -> impl Iterator<Item = (&str, CSharpSourceSpan, Option<(usize, usize)>, bool)> {
        self.attributes.iter().map(|attribute| (
            attribute.written.as_str(), attribute.span, attribute.positional_string, attribute.explicit_target,
        ))
    }
}

#[cfg(any(test, feature = "dotnet"))]
fn unique_named_member<'a>(
    members: &'a [super::WrittenAttributeMember],
    name: &str,
) -> Option<&'a super::WrittenAttributeMember> {
    let mut members = members.iter().filter(|member| member.name == name);
    let member = members.next()?;
    members.next().is_none().then_some(member)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedTypeArgument {
    pub span: CSharpSourceSpan,
    pub written: String,
    pub requested: bool,
    pub resolution: CSharpResolution<CSharpTypeIdentity>,
}

fn span(capture: &CapturedNode) -> CSharpSourceSpan {
    CSharpSourceSpan { start_byte: capture.start_byte, end_byte: capture.end_byte }
}

pub(super) fn collect(
    captures: &[CapturedNode],
    attributes: &AttributeCaptures,
    declarations: &crate::ir::pipeline::CSharpDeclarationInputs,
) -> BTreeMap<(usize, usize), PropertyInputs> {
    let mut matches = BTreeMap::<usize, Vec<&CapturedNode>>::new();
    for capture in captures {
        matches.entry(capture.match_index).or_default().push(capture);
    }
    let mut arguments = BTreeMap::<_, BTreeMap<_, _>>::new();
    let mut generic_owners = BTreeMap::<_, Vec<String>>::new();
    for matched in matches.values() {
        let find = |name: &str| matched.iter().copied().find(|capture| capture.name == name);
        if let (Some(property), Some(argument)) = (
            find("csharp.property_argument_owner"),
            find("csharp.property_type_argument"),
        ) {
            arguments.entry((property.start_byte, property.end_byte))
                .or_default()
                .insert((argument.start_byte, argument.end_byte), argument.raw_text.clone());
        }
        if let (Some(owner), Some(parameter)) = (
            find("csharp.property_scope_owner").or_else(|| find("csharp.generic_class")),
            find("csharp.property_scope_parameter").or_else(|| find("csharp.class_type_parameter")),
        ) {
            generic_owners.entry((owner.start_byte, owner.end_byte))
                .or_default().push(parameter.raw_text.clone());
        }
    }
    let mut properties = BTreeMap::new();
    let mut owners = BTreeMap::<_, PropertyInputs>::new();
    let mut fields = BTreeMap::<_, WrittenField>::new();
    let mut field_owners = BTreeMap::new();
    for matched in matches.values() {
        let find = |name: &str| matched.iter().copied().find(|capture| capture.name == name);
        if let Some(field) = find("csharp.field_declaration_site") {
            let field_key = (field.start_byte, field.end_byte);
            if let (Some(owner), Some(member)) =
                (find("csharp.field_member_owner"), find("csharp.field_member_name"))
            {
                field_owners.insert(field_key, (owner.start_byte, owner.end_byte));
                fields.entry(field_key).or_default().members.insert(
                    member.start_byte, member.raw_text.clone(),
                );
            }
            if let Some(attribute) = find("csharp.field_attribute_site") {
                let key = (attribute.start_byte, attribute.end_byte);
                if (!declarations.explicitly_targeted_attributes.contains(&key)
                    || declarations.field_targeted_attributes.contains(&key))
                    && let Some(name) = declarations.attribute_names.get(&key)
                {
                    fields.entry(field_key).or_default().attributes.insert(key, WrittenFieldAttribute {
                        name: name.clone(),
                        bare: declarations.attributes_without_arguments.contains(&key),
                        members: super::attribute_inputs::named_members(declarations, key),
                    });
                }
            }
        }
        let (Some(class), Some(property), Some(name), Some(ty)) = (
            find("csharp.property_owner"), find("csharp.property_site"),
            find("csharp.property_name"), find("csharp.property_type"),
        ) else { continue };
        let key = (property.start_byte, property.end_byte);
        properties.entry((class.start_byte, class.end_byte, key)).or_insert_with(|| PropertyInput {
            name: name.raw_text.clone(),
            span: span(property),
            written_type: ty.raw_text.clone(),
            type_span: span(ty),
            attributes: direct_attributes(
                attributes, key, declarations, "csharp.property_attribute",
                &declarations.property_targeted_attributes,
            ),
            arguments: arguments.remove(&key).unwrap_or_default().into_iter()
                .map(|((start_byte, end_byte), text)| (CSharpSourceSpan { start_byte, end_byte }, text))
                .collect(),
        });
    }
    for (field, owner) in field_owners {
        if let Some(field) = fields.remove(&field) && !field.attributes.is_empty() {
            owners.entry(owner).or_default().fields.push(field);
        }
    }
    for ((start, end, _), property) in properties {
        owners.entry((start, end)).or_default().properties.push(property);
    }
    // Declaration spans are nested or disjoint. Advance through generic owners
    // once, retaining only enclosing scopes at each property owner.
    let mut generic_owners = generic_owners.into_iter().peekable();
    let mut active = Vec::<(usize, Vec<String>)>::new();
    for (&(start, end), owner) in &mut owners {
        active.retain(|(scope_end, _)| *scope_end >= end);
        while generic_owners.peek().is_some_and(|((scope_start, _), _)| *scope_start <= start) {
            if let Some(((_, scope_end), parameters)) = generic_owners.next()
                && scope_end >= end
            {
                active.push((scope_end, parameters));
            }
        }
        owner.type_parameters = active.iter().flat_map(|(_, parameters)| parameters.iter().cloned()).collect();
    }
    owners
}

pub(super) fn resolve<'a>(
    input: &'a ClassInput,
    known_external: &[CSharpTypeIdentity],
    index: &CSharpSourceSymbolIndex,
    demand: PropertyDemand<'_>,
) -> Vec<ResolvedProperty> {
    if input.properties.properties.is_empty()
        || matches!(demand, PropertyDemand::None)
        || matches!(demand, PropertyDemand::Selected(demands) if demands.is_empty())
    {
        return Vec::new();
    }
    let mut scope = input.scope.clone();
    scope.containing_type_path.push(input.part.key.name.clone());
    let mut resolved_types = HashMap::new();
    let mut nominated_types = HashMap::new();
    #[cfg(any(test, feature = "dotnet"))]
    let mut attribute_identities = HashMap::new();
    let mut resolve = |written: &'a str, span| {
        let resolution = resolved_types.entry(written).or_insert_with(|| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| counts.csharp_property_type_resolutions += 1);
            resolve_operand(written, &input.properties.type_parameters, &scope, known_external, index)
        });
        with_attribute_evidence(resolution.clone(), &input.part.file, span)
    };
    let selected = demand.selected().filter(|demand| !demand.is_empty());
    input.properties.properties.iter().filter_map(|property| {
        #[cfg(any(test, feature = "dotnet"))]
        let attribute_evidence = demand.written_attributes().map(|(names, external)| {
            let attributes: Vec<_> = property.attributes.iter()
                .filter(|attribute| !attribute.explicit_target)
                .filter_map(|attribute| {
                    let identity = attribute_identities.entry(attribute.written.as_str())
                        .or_insert_with(|| {
                            let possible_external = possible_attribute_identities(
                                &attribute.written, names, external, &scope,
                            )?;
                            #[cfg(test)]
                            crate::work_observations_af_perf_002::update(|counts| {
                                counts.csharp_property_attribute_resolutions += 1;
                            });
                            let resolution = super::scoped_attribute_resolution(
                                &attribute.written, &scope, external, index,
                            );
                            let possible_external = (!possible_external.is_empty()
                                && !matches!(&resolution, CSharpResolution::Resolved { .. }))
                                .then(|| possible_external.into_iter().map(str::to_owned)
                                    .collect::<std::sync::Arc<[_]>>());
                            Some(PropertyAttributeIdentity { resolution, possible_external })
                        }).as_ref()?;
                    let mut attribute = attribute.clone();
                    attribute.property_identity = Some(PropertyAttributeIdentity {
                        resolution: with_attribute_evidence(
                            identity.resolution.clone(), &input.part.file, attribute.span,
                        ),
                        possible_external: identity.possible_external.clone(),
                    });
                    Some(attribute)
                })
                .collect();
            attributes
        });
        #[cfg(not(any(test, feature = "dotnet")))]
        let attribute_evidence: Option<Vec<AttributeInput>> = None;
        let nominated = selected.is_some_and(|demands| {
            *nominated_types.entry(property.written_type.as_str())
                .or_insert_with(|| demands.may_match(&property.written_type, &scope))
        });
        let catalog_type = nominated || {
            #[cfg(test)]
            { matches!(demand, PropertyDemand::All) }
            #[cfg(not(test))]
            { false }
        };
        if !catalog_type && attribute_evidence.as_ref().is_none_or(Vec::is_empty) {
            return None;
        }
        let type_resolution = if catalog_type {
            resolve(&property.written_type, property.type_span)
        } else {
            CSharpResolution::Unresolved(CSharpResolutionReason::MissingAuthority)
        };
        let indices = match (selected, &type_resolution) {
            (Some(demands), CSharpResolution::Resolved { identity, .. })
                if identity.origin == super::super::CSharpTypeIdentityOrigin::KnownExternal =>
            {
                demands.indices(identity)
            }
            _ => None,
        };
        #[cfg(test)]
        let all = matches!(demand, PropertyDemand::All);
        #[cfg(not(test))]
        let all = false;
        Some(ResolvedProperty {
            file: input.part.file.clone(),
            owner_span: input.part.span,
            name: property.name.clone(),
            span: property.span,
            type_span: property.type_span,
            type_requested: catalog_type,
            written_type: property.written_type.clone(),
            attributes: if catalog_type {
                let mut attributes = property.attributes.clone();
                for observed in attribute_evidence.into_iter().flatten() {
                    if let Some(attribute) = attributes.iter_mut().find(|attribute| attribute.span == observed.span) {
                        *attribute = observed;
                    }
                }
                attributes
            } else {
                attribute_evidence.unwrap_or_default()
            },
            type_resolution,
            arguments: property.arguments.iter().filter(|_| catalog_type).enumerate().map(|(index, (span, written))| {
                let requested = all || indices.is_some_and(|indices| indices.contains(&index));
                ResolvedTypeArgument {
                    span: *span,
                    written: written.clone(),
                    requested,
                    resolution: if requested {
                        resolve(written, *span)
                    } else {
                        CSharpResolution::Unresolved(CSharpResolutionReason::MissingAuthority)
                    },
                }
            }).collect(),
        })
    }).collect()
}

#[cfg(any(test, feature = "dotnet"))]
fn possible_attribute_identities<'a>(
    written: &str,
    names: &[&str],
    identities: &'a [CSharpTypeIdentity],
    scope: &super::Scope,
) -> Option<Vec<&'a str>> {
    let targets = super::super::aliases::alias_dependency_targets(written, &scope.aliases);
    let forms = || std::iter::once(written).chain(targets.iter().map(String::as_str))
        .map(|form| form.strip_prefix("global::").unwrap_or(form));
    let possible: Vec<_> = identities.iter().filter(|identity| {
        forms().any(|candidate| {
            identity.qualified_name == candidate
                || identity.qualified_name.strip_suffix("Attribute") == Some(candidate)
                || (!candidate.contains('.') && (
                    identity.terminal_name == candidate
                        || identity.terminal_name.strip_suffix("Attribute") == Some(candidate)
                ))
        })
    }).map(|identity| identity.qualified_name.as_str()).collect();
    let nominated = !possible.is_empty() || forms().any(|candidate| {
        let short_name = candidate.strip_suffix("Attribute");
        names.contains(&candidate)
            || short_name.is_some_and(|name| names.contains(&name))
    });
    nominated.then_some(possible)
}

fn resolve_operand(
    written: &str,
    type_parameters: &[String],
    scope: &super::Scope,
    known_external: &[CSharpTypeIdentity],
    index: &CSharpSourceSymbolIndex,
) -> CSharpResolution<CSharpTypeIdentity> {
    let written_name = written.trim().trim_start_matches('@');
    if type_parameters.iter().any(|parameter| parameter.trim_start_matches('@') == written_name) {
        return CSharpResolution::Unsupported(CSharpResolutionReason::MissingAuthority);
    }
    let mut resolution = resolve_direct_base(written, scope, known_external, index);
    if let CSharpResolution::Resolved { identity, evidence, .. } = &mut resolution
        && identity.origin == CSharpTypeIdentityOrigin::AdmittedSource
    {
        let key = CSharpSymbolKey {
            namespace_path: identity.namespace_path.clone(),
            containing_type_path: identity.containing_type_path.clone(),
            name: identity.terminal_name.clone(),
            generic_arity: identity.generic_arity,
        };
        let Some(CSharpSymbolComposition::Resolved(symbol)) = index.get(&key) else {
            return CSharpResolution::Unresolved(CSharpResolutionReason::MissingAuthority);
        };
        evidence.extend(symbol.parts.iter().map(|part| CSharpResolutionEvidence {
            file: part.file.clone(),
            span: part.span,
        }));
    }
    resolution
}
