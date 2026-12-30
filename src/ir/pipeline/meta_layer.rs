//! Framework meta-layer orchestration pass.
//!
//! This module owns only the existing capture projection, marker dispatch,
//! semantic-edge collection, and file-provenance attachment concern.

use std::path::Path;

use super::{IRPass, PassContext, PassError};
use crate::ir::opcodes::CoreOp;

/// Pass 3: framework-specific meta-layer processing.
pub struct MetaLayerPass;

impl MetaLayerPass {
    pub fn new() -> Self {
        Self
    }
}

impl Default for MetaLayerPass {
    fn default() -> Self {
        Self::new()
    }
}

impl IRPass for MetaLayerPass {
    fn name(&self) -> &str {
        "meta_layer"
    }

    fn run(&self, state: &mut PassContext) -> Result<(), PassError> {
        #[cfg(feature = "spring_boot")]
        let mut spring_class_offsets = Vec::new();
        #[cfg(feature = "spring_boot")]
        let class_entries = class_entries(state, &mut spring_class_offsets);
        #[cfg(not(feature = "spring_boot"))]
        let class_entries = class_entries(state);
        let class_captures: Vec<String> =
            class_entries.iter().map(|(_, text)| text.clone()).collect();
        #[cfg(feature = "dotnet")]
        let csharp_class_sites: Vec<_> = if state.query_string == crate::queries::CS_QUERY {
            declaration_captures(state)
                .map(|capture| {
                    (capture.name == "class.root").then_some(
                        crate::ir::csharp_resolution::CSharpSourceSpan {
                            start_byte: capture.start_byte,
                            end_byte: capture.end_byte,
                        },
                    )
                })
                .collect()
        } else {
            Vec::new()
        };
        let file_provenance = state
            .canonical_path
            .clone()
            .unwrap_or_else(|| state.file_id.clone());
        let path = Path::new(&file_provenance);
        let registry = crate::layers::LayerRegistry::global();
        let lexical_regions = crate::meta_util::LexicalRegions::new(&state.source);
        let structured_declarations: Vec<(String, String)> = state
            .captures
            .iter()
            .filter(|capture| {
                matches!(
                    capture.name.as_str(),
                    "class.root" | "interface.root" | "struct.root" | "enum.root" | "record.root"
                )
            })
            .map(|capture| (capture.name.clone(), capture.text.clone()))
            .collect();
        #[cfg(not(feature = "dotnet"))]
        let structured_class_bases = if state.query_string == crate::queries::CS_QUERY {
            structured_csharp_class_bases(&state.captures)
        } else {
            Vec::new()
        };
        #[cfg(all(feature = "dotnet", feature = "angular"))]
        let installed_clr = state.installed_framework_roles.clr.as_ref()
            .filter(|roles| state.query_string == crate::queries::CS_QUERY && roles.scope.admits(&file_provenance));
        #[cfg(all(feature = "dotnet", feature = "angular"))]
        let pinned_clr = installed_clr.map(|roles| roles.pin());
        #[cfg(all(feature = "csharp", feature = "dotnet"))]
        let csharp_resolved_classes = if state.query_string == crate::queries::CS_QUERY {
            let unit = crate::ir::csharp_resolution::collect_compilation_unit(
                &state.captures,
                &file_provenance,
                &state.instructions,
                &state.csharp_declarations,
            );
            use crate::ir::csharp_resolution::PropertyDemand;
            let mut entity_demand = PropertyDemand::None;
            if tracing::enabled!(target: "clean_ctx::semantic_ef", tracing::Level::TRACE) {
                entity_demand = crate::dotnet_meta::semantic::embedded_property_demand();
                #[cfg(feature = "angular")]
                if let Some(plan) = &pinned_clr {
                    entity_demand = plan.property_demand();
                }
            }
            let demand = entity_demand.with_attribute_demand(
                crate::dotnet_meta::serialization::property_observation_demand(state.fidelity),
            );
            let observe_base = tracing::enabled!(target: "clean_ctx::semantic_clr_bases", tracing::Level::TRACE)
                .then_some(crate::dotnet_meta::semantic::trace_direct_base);
            let classes = crate::ir::csharp_resolution::resolve_compilation_class_ancestry(
                &unit,
                crate::dotnet_meta::semantic::known_csharp_type_identities(),
                demand,
                observe_base,
            );
            state.csharp_declarations.compilation_unit = Some(unit);
            classes
        } else {
            Vec::new()
        };
        #[cfg(feature = "dotnet")]
        let structured_class_bases: Vec<_> = state.csharp_declarations.compilation_unit.as_ref()
            .filter(|_| state.query_string == crate::queries::CS_QUERY)
            .into_iter()
            .flat_map(|unit| unit.written_class_bases())
            .map(|(owner, written)| crate::layers::meta::StructuredClassBase {
                owner: owner.to_owned(),
                written: written.to_owned(),
            })
            .collect();
        let invocation_set = crate::ir::invocation_evidence::InvocationEvidenceSet::new(
            file_provenance.clone(),
            &state.source,
            state.invocation_occurrences.clone(),
        );
        let invocation_view = invocation_set
            .view(&file_provenance, &state.source)
            .expect("compilation-local evidence matches its source");
        #[cfg(feature = "dotnet")]
        let clr_source_revisions = (state.query_string == crate::queries::CS_QUERY
            && (tracing::enabled!(target: "clean_ctx::semantic_ef", tracing::Level::TRACE)
                || tracing::enabled!(target: "clean_ctx::semantic_mapping", tracing::Level::TRACE)))
            .then(|| std::collections::HashMap::from([(file_provenance.as_str(), invocation_view.source_hash())]));
        #[cfg(all(feature = "dotnet", not(feature = "angular")))]
        let csharp_roles = crate::dotnet_meta::semantic::RoleDecisions::new(&csharp_resolved_classes);
        #[cfg(all(feature = "dotnet", feature = "angular"))]
        let csharp_roles = if let (Some(installed), Some(pinned)) = (installed_clr, &pinned_clr) {
            let (roles, digest) = pinned.decisions(&csharp_resolved_classes);
            state.installed_framework_roles.clr_digest = Some(digest);
            state.installed_framework_roles.clr_dependencies = installed.dependencies.clone();
            roles
        } else {
            crate::dotnet_meta::semantic::RoleDecisions::new(&csharp_resolved_classes)
        };
        #[cfg(feature = "dotnet")]
        let csharp_roles = csharp_roles.with_source_revisions(clr_source_revisions.as_ref());
        let mut context = crate::layers::meta::MetaLayerContext::new(
            &state.source,
            path,
            &class_captures,
            &class_entries,
            state.fidelity,
            state.config.as_ref(),
            &lexical_regions,
        );
        #[cfg(feature = "spring_boot")]
        let spring_field_parity = state.spring_capture.as_ref().and_then(|(applicable, syntax)| {
            (*applicable && state.fidelity != crate::compression::Fidelity::Low
                && tracing::enabled!(target: "clean_ctx::semantic_spring_fields", tracing::Level::TRACE))
                .then(|| crate::spring_meta::annotations::FieldParity::new(
                    &file_provenance, &state.source, &syntax.fields, declaration_captures(state),
                ))
        });
        // Some(empty) is authoritative: never reparse a production source.
        context.invocation_evidence = Some(&invocation_view);
        #[cfg(feature = "spring_boot")]
        {
            context.spring_field_parity = spring_field_parity.as_ref();
            context.spring_class_offsets = Some(&spring_class_offsets);
            context.spring_applicable = state.spring_capture.as_ref().map(|(applicable, _)| *applicable);
        }
        #[cfg(feature = "angular")]
        {
            context.typescript_tree = state.typescript_tree.as_ref();
            context.installed_angular_roles = state.installed_framework_roles.angular.as_ref();
            context.written_shape_witnesses_current = state.installed_framework_roles.written_shape_witnesses_current;
        }
        #[cfg(feature = "typescript")]
        {
            context.typescript_authority = state.typescript_authority.as_ref();
        }
        #[cfg(feature = "typescript")]
        if state.query_string == crate::queries::TS_QUERY {
            context.angular_initializers = Some(&state.angular_initializers);
            context.ngrx_class_actions = Some(&state.ngrx_class_actions);
            context.ngrx_selector_declarations = Some(&state.ngrx_selector_declarations);
            context.ngrx_legacy_transitions = Some(&state.ngrx_legacy_transitions);
            context.ngrx_legacy_discriminants = Some(&state.ngrx_legacy_discriminants);
            context.ngrx_constructor_dispatches = Some(&state.ngrx_constructor_dispatches);
            context.ngrx_service_dispatches = Some(&state.ngrx_service_dispatches);
        }
        if state.query_string == crate::queries::CS_QUERY {
            context.structured_declarations = Some(&structured_declarations);
            context.structured_class_bases = Some(&structured_class_bases);
            #[cfg(feature = "dotnet")]
            {
                context.csharp_roles = Some(&csharp_roles);
                context.csharp_class_sites = Some(&csharp_class_sites);
            }
        }

        #[cfg(all(feature = "csharp", feature = "dotnet"))]
        if state.query_string == crate::queries::CS_QUERY {
            #[cfg(feature = "angular")]
            if crate::semantic_intelligence::catalog::shadow::http::capture_requested(Path::new(
                &file_provenance,
            )) {
                state.http_facts.endpoints = crate::dotnet_meta::semantic::aspnet_http::project(
                    &csharp_roles,
                    &file_provenance,
                    invocation_view.source_hash(),
                    &state.source,
                )
                .into_iter()
                .map(crate::dotnet_meta::semantic::aspnet_http::EndpointFact::into_owned)
                .collect();
            }
            state.instructions.extend(
                crate::dotnet_meta::semantic::project_resolved_signalr_execution_contexts(
                    &csharp_roles,
                    &file_provenance,
                ),
            );
        }

        let (
            meta_results,
            mut semantic_edges,
            semantic_dependencies,
            resolver_registrations,
            resolver_registration_scope,
            http_requests,
        ) = registry.evaluate_owned_meta_layers_context(&context);
        append_marker_aliases(state, &meta_results);
        for edge in &mut semantic_edges {
            if edge.subject.file.is_none() {
                edge.subject.file = Some(file_provenance.clone());
            }
            if edge.object.file.is_none() {
                edge.object.file = Some(file_provenance.clone());
            }
        }
        state.resolver_registrations = resolver_registrations;
        state.resolver_registration_scope = resolver_registration_scope;
        state.semantic_edges.extend(semantic_edges);
        #[cfg(all(feature = "angular", feature = "csharp"))]
        {
            state.http_facts.requests.extend(http_requests);
        }
        #[cfg(not(all(feature = "angular", feature = "csharp")))]
        let () = http_requests;
        state.semantic_dependencies.extend(semantic_dependencies);
        #[cfg(feature = "angular")]
        if let Some(roles) = state.installed_framework_roles.angular.as_ref()
            && roles.scope.admits(&file_provenance)
        {
            state
                .semantic_dependencies
                .extend(roles.dependencies.iter().chain(&roles.member_dependencies)
                    .chain(roles.routes.iter().flat_map(|guards| &guards.dependencies))
                    .chain(roles.written_shapes.iter().flat_map(|forms| &forms.dependencies)).cloned());
        }
        Ok(())
    }
}

#[cfg(not(feature = "dotnet"))]
fn structured_csharp_class_bases(
    captures: &[crate::compression::capture_pipeline::CapEntry],
) -> Vec<crate::layers::meta::StructuredClassBase> {
    const TYPE_ROOTS: [&str; 5] = [
        "class.root",
        "interface.root",
        "struct.root",
        "enum.root",
        "record.root",
    ];
    captures
        .iter()
        .filter(|capture| capture.name == "class.root")
        .filter_map(|owner| {
            let first_base = captures
                .iter()
                .filter(|candidate| {
                    candidate.name == "csharp.base_type"
                        && captures
                            .iter()
                            .filter(|possible_owner| {
                                TYPE_ROOTS.contains(&possible_owner.name.as_str())
                                    && possible_owner.start_byte <= candidate.start_byte
                                    && candidate.end_byte <= possible_owner.end_byte
                            })
                            .min_by_key(|possible_owner| {
                                possible_owner.end_byte - possible_owner.start_byte
                            })
                            .is_some_and(|nearest| {
                                nearest.start_byte == owner.start_byte
                                    && nearest.end_byte == owner.end_byte
                            })
                })
                .min_by_key(|candidate| candidate.start_byte)?;
            let written = first_base.raw_text.trim();
            (!owner.text.is_empty() && !written.is_empty()).then(|| {
                crate::layers::meta::StructuredClassBase {
                    owner: owner.text.clone(),
                    written: written.to_string(),
                }
            })
        })
        .collect()
}

fn class_entries(
    state: &PassContext,
    #[cfg(feature = "spring_boot")] spring_class_offsets: &mut Vec<usize>,
) -> Vec<(String, String)> {
    declaration_captures(state)
        .map(|capture| {
            let text = crate::meta_util::class_source_from_capture(&state.source, capture);
            #[cfg(feature = "spring_boot")]
            if state.query_string == crate::queries::JAVA_QUERY {
                // class_source_from_capture returns an exact slice of state.source.
                spring_class_offsets.push(text.as_ptr() as usize - state.source.as_ptr() as usize);
            }
            (capture.name.clone(), text.to_owned())
        })
        .collect()
}

fn declaration_captures(state: &PassContext) -> impl Iterator<Item = &crate::compression::capture_pipeline::CapturedNode> {
    state.captures.iter()
        .filter(|capture| {
            matches!(
                capture.name.as_str(),
                "class.root"
                    | "interface.root"
                    | "struct.root"
                    | "enum.root"
                    | "trait.root"
                    | "record.root"
                    | "impl.root"
            )
        })
}

fn append_marker_aliases(
    state: &mut PassContext,
    outputs: &[crate::layers::meta::MetaLayerOutput],
) {
    for output in outputs {
        // Structured marker entries keep domain-owned multiline values intact.
        let markers = if let Some(block) = &output.angular_block {
            block
                .lines
                .iter()
                .chain(block.sections.iter().flat_map(|section| &section.lines))
                .map(String::as_str)
                .collect::<Vec<_>>()
        } else {
            output.rendered.lines().collect::<Vec<_>>()
        };
        for line in markers {
            let line = line.trim();
            if line.is_empty() || !line.starts_with('Φ') {
                continue;
            }
            let content = line.strip_prefix('Φ').unwrap_or(line);
            if let Some((prefix, text)) = content.split_once(':') {
                state
                    .instructions
                    .push(CoreOp::TypeAlias(format!("@{prefix}"), text.to_string()));
            }
        }
    }
}

#[cfg(all(test, feature = "angular"))]
#[path = "../../tests/ir/pipeline_meta_layer.rs"]
mod tests;
