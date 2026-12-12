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
use crate::spring_meta::annotations::{
    AnnotationKind, annotation_kind_to_http_method, collect_annotations, collect_field_annotations,
    collect_method_annotations, extract_class_name, find_class_body_open, find_class_head_end,
    parse_mapping_paths, parse_request_mappings,
};
use crate::spring_meta::markers::RequestMappingMapping;

/// Extract Spring semantic edges from a single class capture.
/// Reuses the same string-scanning patterns as the existing Spring
/// annotations extractor.
pub fn extract_spring_semantic_edges(raw_class: &str, fidelity: Fidelity) -> Vec<SemanticEdge> {
    let mut edges: Vec<SemanticEdge> = Vec::new();
    let class_name = match extract_class_name(raw_class) {
        Some(n) => n,
        None => return edges,
    };

    let head_end = match find_class_head_end(raw_class) {
        Some(e) => e,
        None => return edges,
    };
    let head = &raw_class[..head_end];
    let annotations = collect_annotations(head);

    let mut is_controller = false;
    let mut is_configuration = false;
    let mut request_mappings: Vec<RequestMappingMapping> = Vec::new();
    let mut bean_methods: Vec<String> = Vec::new();
    let mut has_config_props = false;

    for anno in &annotations {
        match anno.kind {
            AnnotationKind::RestController | AnnotationKind::Controller => {
                is_controller = true;
                let submappings = parse_request_mappings(&anno.arg);
                for mapping in &submappings {
                    request_mappings.push(mapping.clone());
                }
            }
            AnnotationKind::RequestMapping => {
                let submappings = parse_request_mappings(&anno.arg);
                for mapping in &submappings {
                    request_mappings.push(mapping.clone());
                }
            }
            AnnotationKind::Configuration => {
                is_configuration = true;
            }
            AnnotationKind::Bean => {
                bean_methods.push(anno.arg.trim().to_string());
            }
            AnnotationKind::ConfigurationProperties => {
                has_config_props = true;
            }
            _ => {}
        }
    }

    let maps_endpoints = is_controller && fidelity != Fidelity::Low;
    let mut body_beans = Vec::new();
    let body = (maps_endpoints || is_configuration)
        .then(|| {
            let body = &raw_class[find_class_body_open(raw_class)?..];
            let end = crate::meta_util::find_matching_brace(body, '{')?;
            body.get(..=end)
        })
        .flatten();
    if let Some(body) = body {
        for (name, kind, arg) in collect_method_annotations(body) {
            match kind {
                AnnotationKind::Bean if is_configuration => body_beans.push(name),
                AnnotationKind::GetMapping
                | AnnotationKind::PostMapping
                | AnnotationKind::PutMapping
                | AnnotationKind::DeleteMapping
                | AnnotationKind::PatchMapping
                    if maps_endpoints =>
                {
                    let method = annotation_kind_to_http_method(kind);
                    request_mappings.extend(parse_mapping_paths(&arg).into_iter().map(|path| {
                        RequestMappingMapping {
                            method: Some(method.clone()),
                            path,
                        }
                    }));
                }
                _ => {}
            }
        }
    }

    // Controller -> EndpointMapsTo -> handler
    if maps_endpoints {
        let controller = EntityRef::new("spring", "Controller", &class_name);
        for mapping in &request_mappings {
            let endpoint_str = if let Some(ref method) = mapping.method {
                format!("{} {}", method, mapping.path)
            } else {
                mapping.path.clone()
            };
            edges.push(SemanticEdge {
                relation: SemanticRelation::EndpointMapsTo,
                subject: controller.clone(),
                object: EntityRef::new("spring", "Endpoint", &endpoint_str),
                layer: "spring",
                call_evidence: None,
            });
        }
    }

    // Controller -> Autowired -> Service
    if is_controller && fidelity == Fidelity::High {
        if let Some(body) = body {
            let controller = EntityRef::new("spring", "Controller", &class_name);
            for field in collect_field_annotations(body)
                .into_iter()
                .filter(|field| field.kind == AnnotationKind::Autowired)
            {
                edges.push(SemanticEdge {
                    relation: SemanticRelation::Autowired,
                    subject: controller.clone(),
                    object: EntityRef::new("spring", "Service", &field.type_name),
                    layer: "spring",
                    call_evidence: None,
                });
            }
        }
    }

    // Configuration -> BeanProduces
    if is_configuration {
        let config = EntityRef::new("spring", "Configuration", &class_name);
        for method in body_beans.iter().chain(&bean_methods) {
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
    if has_config_props {
        edges.push(SemanticEdge {
            relation: SemanticRelation::ConfigurationProperties,
            subject: EntityRef::new("spring", "Configuration", &class_name),
            object: EntityRef::new("spring", "Properties", &class_name),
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
