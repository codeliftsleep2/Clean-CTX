// src/spring_meta/semantic.rs
//
// Spring-specific semantic edge construction helpers.
//
// These follow the same scanning patterns as the existing Spring meta-layer
// extractors (annotations) but produce SemanticEdge objects instead of
// Phi marker strings.
//
// Phase 3 contract: zero duplication of existing Phi output. Semantic edges
// are a separate projection of the same framework information.

use crate::compression::Fidelity;
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};
use crate::spring_meta::annotations::{AnnotationKind, Capture};

/// Extract Spring semantic edges from a single class capture.
/// Reuses the same string-scanning patterns as the existing Spring
/// annotations extractor.
pub fn extract_spring_semantic_edges(raw_class: &str, fidelity: Fidelity) -> Vec<SemanticEdge> {
    Capture::new(raw_class).map_or_else(Vec::new, |capture| project_edges(&capture, fidelity))
}

pub(crate) fn project_edges(capture: &Capture<'_>, fidelity: Fidelity) -> Vec<SemanticEdge> {
    let mut edges: Vec<SemanticEdge> = Vec::new();
    let class_name = match capture.class_name() {
        Some(n) => n,
        None => return edges,
    };

    let class = &capture.class;
    let is_controller = matches!(
        class.mapping_kind,
        Some(AnnotationKind::RestController | AnnotationKind::Controller)
    );
    let maps_endpoints = is_controller && fidelity != Fidelity::Low;
    // Controller -> EndpointMapsTo -> handler
    if maps_endpoints {
        let controller = EntityRef::new("spring", "Controller", class_name);
        for mapping in capture.mappings(false, true) {
            let endpoint = mapping.to_string();
            edges.push(SemanticEdge {
                relation: SemanticRelation::EndpointMapsTo,
                subject: controller.clone(),
                object: EntityRef::new("spring", "Endpoint", &endpoint),
                layer: "spring",
                call_evidence: None,
            });
        }
    }

    // Controller -> Autowired -> Service
    if is_controller && fidelity == Fidelity::High {
        let controller = EntityRef::new("spring", "Controller", class_name);
        for field in &capture.fields().autowired {
            edges.push(SemanticEdge {
                relation: SemanticRelation::Autowired,
                subject: controller.clone(),
                object: EntityRef::new("spring", "Service", field.type_name),
                layer: "spring",
                call_evidence: None,
            });
        }
    }

    // Configuration -> BeanProduces
    if class.configuration {
        let config = EntityRef::new("spring", "Configuration", class_name);
        for method in capture
            .method_bean_names(true)
            .chain(class.bean_names())
        {
            edges.push(SemanticEdge {
                relation: SemanticRelation::BeanProduces,
                subject: config.clone(),
                object: EntityRef::new("spring", "Bean", method),
                layer: "spring",
                call_evidence: None,
            });
        }
    }

    // ConfigurationProperties
    if class.configuration_properties {
        edges.push(SemanticEdge {
            relation: SemanticRelation::ConfigurationProperties,
            subject: EntityRef::new("spring", "Configuration", class_name),
            object: EntityRef::new("spring", "Properties", class_name),
            layer: "spring",
            call_evidence: None,
        });
    }

    edges
}

// ── Tests ────────────────────────────────────────────────────────────

#[cfg(all(test, feature = "spring_boot"))]
#[path = "../tests/spring_meta/semantic.rs"]
mod tests;
