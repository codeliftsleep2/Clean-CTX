//! Typed recognition and projection knowledge for native annotation roles.
use super::{AnnotationKind, native_role_allowed};
use crate::{layers::meta::semantic::SemanticRelation, semantic_intelligence::JvmAnnotationTarget};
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct JvmRoleRecipe {
    pub(crate) role: AnnotationKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) projection: Option<JvmProjection>,
}

impl JvmRoleRecipe {
    pub(super) fn projects_bean(self) -> bool {
        matches!(
            self.projection,
            Some(JvmProjection::EnclosingType {
                relation: SemanticRelation::BeanProduces,
                ..
            })
        )
    }

    pub(crate) fn valid_for(self, target: JvmAnnotationTarget) -> bool {
        use JvmProjection::{EnclosingType, SameDeclaration};
        use SemanticRelation::{BeanProduces, ConfigurationProperties};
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
                _ => false,
            }
    }

    #[cfg(any(feature = "typescript", feature = "csharp"))]
    pub(crate) fn decode(claim: &str, target: JvmAnnotationTarget) -> Option<Self> {
        // Classification-only profile claims remain compatible. Projection is
        // never implied by a successful classification.
        let recipe = serde_json::from_str::<Self>(claim)
            .or_else(|_| {
                serde_json::from_str::<AnnotationKind>(claim).map(|role| Self {
                    role,
                    projection: None,
                })
            })
            .ok()?;
        recipe.valid_for(target).then_some(recipe)
    }
}
