//! Operation-scoped interpretation of a borrowed native compilation.
use super::known_types::{AttributeRole, BaseRole, attribute_role, base_role};
use crate::ir::csharp_resolution::{CSharpResolvedAttribute, CSharpResolvedClass};
use crate::ir::csharp_resolution::PropertyDemand;
use crate::semantic_intelligence::catalog::Plan;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use super::property_relationships::PropertyProjection;
use crate::ir::csharp_resolution::ResolvedProperty;

#[cfg(feature = "angular")]
type RolePlanSlots<'a> = (
    Option<&'a Plan<String>>,
    Option<&'a Plan<String>>,
    Option<&'a Plan<String>>,
    Option<&'a Plan<String>>,
);

#[cfg(feature = "angular")]
#[derive(Clone)]
pub(crate) struct InstalledClrRolePlan {
    pub(crate) scope: crate::workspace::scope::WorkspaceScope,
    pub(crate) base_enrolled: bool,
    pub(crate) attribute_enrolled: bool,
    pub(crate) entity_property_enrolled: bool,
    pub(crate) written_invocation_enrolled: bool,
    pub(crate) plan: Option<std::sync::Arc<Plan<String>>>,
    pub(crate) dependencies: Vec<crate::layers::meta::semantic::SemanticDependency>,
}

#[cfg(feature = "angular")]
impl InstalledClrRolePlan {
    pub(crate) fn decisions<'a>(
        &'a self,
        classes: &'a [CSharpResolvedClass],
    ) -> (RoleDecisions<'a>, [u8; 32]) {
        self.pin().decisions(classes)
    }

    pub(crate) fn pin(&self) -> PinnedClrRolePlan<'_> {
        let current = self.plan.as_deref().filter(|_| {
            crate::layers::meta::semantic::SemanticDependency::all_current(&self.dependencies)
        });
        let enrollment = (self.base_enrolled, self.attribute_enrolled, self.entity_property_enrolled, self.written_invocation_enrolled);
        let slots = installed_slots(enrollment, current);
        let digest = installed_digest(enrollment, slots);
        PinnedClrRolePlan { slots, digest }
    }
}

#[cfg(feature = "angular")]
pub(crate) struct PinnedClrRolePlan<'a> {
    slots: RolePlanSlots<'a>,
    digest: [u8; 32],
}

#[cfg(feature = "angular")]
impl<'a> PinnedClrRolePlan<'a> {
    pub(crate) fn decisions(&self, classes: &'a [CSharpResolvedClass]) -> (RoleDecisions<'a>, [u8; 32]) {
        (RoleDecisions::with_slots(classes, self.slots.0, self.slots.1, self.slots.2, self.slots.3), self.digest)
    }

    pub(crate) fn property_demand(&self) -> PropertyDemand<'a> {
        property_demand(self.slots.2)
    }
}

pub(crate) fn embedded_property_demand() -> PropertyDemand<'static> {
    property_demand(Some(super::known_types::plan()))
}

fn property_demand(plan: Option<&Plan<String>>) -> PropertyDemand<'_> {
    plan.map(Plan::property_demands)
        .filter(|demands| !demands.is_empty())
        .map_or(PropertyDemand::None, PropertyDemand::Selected)
}

#[cfg(feature = "angular")]
fn installed_slots(
    enrollment: (bool, bool, bool, bool),
    plan: Option<&Plan<String>>,
) -> RolePlanSlots<'_> {
    use crate::semantic_intelligence::catalog::{CLR_ATTRIBUTE_SLOT, CLR_BASE_SLOT, CLR_ENTITY_PROPERTY_SLOT, CLR_WRITTEN_INVOCATION_SLOT};
    let embedded = super::known_types::plan();
    let select = |enrolled, slot| {
        if enrolled {
            plan.filter(|plan| plan.clr_recipe_revision(slot).is_some())
        } else {
            Some(embedded)
        }
    };
    (select(enrollment.0, CLR_BASE_SLOT), select(enrollment.1, CLR_ATTRIBUTE_SLOT),
        select(enrollment.2, CLR_ENTITY_PROPERTY_SLOT), select(enrollment.3, CLR_WRITTEN_INVOCATION_SLOT))
}

#[cfg(feature = "angular")]
fn installed_digest(
    enrollment: (bool, bool, bool, bool),
    slots: RolePlanSlots<'_>,
) -> [u8; 32] {
    use crate::semantic_intelligence::catalog::{CLR_ATTRIBUTE_SLOT, CLR_BASE_SLOT, CLR_ENTITY_PROPERTY_SLOT, CLR_WRITTEN_INVOCATION_SLOT};
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    let extended = enrollment.2 || enrollment.3;
    digest.update(if extended { b"clr-enrolled-type-roles-v3" } else { b"clr-enrolled-type-roles-v1" });
    for (index, (enrolled, plan, slot)) in [
        (enrollment.0, slots.0, CLR_BASE_SLOT),
        (enrollment.1, slots.1, CLR_ATTRIBUTE_SLOT),
        (enrollment.2, slots.2, CLR_ENTITY_PROPERTY_SLOT),
        (enrollment.3, slots.3, CLR_WRITTEN_INVOCATION_SLOT),
    ].into_iter().enumerate() {
        if index >= 2 && !enrolled {
            continue;
        }
        if extended {
            digest.update(slot.as_bytes());
        }
        digest.update([u8::from(enrolled)]);
        let revision = plan.and_then(|plan| plan.clr_recipe_revision(slot));
        digest.update([u8::from(revision.is_some())]);
        if let Some(revision) = revision {
            digest.update(revision.digest);
        }
    }
    digest.finalize().into()
}

#[cfg(feature = "angular")]
pub(crate) fn installed_clr_digest(
    base_enrolled: bool,
    attribute_enrolled: bool,
    entity_property_enrolled: bool,
    written_invocation_enrolled: bool,
    plan: Option<&Plan<String>>,
) -> [u8; 32] {
    let enrollment = (base_enrolled, attribute_enrolled, entity_property_enrolled, written_invocation_enrolled);
    installed_digest(enrollment, installed_slots(enrollment, plan))
}

/// All consumers of the same native compilation and pinned knowledge plan
/// borrow these decisions. A new compilation or plan owns a new operation.
pub(crate) struct RoleDecisions<'a> {
    classes: Vec<ClassRoleDecision<'a>>,
    pub(super) attribute_plan: Option<&'a Plan<String>>,
    pub(super) entity_property_plan: Option<&'a Plan<String>>,
    pub(super) written_invocation_plan: Option<&'a Plan<String>>,
    source_revisions: Option<&'a HashMap<&'a str, &'a str>>,
}

impl<'a> RoleDecisions<'a> {
    pub(crate) fn new(classes: &'a [CSharpResolvedClass]) -> Self {
        Self::with_plan(classes, super::known_types::plan())
    }

    pub(crate) fn with_plan(classes: &'a [CSharpResolvedClass], plan: &'a Plan<String>) -> Self {
        Self::with_slots(classes, Some(plan), Some(plan), Some(plan), Some(plan))
    }

    fn with_slots(
        classes: &'a [CSharpResolvedClass],
        base_plan: Option<&'a Plan<String>>,
        attribute_plan: Option<&'a Plan<String>>,
        entity_property_plan: Option<&'a Plan<String>>,
        written_invocation_plan: Option<&'a Plan<String>>,
    ) -> Self {
        Self {
            classes: classes
                .iter()
                .map(|class| ClassRoleDecision::new(class, base_plan, attribute_plan, entity_property_plan))
                .collect(),
            attribute_plan,
            entity_property_plan,
            written_invocation_plan,
            source_revisions: None,
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &ClassRoleDecision<'a>> {
        self.classes.iter()
    }

    pub(crate) fn with_source_revisions(mut self, revisions: Option<&'a HashMap<&'a str, &'a str>>) -> Self {
        self.source_revisions = revisions;
        self
    }

    pub(super) fn property_dependencies(&self, projection: &PropertyProjection<'_>) -> Option<Vec<crate::layers::meta::semantic::SemanticDependency>> {
        self.bind_dependencies(projection.dependency_sources())
    }

    pub(super) fn source_revision(&self, source: &str) -> Option<&str> {
        self.source_revisions?.get(source).copied()
    }

    pub(super) fn bind_dependencies<'b>(
        &self,
        sources: impl IntoIterator<Item = &'b str>,
    ) -> Option<Vec<crate::layers::meta::semantic::SemanticDependency>> {
        let revisions = self.source_revisions?;
        let sources: std::collections::BTreeSet<_> = sources.into_iter().collect();
        sources.into_iter().map(|source| {
            let revision = revisions.get(source)?;
            Some(crate::layers::meta::semantic::SemanticDependency {
                file_path: source.to_owned(),
                source_hash: Some((*revision).to_owned()),
            })
        }).collect()
    }
}

pub(crate) struct ClassRoleDecision<'a> {
    pub(crate) native: &'a CSharpResolvedClass,
    base_plan: Option<&'a Plan<String>>,
    attribute_plan: Option<&'a Plan<String>>,
    property_plan: Option<&'a Plan<String>>,
    base: OnceCell<Option<BaseRole>>,
    attributes: OnceCell<Vec<OnceCell<Option<AttributeRole>>>>,
    properties: OnceCell<HashMap<&'a str, Vec<PropertyDecision<'a>>>>,
}

struct PropertyDecision<'a> {
    property: &'a ResolvedProperty,
    projection: OnceCell<Option<PropertyProjection<'a>>>,
}

impl<'a> ClassRoleDecision<'a> {
    pub(super) fn new(
        class: &'a CSharpResolvedClass,
        base_plan: Option<&'a Plan<String>>,
        attribute_plan: Option<&'a Plan<String>>,
        property_plan: Option<&'a Plan<String>>,
    ) -> Self {
        Self {
            native: class,
            base_plan,
            attribute_plan,
            property_plan,
            base: OnceCell::new(),
            attributes: OnceCell::new(),
            properties: OnceCell::new(),
        }
    }

    pub(super) fn base(&self) -> Option<BaseRole> {
        *self.base.get_or_init(|| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|counts| {
                counts.csharp_base_role_evaluations += 1;
            });
            base_role(self.base_plan?, &self.native.ancestry)
        })
    }

    pub(super) fn property_relationships<'b>(
        &'b self,
        file: &'b str,
    ) -> impl Iterator<Item = &'b PropertyProjection<'a>> + 'b {
        self.property_plan
            .filter(|plan| {
                !plan.property_demands().is_empty()
                    && !self.native.properties.is_empty()
                    && (self.properties.get().is_some()
                        || self.native.files.iter().any(|owner| owner == file))
                    && self.base() == Some(BaseRole::DbContext)
            })
            .into_iter().flat_map(move |plan| {
            self.properties.get_or_init(|| {
                let owners: HashSet<_> = self.native.raw_parts.iter()
                    .map(|part| (part.file.as_str(), part.span)).collect();
                let mut by_file: HashMap<_, Vec<_>> = HashMap::new();
                for property in &self.native.properties {
                    if owners.contains(&(property.file.as_str(), property.owner_span))
                        && crate::semantic_intelligence::csharp::external_type_identity(&property.type_resolution)
                            .is_some_and(|identity| {
                                property.arguments.len() == identity.generic_arity
                                    && plan.property_demands().indices(identity).is_some()
                            })
                    {
                        by_file.entry(property.file.as_str()).or_default().push(PropertyDecision {
                            property,
                            projection: OnceCell::new(),
                        });
                    }
                }
                by_file
            }).get(file).into_iter().flatten().filter_map(move |decision| {
                decision.projection.get_or_init(|| {
                    #[cfg(test)]
                    crate::work_observations_af_perf_002::update(|counts| counts.csharp_property_rule_evaluations += 1);
                    super::property_relationships::project(self, decision.property, plan)
                }).as_ref()
            })
        })
    }

    fn attributes(
        &self,
    ) -> impl Iterator<Item = (&'a CSharpResolvedAttribute, &OnceCell<Option<AttributeRole>>)> {
        self.native
            .attributes
            .iter()
            .zip(self.attributes.get_or_init(|| {
                self.native.attributes.iter().map(|_| OnceCell::new()).collect()
            }))
    }

    fn class_roles(&self) -> impl Iterator<Item = AttributeRole> {
        self.attributes().filter_map(|(attribute, cell)| {
            match evaluate_attribute(self.attribute_plan, attribute, cell)? {
                AttributeRole::TestClass => Some(AttributeRole::TestClass),
                AttributeRole::Controller if !attribute.explicit_target => {
                    Some(AttributeRole::Controller)
                }
                _ => None,
            }
        })
    }

    pub(crate) fn is_controller(&self) -> bool {
        self.base() == Some(BaseRole::Controller)
            || self.class_roles().any(|role| role == AttributeRole::Controller)
    }

    pub(super) fn is_test_class(&self) -> bool {
        self.class_roles().any(|role| role == AttributeRole::TestClass)
    }

    #[cfg(feature = "dotnet")]
    pub(super) fn has_role(&self) -> bool {
        self.base().is_some() || self.class_roles().next().is_some()
    }

    pub(super) fn route_attributes<'b>(
        &'b self,
        file: Option<&'b str>,
    ) -> impl Iterator<Item = &'a CSharpResolvedAttribute> + 'b {
        self.attributes().filter_map(move |(attribute, cell)| {
            (!attribute.explicit_target
                && file.is_none_or(|file| attribute.file == file)
                && evaluate_attribute(self.attribute_plan, attribute, cell) == Some(AttributeRole::Route))
                .then_some(attribute)
        })
    }
}

fn evaluate_attribute(
    plan: Option<&Plan<String>>,
    attribute: &CSharpResolvedAttribute,
    cell: &OnceCell<Option<AttributeRole>>,
) -> Option<AttributeRole> {
    *cell.get_or_init(|| {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| {
            counts.csharp_attribute_role_evaluations += 1;
        });
        attribute_role(plan?, attribute)
    })
}
