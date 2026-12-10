use super::edges::{EdgeKey, StoredEdge};
#[path = "ngrx_export_evidence.rs"]
mod export_evidence;
use super::{WorkspaceIndex, entity_key};
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};
use export_evidence::{exports_const, exports_function, named_reexport};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

impl WorkspaceIndex {
    pub(crate) fn has_authoritative_registration_in_file(&self, file: &str) -> bool {
        self.entities.iter().any(|(key, occurrences)| {
            key.0 == "ngrx"
                && key.1 == "StoreRegistration"
                && occurrences
                    .iter()
                    .any(|entity| entity.file.as_deref() == Some(file))
        })
    }

    pub(crate) fn has_authoritative_object_actions_in_file(&self, file: &str) -> bool {
        self.entities.iter().any(|(key, occurrences)| {
            key.0 == "ngrx"
                && key.1 == "Action"
                && key.2.contains('.')
                && occurrences
                    .iter()
                    .any(|entity| entity.file.as_deref() == Some(file))
        })
    }

    pub(crate) fn has_authoritative_object_switch_in_file(&self, file: &str) -> bool {
        self.forward.values().flatten().any(|stored| {
            stored.asserting_file == file
                && stored.edge.layer == "ngrx"
                && stored.edge.relation == SemanticRelation::TriggersReducer
                && stored.edge.subject.entity_type == "Action"
                && stored.edge.subject.name.contains('.')
        })
    }

    pub(super) fn rebuild_ngrx_import_refinements(&mut self) {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|s| {
            s.reconciliation += 1;
            s.retired += self.ngrx_refined_edges.len();
            s.candidates += self
                .ngrx_refinement_candidates
                .values()
                .map(Vec::len)
                .sum::<usize>();
        });
        for key in std::mem::take(&mut self.ngrx_refined_edges) {
            self.edge_set.remove(&key);
            self.edge_count = self.edge_count.saturating_sub(1);
            if let Some(keys) = self.file_edges.get_mut(&key.asserting_file) {
                keys.retain(|candidate| candidate != &key);
            }
            self.drop_occurrence(&key);
        }
        self.drop_ngrx_refined_entities();

        let candidates: Vec<_> = self
            .ngrx_refinement_candidates
            .iter()
            .flat_map(|(file, edges)| edges.iter().cloned().map(|edge| (file.clone(), edge)))
            .collect();
        let mut action_authorities = BTreeSet::new();
        let mut reducer_authorities = BTreeSet::new();
        // Preserve the original observation position and ordered binding collection.
        let needs_value_bindings = candidates.iter().any(|(_, edge)| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|s| s.ngrx_binding_demand_checks += 1);
            edge.layer == crate::angular_meta::ngrx::object_registration::MAP_LAYER
                || edge.layer == crate::angular_meta::ngrx::object_actions::SWITCH_VALUE_LAYER
        });
        let value_bindings = if needs_value_bindings {
            self.object_member_value_bindings()
        } else {
            Vec::new()
        };
        let mut map_reducers = BTreeMap::new();

        for (asserting_file, edge) in &candidates {
            if edge.layer == crate::angular_meta::ngrx::object_actions::DISPATCH_LAYER
                && let Some(target) =
                    resolve_candidate_target(asserting_file, edge.object.file.as_deref())
                && self.has_object_member(&edge.object.name, &target)
            {
                action_authorities.insert((edge.object.name.clone(), target));
            } else if edge.layer == crate::angular_meta::ngrx::object_actions::REGISTRATION_LAYER
                && let Some(target) =
                    resolve_candidate_target(asserting_file, edge.object.file.as_deref())
                && self.has_reducer_declaration(&edge.object.name, &target)
                && exports_function(&target, &edge.object.name)
            {
                reducer_authorities.insert((edge.object.name.clone(), target));
            }
        }

        for (asserting_file, edge) in &candidates {
            if edge.layer != crate::angular_meta::ngrx::object_registration::MAP_LAYER {
                continue;
            }
            let Some(map_target) =
                resolve_candidate_target(asserting_file, edge.object.file.as_deref())
            else {
                continue;
            };
            let prefix = format!("{}.", edge.object.name);
            let mut reducers = Vec::new();
            for (member, member_file, value, value_file) in &value_bindings {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|s| s.ngrx_map_binding_visits += 1);
                if member_file != &map_target || !member.starts_with(&prefix) {
                    continue;
                }
                let Some(target) = resolve_candidate_target(member_file, Some(value_file)) else {
                    continue;
                };
                if self.has_reducer_declaration(value, &target) && exports_function(&target, value)
                {
                    reducer_authorities.insert((value.clone(), target.clone()));
                    reducers.push((value.clone(), target));
                }
            }
            if !reducers.is_empty() {
                map_reducers.insert(
                    (asserting_file.clone(), edge.object.name.clone(), map_target),
                    reducers,
                );
            }
        }

        let mut named_reexports = BTreeMap::new();
        for (asserting_file, mut edge) in candidates {
            if edge.layer == crate::angular_meta::ngrx::object_actions::DISPATCH_LAYER {
                let Some(target) =
                    resolve_candidate_target(&asserting_file, edge.object.file.as_deref())
                else {
                    continue;
                };
                if !action_authorities.contains(&(edge.object.name.clone(), target.clone())) {
                    continue;
                }
                edge.subject.file = Some(asserting_file.clone());
                edge.object.file = Some(target);
                edge.layer = "ngrx";
                self.insert_refined_edge(&asserting_file, edge);
                continue;
            }
            if edge.layer == crate::angular_meta::ngrx::object_actions::REGISTRATION_LAYER {
                let Some(target) =
                    resolve_candidate_target(&asserting_file, edge.object.file.as_deref())
                else {
                    continue;
                };
                if !reducer_authorities.contains(&(edge.object.name.clone(), target.clone())) {
                    continue;
                }
                edge.subject.file = Some(asserting_file.clone());
                edge.object.file = Some(target);
                edge.layer = "ngrx";
                self.insert_refined_edge(&asserting_file, edge);
                continue;
            }
            if edge.layer == crate::angular_meta::ngrx::object_registration::MAP_LAYER {
                let Some(map_target) =
                    resolve_candidate_target(&asserting_file, edge.object.file.as_deref())
                else {
                    continue;
                };
                let Some(reducers) = map_reducers.get(&(
                    asserting_file.clone(),
                    edge.object.name.clone(),
                    map_target,
                )) else {
                    continue;
                };
                for (name, target) in reducers {
                    let mut registration = edge.clone();
                    registration.object =
                        EntityRef::new("ngrx", "Reducer", name).with_file(target.clone());
                    registration.layer = "ngrx";
                    registration.subject.file = Some(asserting_file.clone());
                    self.insert_refined_edge(&asserting_file, registration);
                }
                continue;
            }
            if edge.layer == crate::angular_meta::ngrx::object_actions::SWITCH_VALUE_LAYER {
                let Some(value_target) =
                    resolve_candidate_target(&asserting_file, edge.subject.file.as_deref())
                else {
                    continue;
                };
                let actions: Vec<_> = value_bindings
                    .iter()
                    .filter(|(_, member_file, value, value_file)| {
                        #[cfg(test)]
                        crate::work_observations_af_perf_002::update(|s| {
                            s.ngrx_switch_binding_visits += 1
                        });
                        value == &edge.subject.name
                            && resolve_candidate_target(member_file, Some(value_file)).as_deref()
                                == Some(value_target.as_str())
                            && self.has_value_declaration(value, &value_target)
                    })
                    .filter(|(member, member_file, _, _)| {
                        action_authorities.contains(&(member.clone(), member_file.clone()))
                    })
                    .collect();
                let [action] = actions.as_slice() else {
                    continue;
                };
                let reducer_target = edge
                    .object
                    .file
                    .clone()
                    .unwrap_or_else(|| asserting_file.clone());
                if !reducer_authorities
                    .contains(&(edge.object.name.clone(), reducer_target.clone()))
                {
                    continue;
                }
                edge.subject =
                    EntityRef::new("ngrx", "Action", &action.0).with_file(action.1.clone());
                edge.object.file = Some(reducer_target);
                edge.layer = "ngrx";
                self.insert_refined_edge(&asserting_file, edge);
                continue;
            }
            if edge.layer == crate::angular_meta::ngrx::object_actions::SWITCH_LAYER {
                let Some(action_target) =
                    resolve_candidate_target(&asserting_file, edge.subject.file.as_deref())
                else {
                    continue;
                };
                let reducer_target = edge
                    .object
                    .file
                    .clone()
                    .unwrap_or_else(|| asserting_file.clone());
                if !action_authorities.contains(&(edge.subject.name.clone(), action_target.clone()))
                    || !reducer_authorities
                        .contains(&(edge.object.name.clone(), reducer_target.clone()))
                {
                    continue;
                }
                edge.subject.file = Some(action_target);
                edge.object.file = Some(reducer_target);
                edge.layer = "ngrx";
                self.insert_refined_edge(&asserting_file, edge);
                continue;
            }
            let imported_entity_is_subject =
                edge.relation == crate::layers::meta::semantic::SemanticRelation::TriggersReducer;
            let imported_entity = if imported_entity_is_subject {
                &edge.subject
            } else {
                &edge.object
            };
            let Some(module) = imported_entity.file.as_deref() else {
                continue;
            };
            let Some(import_target) = resolve_typescript_module(&asserting_file, module) else {
                continue;
            };
            let (target, original_name) = if self
                .has_exact_exported_declaration(imported_entity, &import_target)
            {
                (import_target, imported_entity.name.clone())
            } else {
                let reexport = named_reexports
                    .entry((import_target.clone(), imported_entity.name.clone()))
                    .or_insert_with(|| named_reexport(&import_target, &imported_entity.name))
                    .clone();
                let Some((next_module, original_name)) = reexport else {
                    continue;
                };
                let Some(target) = resolve_typescript_module(&import_target, &next_module) else {
                    continue;
                };
                let mut original = imported_entity.clone();
                original.name.clone_from(&original_name);
                if !self.has_exact_exported_declaration(&original, &target) {
                    continue;
                }
                (target, original_name)
            };
            if target == asserting_file {
                continue;
            }
            edge.subject.file = Some(asserting_file.clone());
            if imported_entity_is_subject {
                edge.subject.file = Some(target);
                edge.subject.name = original_name;
                edge.object
                    .file
                    .get_or_insert_with(|| asserting_file.clone());
            } else {
                edge.object.file = Some(target);
                edge.object.name = original_name;
            }
            edge.layer = "ngrx";
            self.insert_refined_edge(&asserting_file, edge);
        }
    }

    fn has_object_member(&self, name: &str, target: &str) -> bool {
        self.declarations_by_identity(
            crate::ir::typescript_object_members::DOMAIN,
            crate::ir::typescript_object_members::ENTITY_TYPE,
            name,
        )
        .iter()
        .filter(|declaration| declaration.file.as_deref() == Some(target))
        .count()
            == 1
    }

    fn object_member_value_bindings(&self) -> Vec<(String, String, String, String)> {
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|s| s.ngrx_binding_collections += 1);
        self.forward
            .values()
            .flatten()
            .filter(|stored| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|s| s.ngrx_binding_edge_visits += 1);
                stored.edge.layer == crate::ir::typescript_object_members::LAYER
                    && stored.edge.relation == SemanticRelation::ReferencesValue
            })
            .filter_map(|stored| {
                #[cfg(test)]
                if let (Some(subject), Some(object)) =
                    (&stored.edge.subject.file, &stored.edge.object.file)
                {
                    crate::work_observations_af_perf_002::update(|s| {
                        s.ngrx_binding_records += 1;
                        s.ngrx_binding_string_bytes += stored.edge.subject.name.len()
                            + subject.len()
                            + stored.edge.object.name.len()
                            + object.len();
                    });
                }
                Some((
                    stored.edge.subject.name.clone(),
                    stored.edge.subject.file.clone()?,
                    stored.edge.object.name.clone(),
                    stored.edge.object.file.clone()?,
                ))
            })
            .collect()
    }

    fn has_value_declaration(&self, name: &str, target: &str) -> bool {
        self.declarations_by_identity(
            crate::ir::typescript_object_members::DOMAIN,
            crate::ir::typescript_object_members::VALUE_ENTITY_TYPE,
            name,
        )
        .iter()
        .filter(|declaration| declaration.file.as_deref() == Some(target))
        .count()
            == 1
    }

    fn has_reducer_declaration(&self, name: &str, target: &str) -> bool {
        self.declarations_by_identity(
            crate::ir::semantic_projection::BUILTIN_DOMAIN,
            crate::ir::semantic_projection::METHOD_ENTITY_TYPE,
            name,
        )
        .iter()
        .filter(|declaration| declaration.file.as_deref() == Some(target))
        .count()
            == 1
    }

    fn has_exact_exported_declaration(
        &self,
        entity: &crate::layers::meta::semantic::EntityRef,
        target: &str,
    ) -> bool {
        self.declarations_by_identity(entity.domain, entity.entity_type, &entity.name)
            .iter()
            .filter(|declaration| declaration.file.as_deref() == Some(target))
            .count()
            == 1
            && exports_const(
                target,
                &entity.name,
                (matches!(entity.entity_type, "Selector" | "Action"))
                    .then(|| self.semantic_projection_source_hash(target))
                    .flatten(),
            )
    }

    fn insert_refined_edge(&mut self, asserting_file: &str, edge: SemanticEdge) {
        let subject = entity_key(&edge.subject);
        let object = entity_key(&edge.object);
        let key = EdgeKey::new(asserting_file, &edge);
        if !self.edge_set.insert(key.clone()) {
            return;
        }
        self.register_refined_entity(&edge.subject);
        self.register_refined_entity(&edge.object);
        self.edge_count += 1;
        self.file_edges
            .entry(asserting_file.to_string())
            .or_default()
            .push(key.clone());
        self.forward
            .entry(subject)
            .or_default()
            .push(StoredEdge::new(asserting_file, edge.clone()));
        self.reverse
            .entry(object)
            .or_default()
            .push(StoredEdge::new(asserting_file, edge));
        self.ngrx_refined_edges.push(key);
    }

    fn register_refined_entity(&mut self, entity: &EntityRef) {
        let Some(file) = entity.file.as_ref() else {
            return;
        };
        let key = entity_key(entity);
        let exists = self.has_physical_occurrence(&key, &entity.file);
        if exists {
            return;
        }
        let mut keys = Vec::new();
        self.register_entity(&key, entity.clone(), &mut keys);
        for key in keys {
            self.register_publisher_key(file, key);
        }
        self.ngrx_refined_entities.push((key, file.clone()));
    }

    fn drop_ngrx_refined_entities(&mut self) {
        for (key, file) in std::mem::take(&mut self.ngrx_refined_entities) {
            self.remove_physical_occurrence(&key, &file);
            self.remove_publisher_key(&file, &key);
            self.clean_name_membership(&key.2);
        }
    }
}

fn resolve_candidate_target(asserting_file: &str, module: Option<&str>) -> Option<String> {
    let module = module?;
    if module == asserting_file {
        Some(asserting_file.to_owned())
    } else {
        resolve_typescript_module(asserting_file, module)
    }
}

fn resolve_typescript_module(asserting_file: &str, module: &str) -> Option<String> {
    if !(module.starts_with("./") || module.starts_with("../")) {
        return None;
    }
    let parent = Path::new(asserting_file).parent()?;
    let mut written = parent.to_path_buf();
    for component in module.split('/') {
        match component {
            "." | "" => {}
            ".." => {
                if !written.pop() {
                    return None;
                }
            }
            part => written.push(part),
        }
    }
    let candidate = if written.extension().and_then(|suffix| suffix.to_str()) == Some("ts") {
        written
    } else {
        PathBuf::from(format!("{}.ts", written.to_string_lossy()))
    };
    candidate
        .canonicalize()
        .ok()
        .map(|path| crate::dictionary::path::canonical_identity_key(&path.to_string_lossy()))
}
