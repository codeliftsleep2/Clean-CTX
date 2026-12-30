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
#[path = "semantic/aspnet_http_profile.rs"]
pub(super) mod aspnet_http_profile;
#[cfg(feature = "csharp")]
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};

#[cfg(feature = "csharp")]
pub(super) mod known_types;
#[cfg(feature = "csharp")]
pub(crate) use known_types::{known_csharp_type_identities, native_role_digest};
#[cfg(feature = "csharp")]
use known_types::BaseRole;

#[cfg(feature = "csharp")]
mod role_decisions;
#[cfg(feature = "csharp")]
pub(super) mod property_relationships;
#[cfg(feature = "csharp")]
mod written_invocations;
#[cfg(feature = "csharp")]
pub(crate) use written_invocations::trace_written_mapping_operands;
#[cfg(feature = "csharp")]
pub(crate) use role_decisions::{RoleDecisions, embedded_property_demand};
#[cfg(all(feature = "csharp", feature = "angular"))]
pub(crate) use role_decisions::{InstalledClrRolePlan, installed_clr_digest};
#[cfg(all(test, feature = "csharp"))]
use role_decisions::ClassRoleDecision;

#[cfg(feature = "csharp")]
pub(crate) fn project_resolved_mstest_edges(
    classes: &RoleDecisions<'_>,
    file: &str,
) -> Vec<SemanticEdge> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.csharp_role_entries[4] += 1);
    classes
        .iter()
        .filter(|class| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|s| s.csharp_role_class_visits[4] += 1);
            class.native.files.first().is_some_and(|owner| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|s| {
                    s.csharp_class_file_visits[4] += 1
                });
                owner == file
            })
        })
        .filter(|class| class.is_test_class())
        .map(|class| {
            let mut entity = EntityRef::new("dotnet", "TestClass", &class.native.owner);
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

#[cfg(all(test, feature = "csharp"))]
pub(crate) fn is_resolved_dbcontext(
    class: &crate::ir::csharp_resolution::CSharpResolvedClass,
) -> bool {
    ClassRoleDecision::new(class, Some(known_types::plan()), Some(known_types::plan()), None).base() == Some(BaseRole::DbContext)
}

#[cfg(feature = "csharp")]
pub(crate) fn project_resolved_dbcontext_edges(
    classes: &RoleDecisions<'_>,
    file: &str,
) -> Vec<SemanticEdge> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.csharp_role_entries[0] += 1);
    let mut edges = Vec::new();
    for class in classes.iter().filter(|class| {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|s| s.csharp_role_class_visits[0] += 1);
        class.base() == Some(BaseRole::DbContext)
            && class.native.files.iter().any(|owner| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|s| {
                    s.csharp_class_file_visits[0] += 1
                });
                owner == file
            })
    }) {
        edges.push(dbcontext_role(&class.native.owner, Some(file)));
        let entity_start = edges.len();
        for part in class.native.raw_parts.iter().filter(|part| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|s| s.csharp_raw_part_visits[0] += 1);
            part.file == file
        }) {
            edges.extend(
                crate::dotnet_meta::efcore::authorized_entity_edges(&class.native.owner, file, &part.source),
            );
        }
        if tracing::enabled!(target: "clean_ctx::semantic_ef", tracing::Level::TRACE)
            && classes.entity_property_plan.is_some()
        {
            property_relationships::trace_parity(classes, class, file, &edges[entity_start..]);
        }
    }
    edges
}

#[cfg(all(test, feature = "csharp"))]
fn is_resolved_automapper_profile(class: &crate::ir::csharp_resolution::CSharpResolvedClass) -> bool {
    ClassRoleDecision::new(class, Some(known_types::plan()), Some(known_types::plan()), None).base() == Some(BaseRole::MappingProfile)
}

#[cfg(all(test, feature = "csharp"))]
fn is_resolved_signalr_hub(class: &crate::ir::csharp_resolution::CSharpResolvedClass) -> bool {
    ClassRoleDecision::new(class, Some(known_types::plan()), Some(known_types::plan()), None).base() == Some(BaseRole::Hub)
}

#[cfg(all(test, feature = "csharp"))]
pub(crate) fn is_resolved_aspnet_controller(class: &crate::ir::csharp_resolution::CSharpResolvedClass) -> bool {
    ClassRoleDecision::new(class, Some(known_types::plan()), Some(known_types::plan()), None).is_controller()
}

#[cfg(feature = "csharp")]
pub(crate) fn project_resolved_aspnet_edges(
    classes: &RoleDecisions<'_>,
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
    classes: &RoleDecisions<'_>,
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
        class.is_controller()
            && class.native.files.iter().any(|owner| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|s| {
                    s.csharp_class_file_visits[3] += 1
                });
                owner == file
            })
    }) {
        let Some(symbol_owner) = class.native.files.first() else {
            continue;
        };
        // A partial class is one resolved source symbol even though payload
        // facts remain attributed to their physical parts. Register its role
        // once under the deterministic first composed owner.
        if symbol_owner == file {
            let mut role = EntityRef::new("dotnet", "Controller", &class.native.owner);
            role.file = Some(file.to_string());
            edges.push(SemanticEdge {
                relation: SemanticRelation::Defines,
                subject: role.clone(),
                object: role,
                layer: crate::layers::meta::semantic::SEMANTIC_ROLE_REGISTRATION_LAYER,
                call_evidence: None,
            });
        }
        let mut controller = EntityRef::new("dotnet", "Controller", &class.native.owner);
        controller.file = Some(symbol_owner.clone());
        for attribute in class.route_attributes(Some(file)) {
            let Some((route, _)) =
                crate::semantic_intelligence::csharp::attribute_positional_string(attribute, file, source)
            else {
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
            for method in class.native.methods.iter().filter(|method| {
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
    classes: &RoleDecisions<'_>,
    file: &str,
) -> Vec<SemanticEdge> {
    project_resolved_automapper_edges_with_mappings(classes, file, &mut super::automapper::WrittenMappings::default())
}

#[cfg(feature = "csharp")]
pub(super) fn project_resolved_automapper_edges_with_mappings<'a>(
    classes: &RoleDecisions<'a>,
    file: &str,
    mappings: &mut super::automapper::WrittenMappings<'a>,
) -> Vec<SemanticEdge> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.csharp_role_entries[1] += 1);
    let mut edges = Vec::new();
    for class in classes.iter().filter(|class| {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|s| s.csharp_role_class_visits[1] += 1);
        class.base() == Some(BaseRole::MappingProfile)
            && class.native.files.iter().any(|owner| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|s| {
                    s.csharp_class_file_visits[1] += 1
                });
                owner == file
            })
    }) {
        let mut profile = EntityRef::new("dotnet", "MapperProfile", &class.native.owner);
        profile.file = Some(file.to_string());
        for part in class.native.raw_parts.iter().filter(|part| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|s| s.csharp_raw_part_visits[1] += 1);
            part.file == file
        }) {
            for &(source, destination) in super::automapper::select_written_mappings(&part.source, mappings) {
                edges.push(written_invocations::mapping_edge(
                    profile.clone(), SemanticRelation::MapsFrom, source, file,
                ));
                edges.push(written_invocations::mapping_edge(
                    profile.clone(), SemanticRelation::MapsTo, destination, file,
                ));
            }
        }
    }
    edges
}

#[cfg(feature = "csharp")]
pub(crate) fn project_resolved_signalr_edges(
    classes: &RoleDecisions<'_>,
    file: &str,
    fidelity: Fidelity,
) -> Vec<SemanticEdge> {
    project_resolved_signalr_edges_with_signatures(classes, file, fidelity, &mut super::signalr::WrittenSignatures::default())
}

#[cfg(feature = "csharp")]
pub(super) fn project_resolved_signalr_edges_with_signatures<'a>(
    classes: &RoleDecisions<'a>,
    file: &str,
    fidelity: Fidelity,
    signatures: &mut super::signalr::WrittenSignatures<'a>,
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
        class.base() == Some(BaseRole::Hub)
            && class.native.files.iter().any(|f| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|s| {
                    s.csharp_class_file_visits[2] += 1
                });
                f == file
            })
    }) {
        let mut hub = EntityRef::new("dotnet", "Hub", &class.native.owner);
        hub.file = Some(file.to_string());
        let mut projected_methods = std::collections::BTreeSet::new();
        for part in class.native.raw_parts.iter().filter(|part| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|s| s.csharp_raw_part_visits[2] += 1);
            part.file == file
        }) {
            for method_name in signatures.edge_methods(&part.source) {
                if !projected_methods.insert(method_name) {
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
    classes: &RoleDecisions<'_>,
    file: &str,
) -> Vec<crate::ir::opcodes::CoreOp> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|s| s.csharp_role_entries[5] += 1);
    classes
        .iter()
        .filter(|class| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|s| s.csharp_role_class_visits[5] += 1);
            class.base() == Some(BaseRole::Hub)
        })
        .flat_map(|class| &class.native.method_ids)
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
    classes: &RoleDecisions<'_>,
) -> bool {
    classes.iter().any(|class| class.has_role())
}

/// Register EF Core DbContext roles from the shared resolved class authority.
/// Relationship payload remains independently gated and may be empty.
#[cfg(feature = "dotnet")]
pub(super) fn resolved_dbcontext_roles<'a>(
    classes: &RoleDecisions<'a>,
    file: &str,
) -> (DbContextSites<'a>, Vec<SemanticEdge>) {
    use std::collections::hash_map::Entry;
    let mut sites = DbContextSites::new();
    let mut roles = Vec::new();
    for class in classes.iter() {
        let owner = (class.base() == Some(BaseRole::DbContext))
            .then_some(class.native.owner.as_str());
        if let Some(owner) = owner {
            roles.push(dbcontext_role(owner, None));
        }
        for part in &class.native.raw_parts {
            if part.file != file {
                continue;
            }
            match sites.entry(part.span) {
                Entry::Vacant(entry) => {
                    entry.insert(owner);
                }
                Entry::Occupied(mut entry) => {
                    entry.insert(None);
                }
            }
        }
    }
    (sites, roles)
}

#[cfg(feature = "dotnet")]
pub(super) type DbContextSites<'a> =
    std::collections::HashMap<crate::ir::csharp_resolution::CSharpSourceSpan, Option<&'a str>>;

#[cfg(feature = "csharp")]
fn dbcontext_role(owner: &str, file: Option<&str>) -> SemanticEdge {
    let mut role = EntityRef::new("dotnet", "DbContext", owner);
    role.file = file.map(str::to_owned);
    SemanticEdge {
        relation: SemanticRelation::Defines,
        subject: role.clone(),
        object: role,
        layer: crate::layers::meta::semantic::SEMANTIC_ROLE_REGISTRATION_LAYER,
        call_evidence: None,
    }
}

// ── Private Helpers (mirroring existing .NET extractor patterns) ──────────

/// Extract a class name using the written compatibility grammar.
pub fn extract_class_name_from_class(source: &str) -> Option<String> {
    super::written_operands::class_name(source).map(str::to_owned)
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

#[cfg(feature = "dotnet")]
pub(crate) fn trace_direct_base(base: crate::ir::csharp_resolution::DirectBaseObservation<'_>) {
    tracing::trace!(target: "clean_ctx::semantic_clr_bases",
        owner = ?base.owner.key, file = %base.owner.file, owner_span = ?base.owner.span,
        span = ?base.occurrence, resolution = ?base.resolution,
        "Observed direct C# base operand");
}
