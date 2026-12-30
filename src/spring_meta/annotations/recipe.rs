//! Typed recognition and projection knowledge for native annotation roles.
use super::{AnnotationKind, native_role_allowed};
use crate::{layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation}, semantic_intelligence::JvmAnnotationTarget};
use serde::{Deserialize, Serialize};

/// The endpoint selection is independent of the annotation's spelling and
/// version. Each relation retains its existing graph endpoint contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "selector", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum JvmProjection {
    SameDeclaration {
        relation: SemanticRelation,
    },
    EnclosingType {
        relation: SemanticRelation,
        owner_role: AnnotationKind,
    },
    DeclaredFieldType {
        relation: SemanticRelation,
        owner_role: AnnotationKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        alternate_owner_role: Option<AnnotationKind>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct JvmRoleRecipe {
    pub(crate) role: AnnotationKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) projection: Option<JvmProjection>,
}

impl JvmRoleRecipe {
    /// Project an independently qualified owner and selected operand.
    pub(crate) fn edge(self, owner: &str, operand: &str) -> Option<SemanticEdge> {
        let (relation, subject, object, value) = match self.projection? {
            JvmProjection::SameDeclaration { relation: SemanticRelation::ConfigurationProperties } =>
                (SemanticRelation::ConfigurationProperties, "Configuration", "Properties", owner),
            JvmProjection::EnclosingType { relation: SemanticRelation::BeanProduces, .. } =>
                (SemanticRelation::BeanProduces, "Configuration", "Bean", operand),
            JvmProjection::DeclaredFieldType { relation: SemanticRelation::Autowired, .. } =>
                (SemanticRelation::Autowired, "Controller", "Service", operand),
            _ => return None,
        };
        Some(SemanticEdge {
            relation,
            subject: EntityRef::new("spring", subject, owner),
            object: EntityRef::new("spring", object, value),
            layer: "spring",
            call_evidence: None,
        })
    }

    pub(crate) fn projects_configuration_properties(self) -> bool {
        matches!(self.projection, Some(JvmProjection::SameDeclaration {
            relation: SemanticRelation::ConfigurationProperties,
        }))
    }

    pub(crate) fn field_owner_matches(self, role: AnnotationKind) -> bool {
        matches!(
            self.projection,
            Some(JvmProjection::DeclaredFieldType {
                relation: SemanticRelation::Autowired,
                owner_role,
                alternate_owner_role,
            }) if role == owner_role || Some(role) == alternate_owner_role
        )
    }

    pub(super) fn projects_bean(self) -> bool {
        self.bean_owner_role().is_some()
    }

    pub(crate) fn bean_owner_role(self) -> Option<AnnotationKind> {
        match self.projection {
            Some(JvmProjection::EnclosingType {
                relation: SemanticRelation::BeanProduces,
                owner_role,
            }) => Some(owner_role),
            _ => None,
        }
    }

    pub(crate) fn valid_for(self, target: JvmAnnotationTarget) -> bool {
        use JvmProjection::{DeclaredFieldType, EnclosingType, SameDeclaration};
        use SemanticRelation::{Autowired, BeanProduces, ConfigurationProperties};
        native_role_allowed(self.role, target)
            && match self.projection {
                None => true,
                Some(SameDeclaration {
                    relation: ConfigurationProperties,
                }) => {
                    target == JvmAnnotationTarget::Type
                        && self.role == AnnotationKind::ConfigurationProperties
                }
                Some(EnclosingType {
                    relation: BeanProduces,
                    owner_role: AnnotationKind::Configuration,
                }) => target == JvmAnnotationTarget::Method && self.role == AnnotationKind::Bean,
                Some(DeclaredFieldType {
                    relation: Autowired,
                    owner_role,
                    alternate_owner_role,
                }) => {
                    let controller = |role| matches!(role, AnnotationKind::Controller | AnnotationKind::RestController);
                    target == JvmAnnotationTarget::Field
                        && self.role == AnnotationKind::Autowired
                        && controller(owner_role)
                        && alternate_owner_role.is_none_or(|alternate| alternate != owner_role && controller(alternate))
                }
                _ => false,
            }
    }

    #[cfg(any(feature = "typescript", feature = "csharp"))]
    pub(crate) fn decode(claim: &str, target: JvmAnnotationTarget) -> Option<Self> {
        // Classification-only profile claims remain compatible. Projection is
        // never implied by a successful classification.
        let mut recipe = serde_json::from_str::<Self>(claim)
            .or_else(|_| {
                serde_json::from_str::<AnnotationKind>(claim).map(|role| Self {
                    role,
                    projection: None,
                })
            })
            .ok()?;
        if !recipe.valid_for(target) {
            return None;
        }
        // Both owner roles qualify independently. Canonicalize the unordered
        // pair before catalog claim reconciliation and owner selection reuse.
        if let Some(JvmProjection::DeclaredFieldType {
            relation,
            owner_role: AnnotationKind::RestController,
            alternate_owner_role: Some(AnnotationKind::Controller),
        }) = recipe.projection
        {
            recipe.projection = Some(JvmProjection::DeclaredFieldType {
                relation,
                owner_role: AnnotationKind::Controller,
                alternate_owner_role: Some(AnnotationKind::RestController),
            });
        }
        Some(recipe)
    }
}
