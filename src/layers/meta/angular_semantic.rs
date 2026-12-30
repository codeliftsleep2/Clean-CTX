//! Shared non-testing Angular semantic projection.

use crate::compression::Fidelity;
use crate::config::CleanCtxConfig;
use crate::layers::meta::semantic::SemanticEdge;
#[derive(Default)]
pub(super) struct ProjectionEvidence<'a, 'source, 'operation> {
    typescript_tree: Option<&'a tree_sitter::Tree>,
    imports: Option<&'operation crate::ir::typescript_value_import_binding::ValueImportIndex<'source, 'source>>,
    installed_roles: Option<&'a crate::angular_meta::class_role_authority::InstalledRolePlan>,
    #[cfg(feature = "typescript")]
    typescript_authority: Option<&'a crate::ir::typescript_resolution::TypeScriptAuthority>,
    resolver_registrations:
        Option<&'a mut Option<super::resolver_registrations::ResolverRegistrations>>,
    module_dependencies: Option<&'a mut Vec<crate::layers::meta::semantic::SemanticDependency>>,
    lexical_regions: Option<&'a crate::meta_util::LexicalRegions>,
    ngrx: Option<Option<&'a crate::angular_meta::ngrx::NgRxShape>>,
    ngrx_edges: Option<&'a [SemanticEdge]>,
    routing: Option<Option<&'a crate::angular_meta::routing::RouteShape>>,
    is_angular: Option<bool>,
    initializers: Option<&'a [crate::angular_meta::inject_evidence::ClassInitializerEvidence]>,
    invocations: Option<&'a crate::ir::invocation_evidence::InvocationEvidenceView<'a>>,
}

pub(super) fn extract_non_testing_edges(
    source: &str,
    class_captures: &[String],
    fidelity: Fidelity,
    config: Option<&CleanCtxConfig>,
    declaring_path: Option<&std::path::Path>,
    evidence: ProjectionEvidence<'_, '_, '_>,
) -> Vec<SemanticEdge> {
    let meta_config = config.and_then(|value| value.meta_layers.get("angular"));
    let source_id = evidence.invocations.map(|view| view.source_id())
        .or_else(|| declaring_path.and_then(std::path::Path::to_str))
        .unwrap_or("<memory>");
    let mut edges = Vec::new();
    let mut module_dependencies = evidence.module_dependencies;
    let mut roles = evidence.typescript_authority.map(|authority| {
        crate::angular_meta::class_role_authority::RoleDecisions::new(source, authority)
            .with_installed_plan(evidence.installed_roles)
    });
    if evidence
        .is_angular
        .unwrap_or_else(|| crate::angular_meta::detect::is_angular_file(source))
    {
        let classes: Vec<_> = match evidence.initializers {
            Some(classes) => classes
                .iter()
                .map(|class| {
                    (
                        Some(class.consumer.as_str()),
                        class.raw_class.as_str(),
                        {
                            let tokens = class.admitted_tokens();
                            #[cfg(feature = "typescript")]
                            let tokens = if evidence.typescript_authority.is_some() {
                                Vec::new()
                            } else {
                                tokens
                            };
                            tokens
                        },
                        class
                            .class_span
                            .end_byte()
                            .checked_sub(class.raw_class.len()),
                    )
                })
                .collect(),
            None => class_captures
                .iter()
                .map(|raw| (None, raw.as_str(), Vec::new(), None))
                .collect(),
        };
        for (owner, raw_class, tokens, start) in classes {
            let has_native_roles = roles.is_some();
            let (native_role, target_roles) = roles
                .as_mut()
                .and_then(|roles| start.and_then(|start| roles.role_with_targets(start, raw_class)))
                .map_or((None, None), |(role, targets)| (Some(role), Some(targets)));
            let entries = if has_native_roles {
                match native_role {
                    Some(role) => owner.map(|owner| {
                        (
                            owner.to_string(),
                            role.kind,
                            role.selector.clone(),
                            Vec::new(),
                            role.pipe_name.clone(),
                        )
                    }),
                    None => None,
                }
            } else {
                crate::angular_meta::decorators::extract_graph_entries(raw_class)
            };
            if let Some((class_name, kind, selector, mut injects, pipe_name)) = entries {
                let class_name = owner.unwrap_or(&class_name);
                injects.extend(tokens);
                let projected = crate::angular_meta::semantic::class_to_semantic_edges(
                    class_name,
                    kind,
                    selector.as_deref(),
                    &injects,
                    pipe_name.as_deref(),
                    raw_class,
                    fidelity,
                );
                #[cfg(feature = "typescript")]
                let projected: Vec<_> = projected
                    .into_iter()
                    .filter(|edge| {
                        evidence.typescript_authority.is_none()
                            || edge.relation
                                != crate::layers::meta::semantic::SemanticRelation::Injects
                    })
                    .collect();
                edges.extend(projected);
                if matches!(
                    kind,
                    crate::angular_meta::decorators::ClassKind::Module
                        | crate::angular_meta::decorators::ClassKind::Component
                ) {
                    #[cfg(feature = "typescript")]
                    let canonical = evidence.typescript_authority.map(|authority| {
                        native_role.map_or_else(Default::default, |role| {
                            crate::angular_meta::module_metadata::canonical::project_selected(
                                authority,
                                role.owner,
                                role.decorator,
                                role.kind,
                                target_roles,
                                |id| (id == &role.declaration).then_some(role.kind),
                            )
                        })
                    });
                    #[cfg(not(feature = "typescript"))]
                    let canonical: Option<
                        crate::angular_meta::module_metadata::ModuleProjection,
                    > = None;
                    let projection = canonical.unwrap_or_else(|| {
                        crate::angular_meta::module_metadata::project(
                            class_name,
                            raw_class,
                            source,
                            declaring_path,
                            class_captures,
                        )
                    });
                    edges.extend(projection.edges);
                    if let Some(dependencies) = module_dependencies.as_deref_mut() {
                        dependencies.extend(projection.dependencies);
                    }
                }
                edges.extend(crate::angular_meta::provider_semantics::project_with_role(
                    source_id,
                    source,
                    class_name,
                    kind,
                    evidence.typescript_authority,
                    native_role,
                    (evidence.typescript_tree, evidence.imports),
                ));
                if let Some(path) = declaring_path
                    && let Some(edge) = crate::angular_meta::semantic::component_template_edge(
                        class_name, kind, raw_class, path,
                    )
                {
                    edges.push(edge);
                }
            }
        }
    }

    #[cfg(feature = "typescript")]
    if let (Some(authority), Some(classes), Some(roles)) = (
        evidence.typescript_authority,
        evidence.initializers,
        roles.as_mut(),
    ) {
        edges.extend(crate::angular_meta::constructor_authority::project(
            source, authority, classes, roles,
        ));
    }

    #[cfg(feature = "typescript")]
    if let (Some(authority), Some(classes), Some(invocations), Some(roles)) = (
        evidence.typescript_authority,
        evidence.initializers,
        evidence.invocations,
        roles.as_mut(),
    ) {
        edges.extend(crate::angular_meta::inject_authority::project_with_roles(
            authority,
            classes,
            invocations,
            roles,
        ));
    }

    if let Some(invocations) = evidence.invocations {
        let enrollment_source = declaring_path
            .map(|path| path.to_string_lossy())
            .unwrap_or_else(|| std::borrow::Cow::Borrowed("<memory>"));
        edges.extend(
            crate::angular_meta::member_semantics::project_with_authority(
                source_id,
                source,
                invocations,
                evidence.typescript_authority,
                roles.as_mut(),
                (evidence.typescript_tree, evidence.imports),
                evidence.installed_roles
                    .filter(|roles| roles.scope.admits(&enrollment_source))
                    .and_then(|roles| roles.current_member_plan()),
            ),
        );
    }

    if meta_config.is_none_or(|value| value.ngrx.enabled) {
        let extracted;
        let shape = match evidence.ngrx {
            Some(shape) => shape,
            None => {
                extracted = evidence.lexical_regions.map_or_else(
                    || crate::angular_meta::ngrx::extract_ngrx_shape(source, fidelity),
                    |regions| {
                        crate::angular_meta::ngrx::extract_ngrx_shape_with_regions(
                            source, fidelity, regions,
                        )
                    },
                );
                extracted.as_ref()
            }
        };
        if let Some(shape) = shape {
            match evidence.ngrx_edges {
                Some(precomputed) => edges.extend_from_slice(precomputed),
                None => edges.extend(shape.to_ngrx_semantic_edges()),
            }
        }
    }
    let routing_enabled = meta_config.is_none_or(|value| value.routing.enabled);
    let extracted_route;
    let routing_shape = match (routing_enabled, evidence.routing) {
        (false, _) => None,
        (true, Some(shape)) => shape,
        (true, None) => {
            let local_regions;
            let regions = match evidence.lexical_regions {
                Some(regions) => regions,
                None => {
                    local_regions = crate::meta_util::LexicalRegions::new(source);
                    &local_regions
                }
            };
            extracted_route = crate::angular_meta::routing::extract_route_shape_with_tree(
                source,
                fidelity,
                regions,
                declaring_path,
                evidence.typescript_tree,
            );
            extracted_route.as_ref()
        }
    };
    let installed_routes = evidence.installed_roles.and_then(|roles| roles.routes.as_ref());
    #[cfg(feature = "typescript")]
    let routes = evidence.typescript_authority.map_or_else(Default::default, |authority| {
        crate::angular_meta::route_objects::compile_routes(
            authority,
            routing_enabled,
            routing_shape.is_some(),
            installed_routes,
        )
    });
    if routing_enabled && let Some(shape) = routing_shape {
        #[cfg(feature = "typescript")]
        edges.extend(shape.to_semantic_edges_resolver_ownership(
            installed_routes.is_none_or(|routes| !routes.components_enrolled).then_some(routes.eager_owned.as_slice()),
            installed_routes.is_none_or(|routes| !routes.components_enrolled).then_some(routes.lazy_owned.as_slice()),
            installed_routes.is_none_or(|routes| !routes.children_enrolled).then_some(routes.children_owned.as_slice()),
            installed_routes.is_none_or(|routes| !routes.guards_enrolled).then_some((routes.guard_owned.as_slice(), routes.kinds_owned.as_slice())),
            installed_routes.is_none_or(|routes| !routes.resolvers_enrolled).then_some(routes.resolver_owned.as_slice()),
        ));
        #[cfg(not(feature = "typescript"))]
        edges.extend(shape.to_semantic_edges_resolver_ownership(Some(&[]), Some(&[]), Some(&[]), Some((&[], &[])), Some(&[])));
    }

    #[cfg(feature = "typescript")]
    if let Some(registrations) = routes.registrations {
        edges.extend(routes.routing_edges);
        if let Some(output) = evidence.resolver_registrations {
            *output = Some(registrations);
        }
    }

    #[cfg(feature = "typescript")]
    if let Some(authority) = evidence.typescript_authority {
        edges.extend(crate::angular_meta::config_composition::project(authority));
        edges.extend(routes.provider_edges);
        edges.extend(crate::angular_meta::bootstrap_references::project(
            authority,
        ));
        edges.extend(crate::angular_meta::application_config_providers::project(
            authority,
        ));
    }
    edges
}

pub(super) fn evaluate(
    layer_name: &'static str,
    context: &super::MetaLayerContext<'_>,
    precomputed_angular: Option<bool>,
) -> super::MetaLayerEvaluation {
    let imports = super::angular_applicability::operation_imports(context);
    let ngrx = super::angular_applicability::ngrx_profile(context);
    evaluate_owned(layer_name, context, precomputed_angular, None, imports.as_ref(), ngrx, None).evaluation
}

pub(super) fn evaluate_owned<'a, 'operation>(
    layer_name: &'static str,
    context: &super::MetaLayerContext<'a>,
    precomputed_angular: Option<bool>,
    forms: Option<crate::angular_meta::form_shapes::FormShapeEvidence<'a, 'operation>>,
    imports: Option<&'operation crate::ir::typescript_value_import_binding::ValueImportIndex<'a, 'a>>,
    ngrx_profile: Option<&crate::angular_meta::ngrx::factory_profile::Profile>,
    testing_relevance: Option<bool>,
) -> super::MetaLayerOwnedEvaluation {
    let meta_config = context
        .config
        .and_then(|config| config.meta_layers.get("angular"));
    let ngrx_enabled = meta_config
        .map(|config| config.ngrx.enabled)
        .unwrap_or(true);
    let mut ngrx_edges = None;
    let ngrx_profile = ngrx_profile.filter(|_| ngrx_enabled);
    let ngrx_shape = ngrx_profile
        .and_then(|ngrx_profile| {
            let (shape, starts) = crate::angular_meta::ngrx::extract_ngrx_shape_with_profile(
                context.source,
                context.lexical_regions,
                ngrx_profile,
            )
            .map_or((None, Vec::new()), |(shape, starts)| (Some(shape), starts));
            let shape = crate::angular_meta::ngrx::legacy::include(
                shape,
                context.ngrx_class_actions.unwrap_or(&[]),
            );
            shape
                .map(|shape| {
                    let mut semantic_shape = context.invocation_evidence.map_or_else(
                        || {
                            let mut unsupported = shape.clone();
                            unsupported.select_sites.clear();
                            unsupported
                        },
                        |invocations| {
                            crate::angular_meta::ngrx::selector_references::admit(
                                shape.clone(),
                                invocations,
                                context.ngrx_selector_declarations.unwrap_or(&[]),
                                context.angular_initializers.unwrap_or(&[]),
                                invocations.source_id(),
                                context.source,
                                context.typescript_tree,
                                imports,
                                ngrx_profile,
                            )
                        },
                    );
                    if let Some(invocations) = context.invocation_evidence {
                        crate::angular_meta::ngrx::service_owners::admit_modern_initializer_dispatches(
                            &mut semantic_shape,
                            invocations,
                            context.angular_initializers.unwrap_or(&[]),
                            &context.path.to_string_lossy(),
                            context.source,
                            context.typescript_tree,
                            ngrx_profile,
                        );
                    }
                    semantic_shape
                        .dispatch_sites
                        .retain(|site| !site.object_literal);
                    ngrx_edges = Some(crate::angular_meta::ngrx::service_owners::project(
                        semantic_shape,
                        &starts,
                        context.ngrx_constructor_dispatches.unwrap_or(&[]),
                        context.ngrx_service_dispatches.unwrap_or(&[]),
                        context.source,
                        &context.path.to_string_lossy(),
                    ));
                    crate::angular_meta::ngrx::constructors::apply(
                        shape,
                        &starts,
                        context.ngrx_constructor_dispatches.unwrap_or(&[]),
                        context.source,
                        &context.path.to_string_lossy(),
                    )
                })
                .filter(|shape| !shape.is_empty())
        });
    let routing_enabled = meta_config
        .map(|config| config.routing.enabled)
        .unwrap_or(true);
    let routing_shape = routing_enabled
        .then(|| {
            crate::angular_meta::routing::extract_route_shape_with_tree(
                context.source,
                context.fidelity,
                context.lexical_regions,
                Some(context.path),
                context.typescript_tree,
            )
        })
        .flatten();
    #[cfg(feature = "csharp")]
    let mut http_requests = Vec::new();
    let (testing_shape, testing_edges) = if meta_config.is_none_or(|config| config.testing.enabled)
        && testing_relevance.unwrap_or_else(|| crate::angular_meta::testing::is_testing_source(context.source, context.path))
    {
        crate::angular_meta::testing::evaluate_applicable(context.source, context.path, context.lexical_regions, context.typescript_tree, imports, context.invocation_evidence)
    } else { (None, Vec::new()) };
    let mut forms = forms.unwrap_or_else(|| crate::angular_meta::form_shapes::FormShapeEvidence::for_context(context, imports));
    let form_dependencies = forms.take_dependencies();
    let block =
        crate::angular_meta::run_meta_layer_with_config_path_regions_and_evidence(
            context.source,
            context.class_captures,
            context.fidelity,
            meta_config,
            context.path,
            context.lexical_regions,
            crate::angular_meta::PrecomputedAngularEvidence {
                rx: context.invocation_evidence.map(|view| {
                    let observer = crate::semantic_intelligence::catalog::shadow::http::Observer::pin(context.path, view);
                    let demand_http = observer.is_some() || tracing::enabled!(target: "clean_ctx::semantic_http", tracing::Level::TRACE);
                    crate::angular_meta::rx::extract_rx_shape_with_evidence(
                    context.source,
                    context.lexical_regions,
                    view,
                    context.typescript_tree,
                    imports,
                    meta_config.is_none_or(|config| config.rxjs.enabled),
                    demand_http
                        .then_some(context.typescript_authority).flatten(),
                    |fact| {
                        if let Some(observer) = &observer {
                            observer.observe(&fact, context.source);
                        }
                        tracing::trace!(
                        target: "clean_ctx::semantic_http",
                        method = ?fact.method,
                        invocation_start = fact.invocation.start,
                        client_type = %fact.client_type.name,
                        receiver_start = fact.receiver_span.start_byte(),
                        injector_start = ?fact.injector_span.map(|span| span.start_byte()),
                        framework_version = %fact.framework_version,
                        package_manifest = %fact.package_manifest.display(),
                        package_revision = %fact.package_manifest_hash,
                        path_start = ?fact.path_span.map(|span| span.start_byte()),
                        path_bytes = ?fact.path.as_ref().map(|path| path.as_str().len()),
                        fixed_path_arity = ?fact.path.as_ref().and_then(|path| path.segments()).map(Iterator::count),
                        conditional = fact.conditional,
                        "Source-owned Angular HTTP consumer evidence"
                        );
                        #[cfg(feature = "csharp")]
                        http_requests.push(fact);
                    },
                )
                }),
                ngrx: Some(ngrx_shape.as_ref()),
                routing: Some(routing_shape.as_ref()),
                is_angular: precomputed_angular,
                initializers: context.angular_initializers,
                typescript_tree: context.typescript_tree,
                invocations: context.invocation_evidence,
                imports,
                testing: Some(testing_shape),
                forms: Some(forms),
            },
        );
    let output = block
        .filter(|block| !block.is_empty())
        .map(|block| super::MetaLayerOutput {
            layer_name,
            rendered: block.render(),
            angular_block: Some(block),
            ..Default::default()
        });
    let captures: Vec<String> = context
        .paired_class_captures
        .iter()
        .map(|(_, text)| text.clone())
        .collect();
    let mut resolver_registrations = None;
    let mut module_dependencies = Vec::new();
    let mut semantic_edges = extract_non_testing_edges(
        context.source,
        &captures,
        context.fidelity,
        context.config,
        Some(context.path),
        ProjectionEvidence {
            typescript_tree: context.typescript_tree,
            imports,
            installed_roles: context.installed_angular_roles,
            #[cfg(feature = "typescript")]
            typescript_authority: context.typescript_authority,
            resolver_registrations: Some(&mut resolver_registrations),
            module_dependencies: Some(&mut module_dependencies),
            lexical_regions: Some(context.lexical_regions),
            ngrx: Some(ngrx_shape.as_ref()),
            ngrx_edges: ngrx_edges.as_deref(),
            routing: Some(routing_shape.as_ref()),
            is_angular: precomputed_angular,
            initializers: context.angular_initializers,
            invocations: context.invocation_evidence,
        },
    );
    let mut ngrx_dependencies = Vec::new();
    if let Some(ngrx_profile) = ngrx_profile {
        semantic_edges = crate::angular_meta::ngrx::action_imports::refine_candidates(
            context.invocation_evidence.map(|view| view.source_id()).or_else(|| context.path.to_str()).unwrap_or("<memory>"),
            context.source,
            semantic_edges,
            context.ngrx_class_actions.unwrap_or(&[]),
            context.typescript_tree,
            imports,
            ngrx_profile,
        );
        if let Some(shape) = ngrx_shape.as_ref() {
            semantic_edges.extend(crate::angular_meta::ngrx::direct_imports::candidates(
                context.invocation_evidence.map(|view| view.source_id()).or_else(|| context.path.to_str()).unwrap_or("<memory>"),
                context.source,
                shape,
                context.typescript_tree,
                imports,
                ngrx_profile,
            ));
        }
        semantic_edges.extend(
            context
                .ngrx_selector_declarations
                .unwrap_or(&[])
                .iter()
                .filter_map(|declaration| declaration.edge()),
        );
        semantic_edges.extend(
            context
                .ngrx_legacy_transitions
                .unwrap_or(&[])
                .iter()
                .map(crate::angular_meta::ngrx::transitions::LegacyTransition::edge),
        );
        for discriminant in context.ngrx_legacy_discriminants.unwrap_or(&[]) {
            if discriminant.matches_source(&context.path.to_string_lossy(), context.source) {
                semantic_edges.push(discriminant.declaration_edge());
                semantic_edges.push(discriminant.transition_edge());
            }
        }
        let (edges, dependencies) = crate::angular_meta::ngrx::object_actions::evaluate_with_profile(
            context.invocation_evidence.map(|view| view.source_id()).or_else(|| context.path.to_str()).unwrap_or("<memory>"),
            context.source,
            context.typescript_tree,
            imports,
            ngrx_profile,
            (&context.path.to_string_lossy(), semantic_edges.iter()
                .any(|edge| crate::angular_meta::ngrx::object_actions::is_evidence_layer(edge.layer))),
        );
        semantic_edges.extend(edges);
        ngrx_dependencies = dependencies;
    }
    semantic_edges.extend(testing_edges);
    let mut semantic_dependencies = routing_shape
        .map(|shape| shape.semantic_dependencies)
        .unwrap_or_default();
    semantic_dependencies.extend(module_dependencies);
    semantic_dependencies.extend(form_dependencies);
    semantic_dependencies.extend(ngrx_dependencies);
    #[cfg(feature = "typescript")]
    let resolver_registration_scope = Some(
        meta_config.is_none_or(|value| value.routing.enabled)
            && context.typescript_authority.is_some(),
    );
    #[cfg(not(feature = "typescript"))]
    let resolver_registration_scope = Some(false);
    super::MetaLayerOwnedEvaluation {
        #[cfg(feature = "csharp")]
        http_requests,
        resolver_registration_scope,
        evaluation: super::MetaLayerEvaluation {
            output,
            semantic_edges,
            semantic_dependencies,
        },
        resolver_registrations,
    }
}
