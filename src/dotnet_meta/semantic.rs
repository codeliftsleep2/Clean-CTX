// src/dotnet_meta/semantic.rs
//
// .NET-specific semantic edge construction helpers.
//
// These follow the same scanning patterns as the existing .NET meta-layer
// extractors (aspnet, efcore, signalr, automapper) but produce SemanticEdge
// objects instead of Phi marker strings.
//
// Phase 3 contract: zero duplication of existing Phi output. Semantic edges
// are a separate projection of the same framework information.

#[cfg(feature = "csharp")]
use crate::compression::Fidelity;

#[cfg(feature = "csharp")]
#[path = "semantic/aspnet_http.rs"]
pub(crate) mod aspnet_http;
#[cfg(feature = "csharp")]
#[path = "semantic/aspnet_http_profile.rs"]
mod aspnet_http_profile;
#[cfg(feature = "csharp")]
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};

#[cfg(feature = "csharp")]
mod known_types;
#[cfg(feature = "csharp")]
pub(crate) use known_types::known_csharp_type_identities;
#[cfg(feature = "csharp")]
use known_types::{
    ASPNET_API_CONTROLLER_ATTRIBUTE, ASPNET_CONTROLLER, ASPNET_CONTROLLER_ATTRIBUTE,
    ASPNET_CONTROLLER_BASE, ASPNET_ROUTE_ATTRIBUTE, AUTOMAPPER_PROFILE, EF_CORE_DB_CONTEXT,
    MSTEST_TEST_CLASS_ATTRIBUTE, SIGNALR_HUB,
};

#[cfg(feature = "csharp")]
pub(crate) fn project_resolved_mstest_edges(
    classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
    file: &str,
) -> Vec<SemanticEdge> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.csharp_role_entries[4] += 1);
    classes
        .iter()
        .filter(|class| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|s| s.csharp_role_class_visits[4] += 1);
            class.files.first().is_some_and(|owner| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|s| {
                    s.csharp_class_file_visits[4] += 1
                });
                owner == file
            })
        })
        .filter(|class| is_resolved_mstest_test_class(class))
        .map(|class| {
            let mut entity = EntityRef::new("dotnet", "TestClass", &class.owner);
            entity.file = Some(file.to_string());
            SemanticEdge {
                relation: SemanticRelation::Defines,
                subject: entity.clone(),
                object: entity,
                layer: "dotnet",
                call_evidence: None,
            }
        })
        .collect()
}

#[cfg(feature = "csharp")]
fn is_resolved_mstest_test_class(
    class: &crate::ir::csharp_resolution::CSharpResolvedClass,
) -> bool {
    class.attributes.iter().any(|attribute| {
        matches!(
            &attribute.resolution,
            crate::ir::csharp_resolution::CSharpResolution::Resolved { identity, .. }
                if identity.qualified_name == MSTEST_TEST_CLASS_ATTRIBUTE
                    && identity.generic_arity == 0
                    && identity.origin
                        == crate::ir::csharp_resolution::CSharpTypeIdentityOrigin::KnownExternal
        )
    })
}

#[cfg(feature = "csharp")]
pub(crate) fn is_resolved_dbcontext(
    class: &crate::ir::csharp_resolution::CSharpResolvedClass,
) -> bool {
    matches!(
        &class.ancestry,
        crate::ir::csharp_resolution::CSharpResolution::Resolved { identity, .. }
            if identity.qualified_name == EF_CORE_DB_CONTEXT
                && identity.generic_arity == 0
                && identity.origin
                    == crate::ir::csharp_resolution::CSharpTypeIdentityOrigin::KnownExternal
    )
}

#[cfg(feature = "csharp")]
pub(crate) fn project_resolved_dbcontext_edges(
    classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
    file: &str,
    fidelity: Fidelity,
) -> Vec<SemanticEdge> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.csharp_role_entries[0] += 1);
    let mut edges = Vec::new();
    for class in classes.iter().filter(|class| {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|s| s.csharp_role_class_visits[0] += 1);
        is_resolved_dbcontext(class)
            && class.files.iter().any(|owner| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|s| {
                    s.csharp_class_file_visits[0] += 1
                });
                owner == file
            })
    }) {
        let mut role = EntityRef::new("dotnet", "DbContext", &class.owner);
        role.file = Some(file.to_string());
        edges.push(SemanticEdge {
            relation: SemanticRelation::Defines,
            subject: role.clone(),
            object: role,
            layer: crate::layers::meta::semantic::SEMANTIC_ROLE_REGISTRATION_LAYER,
            call_evidence: None,
        });
        for (_, raw_class) in class.raw_parts.iter().filter(|(owner, _)| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|s| s.csharp_raw_part_visits[0] += 1);
            owner == file
        }) {
            if let Some(analysis) =
                crate::dotnet_meta::efcore::analyze_authorized_efcore(raw_class, fidelity)
            {
                edges.extend(analysis.semantic_edges.into_iter().map(|mut edge| {
                    edge.subject.file = Some(file.to_string());
                    edge.object.file = Some(file.to_string());
                    edge
                }));
            }
        }
    }
    edges
}

#[cfg(feature = "csharp")]
fn is_resolved_automapper_profile(
    class: &crate::ir::csharp_resolution::CSharpResolvedClass,
) -> bool {
    matches!(
        &class.ancestry,
        crate::ir::csharp_resolution::CSharpResolution::Resolved { identity, .. }
            if identity.qualified_name == AUTOMAPPER_PROFILE
                && identity.generic_arity == 0
                && identity.origin
                    == crate::ir::csharp_resolution::CSharpTypeIdentityOrigin::KnownExternal
    )
}

#[cfg(feature = "csharp")]
fn is_resolved_signalr_hub(class: &crate::ir::csharp_resolution::CSharpResolvedClass) -> bool {
    matches!(
        &class.ancestry,
        crate::ir::csharp_resolution::CSharpResolution::Resolved { identity, .. }
            if identity.qualified_name == SIGNALR_HUB
                && matches!(identity.generic_arity, 0 | 1)
                && identity.origin
                    == crate::ir::csharp_resolution::CSharpTypeIdentityOrigin::KnownExternal
    )
}

#[cfg(feature = "csharp")]
pub(crate) fn is_resolved_aspnet_controller(
    class: &crate::ir::csharp_resolution::CSharpResolvedClass,
) -> bool {
    matches!(
        &class.ancestry,
        crate::ir::csharp_resolution::CSharpResolution::Resolved { identity, .. }
            if matches!(
                identity.qualified_name.as_str(),
                ASPNET_CONTROLLER | ASPNET_CONTROLLER_BASE
            )
                && identity.generic_arity == 0
                && identity.origin
                    == crate::ir::csharp_resolution::CSharpTypeIdentityOrigin::KnownExternal
    ) || class.attributes.iter().any(|attribute| {
        !attribute.explicit_target
            && (resolved_attribute_is(attribute, ASPNET_API_CONTROLLER_ATTRIBUTE)
                || resolved_attribute_is(attribute, ASPNET_CONTROLLER_ATTRIBUTE))
    })
}

#[cfg(feature = "csharp")]
fn resolved_attribute_is(
    attribute: &crate::ir::csharp_resolution::CSharpResolvedAttribute,
    expected: &str,
) -> bool {
    use crate::semantic_intelligence::{csharp, select_exact};

    select_exact(csharp::external_attribute(attribute), expected).is_ok()
}

#[cfg(feature = "csharp")]
pub(crate) fn project_resolved_aspnet_edges(
    classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
    file: &str,
    source: &str,
    fidelity: Fidelity,
) -> Vec<SemanticEdge> {
    project_resolved_aspnet_edges_with_actions(
        classes,
        file,
        source,
        fidelity,
        |span, attributes| {
            aspnet_http::action_attributes(span, file, attributes)
                .any(|attribute| aspnet_http_profile::resolved_method(attribute).is_some())
        },
    )
}

#[cfg(feature = "csharp")]
pub(crate) fn project_resolved_aspnet_edges_with_actions(
    classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
    file: &str,
    source: &str,
    fidelity: Fidelity,
    mut is_action: impl FnMut(
        crate::ir::csharp_resolution::CSharpSourceSpan,
        &[crate::ir::csharp_resolution::CSharpResolvedAttribute],
    ) -> bool,
) -> Vec<SemanticEdge> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.csharp_role_entries[3] += 1);
    let mut edges = Vec::new();
    for class in classes.iter().filter(|class| {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|s| s.csharp_role_class_visits[3] += 1);
        is_resolved_aspnet_controller(class)
            && class.files.iter().any(|owner| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|s| {
                    s.csharp_class_file_visits[3] += 1
                });
                owner == file
            })
    }) {
        let Some(symbol_owner) = class.files.first() else {
            continue;
        };
        // A partial class is one resolved source symbol even though payload
        // facts remain attributed to their physical parts. Register its role
        // once under the deterministic first composed owner.
        if symbol_owner == file {
            let mut role = EntityRef::new("dotnet", "Controller", &class.owner);
            role.file = Some(file.to_string());
            edges.push(SemanticEdge {
                relation: SemanticRelation::Defines,
                subject: role.clone(),
                object: role,
                layer: crate::layers::meta::semantic::SEMANTIC_ROLE_REGISTRATION_LAYER,
                call_evidence: None,
            });
        }
        let mut controller = EntityRef::new("dotnet", "Controller", &class.owner);
        controller.file = Some(symbol_owner.clone());
        for attribute in class.attributes.iter().filter(|attribute| {
            attribute.file == file
                && !attribute.explicit_target
                && resolved_attribute_is(attribute, ASPNET_ROUTE_ATTRIBUTE)
        }) {
            let Some((route, _)) = aspnet_http::positional_literal(attribute, file, source) else {
                continue;
            };
            let mut target = EntityRef::new("dotnet", "Route", route);
            target.file = Some(file.to_string());
            edges.push(SemanticEdge {
                relation: SemanticRelation::HasRoute,
                subject: controller.clone(),
                object: target,
                layer: "dotnet",
                call_evidence: None,
            });
        }
        if fidelity != Fidelity::Low {
            for method in class.methods.iter().filter(|method| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|s| {
                    s.csharp_aspnet_method_visits += 1
                });
                method.file == file
            }) {
                if !is_action(method.span, &method.attributes) {
                    continue;
                }
                let mut target = EntityRef::new("dotnet", "Action", &method.name);
                target.file = Some(file.to_string());
                edges.push(SemanticEdge {
                    relation: SemanticRelation::ControllerAction,
                    subject: controller.clone(),
                    object: target,
                    layer: "dotnet",
                    call_evidence: None,
                });
            }
        }
    }
    edges
}

#[cfg(feature = "csharp")]
pub(crate) fn project_resolved_automapper_edges(
    classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
    file: &str,
) -> Vec<SemanticEdge> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.csharp_role_entries[1] += 1);
    let mut edges = Vec::new();
    for class in classes.iter().filter(|class| {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|s| s.csharp_role_class_visits[1] += 1);
        is_resolved_automapper_profile(class)
            && class.files.iter().any(|owner| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|s| {
                    s.csharp_class_file_visits[1] += 1
                });
                owner == file
            })
    }) {
        let mut profile = EntityRef::new("dotnet", "MapperProfile", &class.owner);
        profile.file = Some(file.to_string());
        for (_, raw_class) in class.raw_parts.iter().filter(|(owner, _)| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|s| s.csharp_raw_part_visits[1] += 1);
            owner == file
        }) {
            for (source, destination) in extract_create_map_mappings(raw_class) {
                let mut source_entity = EntityRef::new("dotnet", "Entity", source);
                source_entity.file = Some(file.to_string());
                edges.push(SemanticEdge {
                    relation: SemanticRelation::MapsFrom,
                    subject: profile.clone(),
                    object: source_entity,
                    layer: "dotnet",
                    call_evidence: None,
                });
                let mut destination_entity = EntityRef::new("dotnet", "Entity", destination);
                destination_entity.file = Some(file.to_string());
                edges.push(SemanticEdge {
                    relation: SemanticRelation::MapsTo,
                    subject: profile.clone(),
                    object: destination_entity,
                    layer: "dotnet",
                    call_evidence: None,
                });
            }
        }
    }
    edges
}

#[cfg(feature = "csharp")]
pub(crate) fn project_resolved_signalr_edges(
    classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
    file: &str,
    fidelity: Fidelity,
) -> Vec<SemanticEdge> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.csharp_role_entries[2] += 1);
    if fidelity == Fidelity::Low {
        return Vec::new();
    }
    let mut edges = Vec::new();
    for class in classes.iter().filter(|class| {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|s| s.csharp_role_class_visits[2] += 1);
        is_resolved_signalr_hub(class)
            && class.files.iter().any(|f| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|s| {
                    s.csharp_class_file_visits[2] += 1
                });
                f == file
            })
    }) {
        let mut hub = EntityRef::new("dotnet", "Hub", &class.owner);
        hub.file = Some(file.to_string());
        let mut projected_methods = std::collections::BTreeSet::new();
        for (_, raw_class) in class.raw_parts.iter().filter(|(owner, _)| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|s| s.csharp_raw_part_visits[2] += 1);
            owner == file
        }) {
            for method_name in extract_hub_methods(raw_class) {
                if !projected_methods.insert(method_name.clone()) {
                    continue;
                }
                let mut method = EntityRef::new("dotnet", "HubMethod", method_name);
                method.file = Some(file.to_string());
                edges.push(SemanticEdge {
                    relation: SemanticRelation::HubMethodTargets,
                    subject: hub.clone(),
                    object: method,
                    layer: "dotnet",
                    call_evidence: None,
                });
            }
        }
    }
    edges
}

#[cfg(feature = "csharp")]
pub(crate) fn project_resolved_signalr_execution_contexts(
    classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
    file: &str,
) -> Vec<crate::ir::opcodes::CoreOp> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.csharp_role_entries[5] += 1);
    classes
        .iter()
        .filter(|class| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|s| s.csharp_role_class_visits[5] += 1);
            is_resolved_signalr_hub(class)
        })
        .flat_map(|class| &class.method_ids)
        .filter(|(owner, _)| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|s| s.csharp_method_owner_visits += 1);
            owner == file
        })
        .flat_map(|(_, methods)| methods)
        .map(|method| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|s| s.csharp_context_method_visits += 1);
            crate::ir::opcodes::CoreOp::ExecutionContext(
                method.clone(),
                crate::ir::opcodes::ExecutionContextKind::Realtime,
            )
        })
        .collect()
}

#[cfg(feature = "dotnet")]
pub(crate) fn has_resolved_dotnet_role(
    classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
) -> bool {
    classes.iter().any(|class| {
        is_resolved_dbcontext(class)
            || is_resolved_automapper_profile(class)
            || is_resolved_signalr_hub(class)
            || is_resolved_aspnet_controller(class)
            || is_resolved_mstest_test_class(class)
    })
}

/// Register EF Core DbContext roles from the shared resolved class authority.
/// Relationship payload remains independently gated and may be empty.
#[cfg(feature = "dotnet")]
pub(crate) fn resolved_dbcontext_role_registrations(
    classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
) -> Vec<SemanticEdge> {
    classes
        .iter()
        .filter(|class| is_resolved_dbcontext(class))
        .map(|class| {
            let role = EntityRef::new("dotnet", "DbContext", &class.owner);
            SemanticEdge {
                relation: SemanticRelation::Defines,
                subject: role.clone(),
                object: role,
                layer: crate::layers::meta::semantic::SEMANTIC_ROLE_REGISTRATION_LAYER,
                call_evidence: None,
            }
        })
        .collect()
}

#[cfg(feature = "dotnet")]
pub(crate) fn resolved_dbcontext_role_names(
    classes: &[crate::ir::csharp_resolution::CSharpResolvedClass],
) -> std::collections::HashSet<&str> {
    classes
        .iter()
        .filter(|class| is_resolved_dbcontext(class))
        .map(|class| class.owner.as_str())
        .collect()
}

// ── Private Helpers (mirroring existing .NET extractor patterns) ──────────

/// Extract source/destination type pairs from CreateMap<TSource, TDest>() calls.
#[cfg(feature = "csharp")]
fn extract_create_map_mappings(class_source: &str) -> Vec<(String, String)> {
    let mut mappings = Vec::new();
    let mut search_start = 0;
    while let Some(pos) = class_source[search_start..].find("CreateMap<") {
        let actual_pos = search_start + pos;
        let rest = &class_source[actual_pos + "CreateMap<".len()..];
        if let Some(generic_end) = rest.find('>') {
            let types = rest[..generic_end].trim().to_string();
            if let Some(comma_pos) = types.find(',') {
                let source = types[..comma_pos].trim().to_string();
                let dest = types[comma_pos + 1..].trim().to_string();
                mappings.push((source, dest));
            }
        }
        search_start = actual_pos + 1;
    }
    mappings
}

/// Extract class name from a .NET class declaration.
/// Follows the same pattern as the existing private extract_class_name()
/// functions in aspnet.rs, efcore.rs, etc.
pub fn extract_class_name_from_class(source: &str) -> Option<String> {
    let patterns = [
        "public class ",
        "internal class ",
        "private class ",
        "protected class ",
        "class ",
    ];
    for pattern in &patterns {
        if let Some(pos) = source.find(pattern) {
            let start = pos + pattern.len();
            let rest = &source[start..];
            let end = rest
                .find(|c: char| c == ':' || c == '<' || c.is_whitespace() || c == '{')
                .unwrap_or(rest.len());
            let name = rest[..end].trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

/// Extract hub method names from a SignalR Hub class.
#[cfg(feature = "csharp")]
fn extract_hub_methods(class_source: &str) -> Vec<String> {
    let mut methods = Vec::new();
    let mut search_start = 0;
    while let Some(pos) = class_source[search_start..].find("public ") {
        let actual_pos = search_start + pos;
        let rest = &class_source[actual_pos + "public ".len()..];
        if let Some(paren_pos) = rest.find('(') {
            let signature = &rest[..paren_pos];
            let method_name = signature
                .split_whitespace()
                .last()
                .unwrap_or("")
                .to_string();
            if !method_name.starts_with("On")
                && !method_name.starts_with("Dispose")
                && !method_name.is_empty()
            {
                methods.push(method_name);
            }
        }
        search_start = actual_pos + 1;
    }
    methods
}

#[cfg(all(test, feature = "dotnet"))]
#[path = "../tests/dotnet_meta/semantic.rs"]
mod tests;

#[cfg(all(test, feature = "dotnet", feature = "csharp"))]
#[path = "../tests/dotnet_meta/ef_resolution_r6.rs"]
mod tests_r6;

#[cfg(all(test, feature = "dotnet", feature = "csharp"))]
#[path = "../tests/dotnet_meta/automapper_resolution_r7.rs"]
mod tests_r7;

#[cfg(all(test, feature = "dotnet", feature = "csharp"))]
#[path = "../tests/dotnet_meta/signalr_resolution_r8.rs"]
mod tests_r8;

#[cfg(all(test, feature = "dotnet", feature = "csharp"))]
#[path = "../tests/dotnet_meta/aspnet_resolution_r9.rs"]
mod tests_r9;

#[cfg(all(test, feature = "dotnet", feature = "csharp"))]
#[path = "../tests/dotnet_meta/mstest_attribute_resolution_r10.rs"]
mod tests_r10;

#[cfg(all(test, feature = "dotnet", feature = "csharp"))]
#[path = "../tests/dotnet_meta/aspnet_attribute_resolution_r11.rs"]
mod tests_r11;

#[cfg(all(test, feature = "dotnet", feature = "csharp"))]
#[path = "../tests/dotnet_meta/csharp_convergence_r12.rs"]
mod tests_r12;

#[cfg(all(test, feature = "csharp"))]
#[path = "../tests/dotnet_meta/csharp_compilation_identity.rs"]
mod tests_compilation_identity;

#[cfg(all(test, feature = "csharp"))]
#[path = "../tests/dotnet_meta/csharp_compilation_identity_preservation.rs"]
mod tests_compilation_identity_preservation;
