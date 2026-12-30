//! Test-scoped observations only. Never consulted by production authority.
#[cfg(feature = "typescript")]
use std::collections::BTreeSet;
#[derive(Clone, Debug, Default)]
pub(crate) struct Counts {
    pub publication_copies: std::collections::BTreeMap<&'static str, PublicationCopy>,
    pub publication_sinks: std::collections::BTreeMap<&'static str, [usize; 3]>,
    #[cfg(feature = "csharp")]
    pub a4: DependencyWork,
    pub edit: EditWork,
    pub diff: DiffWork,
    pub overload: OverloadWork,
    #[cfg(feature = "typescript")]
    pub witnesses: usize,
    #[cfg(feature = "typescript")]
    pub typescript_demanded_selection_scans: usize,
    #[cfg(feature = "typescript")]
    pub typescript_demanded_selection_visits: usize,
    #[cfg(feature = "angular")]
    pub typescript_mapping_index_builds: usize,
    #[cfg(feature = "angular")]
    pub typescript_mapping_index_visits: usize,
    #[cfg(feature = "angular")]
    pub route_demand_root_passes: usize,
    #[cfg(feature = "angular")]
    pub route_target_arrow_replays: usize,
    #[cfg(feature = "angular")]
    pub route_target_role_evaluations: usize,
    pub stats_initial_text_renders: usize,
    pub stats_initial_text_input_files: usize,
    pub stats_initial_text_bytes: usize,
    pub replay_sequence_calls: usize,
    pub replay_candidate_clones: usize,
    pub replay_candidate_tuples: usize,
    pub replay_candidate_string_bytes: usize,
    pub replay_full_validation_passes: usize,
    pub replay_full_validation_tuple_visits: usize,
    pub replay_tuple_validation_calls: usize,
    pub replay_index_rebuilds: usize,
    pub replay_index_tuple_visits: usize,
    pub replay_occurrence_prefix_visits: usize,
    pub replay_sequence_commits: usize,
    pub sqlite_baseline_queries: usize,
    pub sqlite_owner_queries: usize,
    pub sqlite_decode_bytes: usize,
    pub sqlite_delta_rows: usize,
    pub sqlite_delta_payload_bytes: usize,
    pub sqlite_output_tuple_clones: usize,
    pub spring_detection_parses: usize,
    pub spring_detection_parse_bytes: usize,
    pub spring_method_scan_calls: usize,
    pub spring_method_route_decodes: usize,
    pub spring_detection_import_scans: usize,
    pub spring_detection_fallback_lines: usize,
    pub spring_detection_fallback_candidates: usize,
    pub spring_class_route_decodes: usize,
    pub spring_class_annotation_scans: usize,
    pub spring_field_annotation_scans: usize,
    pub spring_member_annotation_scans: usize,
    pub form_shape_parses: usize,
    pub reactive_form_evaluations: usize,
    pub reactive_form_candidate_selections: usize,
    pub reactive_form_native_field_selections: usize,
    pub reactive_native_validator_structures: usize,
    pub reactive_written_validator_structures: usize,
    pub reactive_form_native_receiver_checks: usize,
    pub typescript_value_import_index_builds: usize,
    pub angular_signal_call_node_lookups: usize,
    pub ngrx_object_evidence_node_visits: usize,
    pub ngrx_hydration_map_scans: usize,
    pub ngrx_registration_candidate_walks: usize,
    pub angular_written_projection_witness_checks: usize,
    pub semantic_dependency_hash_reads: usize,
    pub typescript_written_type_import_index_builds: usize,
    pub typescript_value_import_scope_checks: usize,
    pub typescript_value_import_scope_reuses: usize,
    pub test_bed_observation_scans: usize,
    pub test_bed_invocation_scans: usize,
    pub angular_written_testing_call_scans: usize,
    pub angular_testing_relevance_checks: usize,
    pub formly_evaluations: usize,
    pub spring_method_scan_bytes: usize,
    pub traversal_node_builds: usize,
    pub traversal_source_keys: usize,
    pub traversal_unique_nodes: usize,
    pub traversal_adjacency_edges: usize,
    pub hierarchy_class_comparisons: usize,
    pub hierarchy_placement_map_probes: usize,
    pub token_count_inputs: [std::collections::BTreeMap<String, usize>; 2],
    pub token_count_bytes: [usize; 2],
    pub alias_calls: usize,
    pub alias_input_bytes: usize,
    pub alias_setup_entries: usize,
    pub alias_eligible_entries: usize,
    pub alias_sort_key_calls: usize,
    pub alias_positions: usize,
    pub alias_probes: usize,
    pub alias_key_bytes_considered: usize,
    pub alias_matches: usize,
    pub alias_output_bytes: usize,
    pub alias_pair_capacity: usize,
    pub alias_ir_calls: usize,
    pub alias_ir_instruction_visits: usize,
    pub alias_ir_operands: usize,
    #[cfg(feature = "typescript")]
    pub identities: BTreeSet<String>,
    #[cfg(feature = "typescript")]
    pub variants: [usize; 7],
    pub export_reads: usize,
    pub export_parses: usize,
    pub ngrx_binding_collections: usize,
    pub ngrx_binding_demand_checks: usize,
    pub ngrx_binding_edge_visits: usize,
    pub ngrx_binding_records: usize,
    pub ngrx_binding_string_bytes: usize,
    pub ngrx_map_binding_visits: usize,
    pub ngrx_switch_binding_visits: usize,
    pub ngrx_reexport_reads: usize,
    pub ngrx_reexport_parses: usize,
    #[cfg(feature = "typescript")]
    pub reads: usize,
    #[cfg(feature = "typescript")]
    pub hashes: usize,
    #[cfg(feature = "typescript")]
    pub enumerations: usize,
    #[cfg(feature = "typescript")]
    pub canonicalizations: usize,
    #[cfg(feature = "typescript")]
    pub metadata: usize,
    pub comparisons: [usize; 3],
    pub declaration_comparisons: [usize; 2],
    pub artifact_publication_clones: [usize; 3],
    #[cfg(feature = "csharp")]
    pub artifact_projection_owners: usize,
    #[cfg(feature = "csharp")]
    pub csharp_role_entries: [usize; 6],
    pub csharp_property_type_resolutions: usize,
    pub csharp_compilation_unit_collections: usize,
    pub csharp_compilation_unit_opcode_visits: usize,
    pub csharp_method_owner_visits: usize,
    pub csharp_import_collections: usize,
    pub csharp_property_attribute_resolutions: usize,
    pub csharp_declaration_attribute_resolutions: usize,
    pub csharp_property_rule_evaluations: usize,
    pub csharp_property_parity_unbound: usize,
    pub clr_written_invocation_owner_indexes: usize,
    pub clr_written_invocation_recognitions: usize,
    pub clr_written_invocation_dispatches: usize,
    pub clr_written_operand_validations: usize,
    pub clr_written_mapping_scans: usize,
    pub clr_written_registration_scans: usize,
    #[cfg(feature = "csharp")]
    pub csharp_role_class_visits: [usize; 6],
    #[cfg(feature = "csharp")]
    pub csharp_base_role_evaluations: usize,
    #[cfg(feature = "csharp")]
    pub csharp_attribute_role_evaluations: usize,
    #[cfg(feature = "csharp")]
    pub csharp_class_file_visits: [usize; 6],
    #[cfg(feature = "csharp")]
    pub csharp_method_owner_visits: usize,
    #[cfg(feature = "csharp")]
    pub csharp_raw_part_visits: [usize; 6],
    #[cfg(feature = "csharp")]
    pub csharp_context_method_visits: usize,
    #[cfg(feature = "csharp")]
    pub csharp_aspnet_method_visits: usize,
    pub csharp_aspnet_route_fallback_scans: usize,
    pub angular_route_field_scans: usize,
    pub angular_route_class_name_scans: usize,
    pub csharp_aspnet_class_prefix_checks: usize,
    #[cfg(feature = "csharp")]
    pub artifact_ir_instruction_clones: usize,
    #[cfg(feature = "csharp")]
    pub csharp_resolution_calls: usize,
    #[cfg(feature = "csharp")]
    pub csharp_catalog_population_max: usize,
    #[cfg(feature = "csharp")]
    pub csharp_declaration_probes: [usize; 2],
    #[cfg(feature = "csharp")]
    pub csharp_lookup_builds: usize,
    #[cfg(feature = "csharp")]
    pub csharp_lookup_build_visits: usize,
    pub csharp_part_index_entries: usize,
    pub csharp_part_index_probes: usize,
    pub jvm_annotation_member_reads: usize,
    pub jvm_explicit_member_scans: usize,
    pub jvm_field_owner_selections: usize,
    pub jvm_field_syntax_indexes: usize,
    pub jvm_requested_declaration_operands: usize,
    pub jvm_requested_field_operands: usize,
    pub typescript_member_name_visits: usize,
    pub typescript_member_lookup_visits: usize,
    pub clr_written_hub_signature_scans: usize,
    pub clr_hub_suffix_operand_decodes: usize,
    pub jvm_route_recipe_selections: usize,
    #[cfg(feature = "csharp")]
    pub csharp_lookup_build_probes: usize,
    #[cfg(feature = "csharp")]
    pub csharp_lookup_probes: usize,
    #[cfg(feature = "csharp")]
    pub csharp_lookup_capacities: [usize; 4],
    #[cfg(feature = "csharp")]
    pub csharp_lookup_payload_bytes: usize,
    pub membership_probes: [usize; 3],
    pub registrations: usize,
    pub reconciliation: usize,
    pub candidates: usize,
    pub retired: usize,
    #[cfg(feature = "typescript")]
    pub root_facets: usize,
    pub angular_role_requests: usize,
    pub angular_role_evaluations: usize,
    pub angular_catalog_graph_comparisons: usize,
    pub angular_class_decorator_selections: usize,
    pub angular_composition_target_roles: usize,
    pub angular_standalone_target_evaluations: usize,
    pub angular_standalone_eligibility_evaluations: usize,
    pub angular_role_native_checks: usize,
    pub angular_provider_field_indexes: usize,
    pub angular_provider_operand_selections: usize,
    pub angular_provider_pair_qualifications: usize,
    pub angular_provider_fallback_parses: usize,
    pub angular_member_fallback_parses: usize,
    pub angular_member_recipe_evaluations: usize,
    pub angular_written_member_owner_evaluations: usize,
    pub csharp_test_subject_field_indexes: usize,
    pub angular_embedded_dispatches: usize,
    pub snapshot_validations: usize,
    pub lock_depth: usize,
    #[cfg(feature = "typescript")]
    pub lock_witnesses: usize,
}
thread_local! { static COUNTS: std::cell::RefCell<Counts> = std::cell::RefCell::new(Counts::default()); }
thread_local! { static ENABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) }; }
/// Paired helper timing excludes observation bookkeeping, never production work.
pub(crate) fn unobserved<T>(f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            ENABLED.set(self.0);
        }
    }
    let _restore = Restore(ENABLED.replace(false));
    f()
}
pub(crate) fn update(f: impl FnOnce(&mut Counts)) {
    if ENABLED.get() {
        COUNTS.with(|s| f(&mut s.borrow_mut()));
    }
}
pub(crate) fn reset() {
    update(|s| {
        assert_eq!(s.lock_depth, 0);
        *s = Counts::default();
    });
}
pub(crate) fn snapshot() -> Counts {
    COUNTS.with(|s| s.borrow().clone())
}
#[cfg(feature = "typescript")]
pub(crate) fn witness(value: &crate::ir::typescript_resolution::Witness) {
    use crate::ir::typescript_resolution::Witness;
    // Exact serialized enum includes typed expectations, not merely a path.
    let identity = serde_json::to_string(value).expect("witness observation serialization");
    update(|s| {
        s.witnesses += 1;
        s.identities.insert(identity);
        if s.lock_depth > 0 {
            s.lock_witnesses += 1;
        }
        s.variants[match value {
            Witness::Directory { .. } => 0,
            Witness::Content { .. } => 1,
            Witness::Missing { .. } => 2,
            Witness::Kind { .. } => 3,
            Witness::Physical { .. } => 4,
            Witness::Unreadable { .. } => 5,
            Witness::OutsideScope { .. } => 6,
        }] += 1;
    });
}
pub(crate) struct SnapshotScope;
pub(crate) fn snapshot_scope() -> SnapshotScope {
    update(|s| {
        s.snapshot_validations += 1;
        s.lock_depth += 1;
    });
    SnapshotScope
}
impl Drop for SnapshotScope {
    fn drop(&mut self) {
        update(|s| s.lock_depth -= 1);
    }
}

pub(crate) fn token_count_input(boundary: usize, text: &str) {
    let hash = crate::cache::content_hash(text.as_bytes());
    update(|s| {
        *s.token_count_inputs[boundary].entry(hash).or_default() += 1;
        s.token_count_bytes[boundary] += text.len();
    });
}

/// Logical payload at actual clone sites; not allocator events or total heap bytes.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub(crate) struct PublicationCopy {
    pub calls: usize,
    pub edges: usize,
    pub dependencies: usize,
    pub endpoint_string_bytes: usize,
    pub canonical_endpoints: usize,
    pub dependency_string_bytes: usize,
    pub hash_string_bytes: usize,
    pub ir_instructions: usize,
    pub ir_file_id_bytes: usize,
}
pub(crate) fn publication_copy(
    site: &'static str,
    edges: &[crate::layers::meta::semantic::SemanticEdge],
    dependencies: &[crate::layers::meta::semantic::SemanticDependency],
    hash: &str,
) {
    update(|counts| {
        let c = counts.publication_copies.entry(site).or_default();
        c.calls += 1;
        c.edges += edges.len();
        c.dependencies += dependencies.len();
        c.hash_string_bytes += hash.len();
        for edge in edges {
            for endpoint in [&edge.subject, &edge.object] {
                c.endpoint_string_bytes +=
                    endpoint.name.len() + endpoint.file.as_ref().map_or(0, String::len);
                c.canonical_endpoints += usize::from(endpoint.canonical.is_some());
            }
        }
        c.dependency_string_bytes += dependencies
            .iter()
            .map(|d| d.file_path.len() + d.source_hash.as_ref().map_or(0, String::len))
            .sum::<usize>();
    });
}
pub(crate) fn publication_ir_copy(site: &'static str, ir: &crate::ir::compiler::CompiledIR) {
    update(|counts| {
        let c = counts.publication_copies.entry(site).or_default();
        c.calls += 1;
        c.ir_instructions += ir.instructions.len();
        c.ir_file_id_bytes += ir.file_id.len();
    });
}

pub(crate) fn publication_sink(site: &'static str, edges: usize, dependencies: usize) {
    update(|counts| {
        let c = counts.publication_sinks.entry(site).or_default();
        c[0] += 1;
        c[1] += edges;
        c[2] += dependencies;
    });
}

/// A4 source-backed dependency work. Arrays: [single-owner, partition-batch].
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[cfg(feature = "csharp")]
pub(crate) struct DependencyWork {
    pub lookup_input_visits: usize,
    pub lookup_insert_attempts: [usize; 3],
    pub lookup_calls: [usize; 3],
    pub lookup_key_comparisons: [usize; 3],
    pub matching_family_visits: usize,
    pub base_family_prefix_visits: usize,
    pub retained_input_references: usize,
    pub retained_seed_references: usize,
    pub retained_family_vectors: usize,
    pub retained_file_sets: usize,
    pub family_reference_capacity: usize,
    pub footprint_calls: [usize; 2],
    pub partition_tests: [usize; 2],
    pub unit_clones: [usize; 2],
    pub peer_visits: [usize; 2],
    pub owner_probes: [usize; 2],
    pub term_probes: [usize; 2],
    pub source_bytes_offered: [usize; 2],
    pub term_bytes_offered: [usize; 2],
    pub emitted_dependencies: [usize; 2],
    pub dependency_string_bytes: [usize; 2],
    pub symbol_builds: [usize; 2],
    pub symbol_part_visits: [usize; 2],
    pub collect_calls: usize,
    pub seed_class_visits: usize,
    pub ancestry_visits: usize,
    pub family_class_visits: usize,
    pub base_find_visits: usize,
    pub returned_terms: usize,
    pub returned_requirements: usize,
}

/// Actual apply_edit relocation work; logical predicates, not allocator/CPU bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub(crate) struct EditWork {
    pub end_setup_declarations: usize,
    pub end_setup_units: usize,
    pub end_key_comparisons: usize,
    pub end_attachment_lookups: usize,
    pub end_editability_lookups: usize,
    pub end_same_end_candidates: usize,
    pub end_buckets: usize,
    pub end_retained_declarations: usize,
    pub end_declaration_capacity: usize,
    pub candidate_compile_attempts: [usize; 2],
    pub instruction_visits: usize,
    pub table_builds: usize,
    pub declaration_parses: usize,
    pub source_bytes: usize,
    pub editable_units: usize,
    pub declaration_captures: usize,
    pub syntax_declarations: usize,
    pub attachment_predicates: usize,
    pub editable_predicates: usize,
    pub resolution_calls: usize,
    pub bare_unit_predicates: usize,
    pub uneditable_predicates: usize,
}

/// Snapshot-copy sites: [byte-identical shortcut, changed-source comparison].
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub(crate) struct DiffWork {
    pub snapshot_builds: usize,
    pub snapshot_source_bytes: usize,
    pub parser_attempts: usize,
    pub comparisons: usize,
    pub group_records: [usize; 2],
    pub exact_candidate_visits: usize,
    pub exact_equalities: usize,
    pub signature_candidate_visits: usize,
    pub signature_equalities: usize,
    pub snapshot_clones: [usize; 2],
    pub cloned_records: [[usize; 4]; 2],
    pub cloned_string_bytes: [usize; 2],
}

/// Operation-local matcher accounting, separate from original scan predicates.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub(crate) struct OverloadWork {
    pub pairs: Vec<(String, usize, usize, usize)>,
    pub projections: usize,
    pub entries: [usize; 2],
    pub lookups: [usize; 2],
    pub key_comparisons: [usize; 2],
    pub string_comparisons: usize,
    pub sequence_comparisons: usize,
    pub string_bytes_offered: usize,
    pub discrimination_comparisons: usize,
    pub payload_comparisons: usize,
    pub full_equalities: usize,
    pub payload_bytes_offered: usize,
    pub discrimination_bytes_offered: usize,
    pub hash_input_bytes: usize,
    pub selection_visits: usize,
    pub hash_table_capacity: usize,
    pub pushes: [usize; 2],
    pub pops: [usize; 2],
    pub used_flag_visits: usize,
    pub retained_keys: [usize; 2],
    pub retained_queues: [usize; 2],
    pub queue_capacity: [usize; 2],
}
pub(crate) fn overload_pair(key: &str, phase: usize, baseline: usize, current: usize) {
    update(|c| {
        c.overload
            .pairs
            .push((key.to_string(), phase, baseline, current))
    });
}
pub(crate) fn diff_snapshot_copy(site: usize, snapshot: &crate::diff::CapturedStructure) {
    let mut objects = [
        snapshot.classes.len(),
        snapshot.orphan_methods.len(),
        snapshot.orphan_fields.len(),
        snapshot.imports.len(),
    ];
    let mut bytes = snapshot
        .imports
        .iter()
        .chain(&snapshot.orphan_fields)
        .map(String::len)
        .sum::<usize>();
    for class in &snapshot.classes {
        objects[1] += class.methods.len();
        objects[2] += class.fields.len();
        bytes += class.name.len()
            + class.class_meta.len()
            + class.fields.iter().map(String::len).sum::<usize>();
    }
    for method in snapshot
        .classes
        .iter()
        .flat_map(|c| &c.methods)
        .chain(&snapshot.orphan_methods)
    {
        bytes += method.sig.len()
            + method.markers.iter().map(String::len).sum::<usize>()
            + method.body.as_ref().map_or(0, String::len);
        if let Some(declaration) = &method.declaration {
            bytes += declaration.return_type.len()
                + declaration
                    .attributes
                    .iter()
                    .chain(&declaration.modifiers)
                    .map(String::len)
                    .sum::<usize>();
        }
    }
    update(|c| {
        c.diff.snapshot_clones[site] += 1;
        for (i, count) in objects.into_iter().enumerate() {
            c.diff.cloned_records[site][i] += count;
        }
        c.diff.cloned_string_bytes[site] += bytes;
    });
}
