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
use crate::spring_meta::annotations::Capture;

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
    let maps_endpoints = class.controller_role().is_some() && fidelity != Fidelity::Low;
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
    if includes_autowired(fidelity) {
        for declared_type in capture.projected_autowired_types() {
            edges.push(autowired(class_name, declared_type));
        }
    }

    // Configuration -> BeanProduces
    for method in capture.projected_beans() {
        edges.push(bean_produces(class_name, method));
    }

    if class.configuration_properties {
        edges.push(configuration_properties(class_name));
    }

    edges
}

pub(crate) fn includes_autowired(fidelity: Fidelity) -> bool {
    fidelity == Fidelity::High
}

pub(crate) fn autowired(class: &str, declared_type: &str) -> SemanticEdge {
    SemanticEdge {
        relation: SemanticRelation::Autowired,
        subject: EntityRef::new("spring", "Controller", class),
        object: EntityRef::new("spring", "Service", declared_type),
        layer: "spring",
        call_evidence: None,
    }
}

pub(crate) fn bean_produces(class: &str, method: &str) -> SemanticEdge {
    SemanticEdge {
        relation: SemanticRelation::BeanProduces,
        subject: EntityRef::new("spring", "Configuration", class),
        object: EntityRef::new("spring", "Bean", method),
        layer: "spring",
        call_evidence: None,
    }
}

pub(crate) fn configuration_properties(class: &str) -> SemanticEdge {
    SemanticEdge {
        relation: SemanticRelation::ConfigurationProperties,
        subject: EntityRef::new("spring", "Configuration", class),
        object: EntityRef::new("spring", "Properties", class),
        layer: "spring",
        call_evidence: None,
    }
}

// ── Tests ────────────────────────────────────────────────────────────

#[cfg(all(test, feature = "spring_boot"))]
#[path = "../tests/spring_meta/semantic.rs"]
mod tests;
