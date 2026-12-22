//! In-memory acquisition policy and compatibility coverage.
use super::TypeScriptAuthority;

/// In-memory acquisition policy receipt. Restored snapshots must go through
/// the existing compatibility path and cannot assert demand coverage here.
#[derive(Clone, Debug)]
pub(super) struct CapturedDemandScope {
    pub(super) generation: u32,
    pub(super) fields: Vec<String>,
    pub(super) apis: Vec<(String, String)>,
    pub(super) mapping_fields: Vec<String>,
    pub(super) arrow_fields: Vec<String>,
}

pub(crate) struct CaptureDemands<'a> {
    pub(crate) fields: &'a [&'a str],
    pub(crate) call_apis: &'a [(&'a str, &'a str)],
    pub(crate) mapping_fields: &'a [&'a str],
    pub(crate) arrow_fields: &'a [&'a str],
}

impl TypeScriptAuthority {
    pub(crate) fn has_acquisition_scope(&self) -> bool {
        self.demand_scope.is_some()
    }

    pub(in crate::ir::typescript_resolution) fn admits_mapping_field(&self, field: &str) -> bool {
        // Restored snapshots retain exact field-key and containment evidence;
        // only live capture scope may additionally certify a demanded selector.
        self.demand_scope.as_ref().is_none_or(|scope| {
            scope.mapping_fields.binary_search_by(|name| name.as_str().cmp(field)).is_ok()
        })
    }

    pub(in crate::ir::typescript_resolution) fn admits_arrow_field(&self, field: &str, expected: Option<&str>) -> bool {
        !field.is_empty() && expected.is_none_or(|expected| field == expected)
            && self.demand_scope.as_ref().map_or_else(
                || expected.is_some() || super::super::arrow_selection::legacy_demand_origin(field),
                |scope| scope.arrow_fields.binary_search_by(|name| name.as_str().cmp(field)).is_ok(),
            )
    }

    #[cfg(feature = "angular")]
    pub(crate) fn covers_mapping_acquisition(&self, generation: u32, fields: &[&str]) -> bool {
        self.demand_scope.as_ref().is_some_and(|scope| {
            scope.generation == generation && fields.iter().all(|field| {
                scope.mapping_fields.binary_search_by(|covered| covered.as_str().cmp(field)).is_ok()
            })
        })
    }

    #[cfg(feature = "angular")]
    pub(crate) fn covers_arrow_acquisition(&self, generation: u32, fields: &[&str]) -> bool {
        self.demand_scope.as_ref().is_some_and(|scope| {
            scope.generation == generation && fields.iter().all(|field| {
                scope.arrow_fields.binary_search_by(|covered| covered.as_str().cmp(field)).is_ok()
            })
        })
    }

    #[cfg(feature = "angular")]
    pub(crate) fn preserves_acquisition_of(&self, original: &Self) -> bool {
        original.demand_scope.as_ref().is_none_or(|original| {
            self.demand_scope.as_ref().is_some_and(|current| {
                current.generation == original.generation
                    && original.fields.iter().all(|field| current.fields.binary_search(field).is_ok())
                    && original.apis.iter().all(|api| current.apis.binary_search(api).is_ok())
                    && original.mapping_fields.iter().all(|field| current.mapping_fields.binary_search(field).is_ok())
                    && original.arrow_fields.iter().all(|field| current.arrow_fields.binary_search(field).is_ok())
            })
        })
    }

    #[cfg(feature = "angular")]
    pub(crate) fn covers_recapture_fields(&self, fields: &std::collections::BTreeSet<String>) -> bool {
        let generation = crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION;
        fields.iter().all(|field| self.covers_acquisition(generation, &[field.as_str()], &[]))
    }

    /// Coverage of acquisition policy, independent of the proof result for
    /// any occurrence or claim inside that scope.
    pub(crate) fn covers_acquisition(
        &self,
        generation: u32,
        fields: &[&str],
        apis: &[(&str, &str)],
    ) -> bool {
        self.demand_scope.as_ref().is_some_and(|scope| {
            scope.generation == generation
                && fields.iter().all(|field| {
                    scope
                        .fields
                        .binary_search_by(|stored| stored.as_str().cmp(field))
                        .is_ok()
                })
                && apis.iter().all(|api| {
                    scope
                        .apis
                        .binary_search_by(|(package, export)| {
                            (package.as_str(), export.as_str()).cmp(api)
                        })
                        .is_ok()
                })
        })
    }

}
