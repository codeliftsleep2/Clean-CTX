//! Operation-scoped interpretation of a borrowed native compilation.
use super::known_types::{AttributeRole, BaseRole, attribute_role, base_role};
use crate::ir::csharp_resolution::{CSharpResolvedAttribute, CSharpResolvedClass};
use crate::semantic_intelligence::catalog::Plan;
use std::cell::OnceCell;

#[cfg(feature = "angular")]
#[derive(Clone)]
pub(crate) struct InstalledClrRolePlan {
    pub(crate) scope: crate::workspace::scope::WorkspaceScope,
    pub(crate) base_enrolled: bool,
    pub(crate) attribute_enrolled: bool,
    pub(crate) plan: Option<std::sync::Arc<Plan<String>>>,
    pub(crate) dependencies: Vec<crate::layers::meta::semantic::SemanticDependency>,
}

#[cfg(feature = "angular")]
impl InstalledClrRolePlan {
    pub(crate) fn decisions<'a>(
        &'a self,
        classes: &'a [CSharpResolvedClass],
    ) -> (RoleDecisions<'a>, [u8; 32]) {
        let current = self.plan.as_deref().filter(|_| {
            crate::layers::meta::semantic::SemanticDependency::all_current(&self.dependencies)
        });
        let (base, attribute) = installed_slots(self.base_enrolled, self.attribute_enrolled, current);
        let digest = installed_digest(self.base_enrolled, self.attribute_enrolled, base, attribute);
        (RoleDecisions::with_slots(classes, base, attribute), digest)
    }
}

#[cfg(feature = "angular")]
fn installed_slots(
    base_enrolled: bool,
    attribute_enrolled: bool,
    plan: Option<&Plan<String>>,
) -> (Option<&Plan<String>>, Option<&Plan<String>>) {
    use crate::semantic_intelligence::catalog::{CLR_ATTRIBUTE_SLOT, CLR_BASE_SLOT};
    let embedded = super::known_types::plan();
    let select = |enrolled, slot| {
        if enrolled {
            plan.filter(|plan| plan.native_type_revision(slot).is_some())
        } else {
            Some(embedded)
        }
    };
    (select(base_enrolled, CLR_BASE_SLOT), select(attribute_enrolled, CLR_ATTRIBUTE_SLOT))
}

#[cfg(feature = "angular")]
fn installed_digest(
    base_enrolled: bool,
    attribute_enrolled: bool,
    base: Option<&Plan<String>>,
    attribute: Option<&Plan<String>>,
) -> [u8; 32] {
    use crate::semantic_intelligence::catalog::{CLR_ATTRIBUTE_SLOT, CLR_BASE_SLOT};
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    digest.update(b"clr-enrolled-type-roles-v1");
    for (enrolled, plan, slot) in [
        (base_enrolled, base, CLR_BASE_SLOT),
        (attribute_enrolled, attribute, CLR_ATTRIBUTE_SLOT),
    ] {
        digest.update([u8::from(enrolled)]);
        let revision = plan.and_then(|plan| plan.native_type_revision(slot));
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
    plan: Option<&Plan<String>>,
) -> [u8; 32] {
    let (base, attribute) = installed_slots(base_enrolled, attribute_enrolled, plan);
    installed_digest(base_enrolled, attribute_enrolled, base, attribute)
}

/// All consumers of the same native compilation and pinned knowledge plan
/// borrow these decisions. A new compilation or plan owns a new operation.
pub(crate) struct RoleDecisions<'a> {
    classes: Vec<ClassRoleDecision<'a>>,
    pub(super) attribute_plan: Option<&'a Plan<String>>,
}

impl<'a> RoleDecisions<'a> {
    pub(crate) fn new(classes: &'a [CSharpResolvedClass]) -> Self {
        Self::with_plan(classes, super::known_types::plan())
    }

    pub(crate) fn with_plan(classes: &'a [CSharpResolvedClass], plan: &'a Plan<String>) -> Self {
        Self::with_slots(classes, Some(plan), Some(plan))
    }

    fn with_slots(
        classes: &'a [CSharpResolvedClass],
        base_plan: Option<&'a Plan<String>>,
        attribute_plan: Option<&'a Plan<String>>,
    ) -> Self {
        Self {
            classes: classes
                .iter()
                .map(|class| ClassRoleDecision::new(class, base_plan, attribute_plan))
                .collect(),
            attribute_plan,
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &ClassRoleDecision<'a>> {
        self.classes.iter()
    }
}

pub(crate) struct ClassRoleDecision<'a> {
    pub(crate) native: &'a CSharpResolvedClass,
    base_plan: Option<&'a Plan<String>>,
    attribute_plan: Option<&'a Plan<String>>,
    base: OnceCell<Option<BaseRole>>,
    attributes: OnceCell<Vec<OnceCell<Option<AttributeRole>>>>,
}

impl<'a> ClassRoleDecision<'a> {
    pub(super) fn new(
        class: &'a CSharpResolvedClass,
        base_plan: Option<&'a Plan<String>>,
        attribute_plan: Option<&'a Plan<String>>,
    ) -> Self {
        Self {
            native: class,
            base_plan,
            attribute_plan,
            base: OnceCell::new(),
            attributes: OnceCell::new(),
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
