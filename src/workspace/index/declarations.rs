//! Domain-neutral declaration-authority queries.
use super::{EntityKey, WorkspaceIndex, identity_key};
use crate::layers::meta::semantic::EntityRef;

impl WorkspaceIndex {
    pub(super) fn register_declaration(
        &mut self,
        file_path: &str,
        key: &EntityKey,
        entity: EntityRef,
    ) {
        let occurrences = self.declarations.entry(key.clone()).or_default();
        if !occurrences.iter().any(|occurrence| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|s| s.declaration_comparisons[0] += 1);
            occurrence.file == entity.file
        }) {
            occurrences.push(entity);
        }
        let keys = self
            .file_declarations
            .entry(file_path.to_string())
            .or_default();
        if !keys.iter().any(|existing| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|s| s.declaration_comparisons[1] += 1);
            existing == key
        }) {
            keys.push(key.clone());
        }
    }

    pub(super) fn remove_declarations_in_file(&mut self, file_path: &str) {
        let Some(keys) = self.file_declarations.remove(file_path) else {
            return;
        };
        for key in keys {
            if let Some(occurrences) = self.declarations.get_mut(&key) {
                occurrences.retain(|entity| entity.file.as_deref() != Some(file_path));
                if occurrences.is_empty() {
                    self.declarations.remove(&key);
                }
            }
        }
    }

    /// Source-proven declaration occurrences matching one semantic identity.
    // Internal architectural oracle pending separate public-query review.
    #[allow(dead_code)]
    pub(crate) fn declarations_by_identity(
        &self,
        domain: &str,
        entity_type: &str,
        name: &str,
    ) -> Vec<&EntityRef> {
        self.declarations
            .get(&identity_key(domain, entity_type, name))
            .map(|occurrences| occurrences.iter().collect())
            .unwrap_or_default()
    }

    pub(crate) fn has_declaration_in_file(
        &self,
        domain: &str,
        entity_type: &str,
        name: &str,
        file: &str,
    ) -> bool {
        self.declarations
            .get(&identity_key(domain, entity_type, name))
            .is_some_and(|items| items.iter().any(|item| item.file.as_deref() == Some(file)))
    }

    /// Source-proven declarations matching a name, never relationship endpoints.
    pub fn declarations_by_name(&self, name: &str) -> Vec<&EntityRef> {
        self.declarations_by_name_in_scope(name, None)
    }

    /// Workspace-scoped source-proven declarations matching a name.
    pub fn declarations_by_name_in_workspace(
        &self,
        name: &str,
        scope: &super::WorkspaceScope,
    ) -> Vec<&EntityRef> {
        self.declarations_by_name_in_scope(name, Some(scope))
    }

    fn declarations_by_name_in_scope(
        &self,
        name: &str,
        scope: Option<&super::WorkspaceScope>,
    ) -> Vec<&EntityRef> {
        let Some(keys) = self.name_index.get(name) else {
            return Vec::new();
        };
        let mut declarations = Vec::new();
        for key in keys {
            if let Some(occurrences) = self.declarations.get(key) {
                declarations.extend(
                    occurrences
                        .iter()
                        .filter(|entity| super::entity_occurrence_admitted(entity, scope)),
                );
            }
        }
        declarations.sort_by(|a, b| {
            (&a.domain, &a.entity_type, &a.name, &a.file).cmp(&(
                &b.domain,
                &b.entity_type,
                &b.name,
                &b.file,
            ))
        });
        declarations
    }

    /// Source-proven declarations in one file, separate from relationship endpoints.
    pub(crate) fn declaration_names_in_file<'a>(
        &'a self,
        file_path: &'a str,
        domain: &'a str,
        entity_type: &'a str,
    ) -> impl Iterator<Item = &'a str> {
        self.file_declarations
            .get(file_path)
            .into_iter()
            .flatten()
            .filter(move |key| {
                key.0 == domain
                    && key.1 == entity_type
                    && self.declarations.get(*key).is_some_and(|occurrences| {
                        occurrences.iter().any(|item| item.file.as_deref() == Some(file_path))
                    })
            })
            .map(|key| key.2.as_str())
    }

    /// Source-proven declarations in one file, separate from relationship endpoints.
    pub(crate) fn declarations_in_file(&self, file_path: &str) -> Vec<&EntityRef> {
        let Some(keys) = self.file_declarations.get(file_path) else {
            return Vec::new();
        };
        let mut declarations = Vec::new();
        for key in keys {
            if let Some(occurrences) = self.declarations.get(key) {
                declarations.extend(
                    occurrences
                        .iter()
                        .filter(|entity| entity.file.as_deref() == Some(file_path)),
                );
            }
        }
        declarations.sort_by(|a, b| {
            (&a.domain, &a.entity_type, &a.name, &a.file).cmp(&(
                &b.domain,
                &b.entity_type,
                &b.name,
                &b.file,
            ))
        });
        declarations
    }
}
