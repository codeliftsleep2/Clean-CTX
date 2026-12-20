//! Operation-local Reactive Forms and Formly presentation evidence.
use super::{
    formly::{self, FormlyShape},
    reactive_forms::{self, ReactiveFormShape},
};
use crate::ir::typescript_value_import_binding::ValueImportIndex;
use crate::meta_util::LexicalRegions;
use std::cell::OnceCell;

/// Both extractors consume the same upstream tree, or one lazily acquired
/// presentation tree when the standalone entry point has no upstream capture.
pub(crate) struct FormShapeEvidence<'a, 'operation> {
    source: &'a str,
    regions: &'a LexicalRegions,
    upstream: Option<&'a tree_sitter::Tree>,
    imports: Option<&'operation ValueImportIndex<'a, 'a>>,
    fallback: OnceCell<Option<tree_sitter::Tree>>,
    reactive: Option<Option<ReactiveFormShape>>,
    formly: Option<Option<FormlyShape>>,
}

impl<'a, 'operation> FormShapeEvidence<'a, 'operation> {
    pub(crate) fn new(
        source: &'a str,
        regions: &'a LexicalRegions,
        upstream: Option<&'a tree_sitter::Tree>,
    ) -> Self {
        Self {
            source,
            regions,
            upstream,
            imports: None,
            fallback: OnceCell::new(),
            reactive: None,
            formly: None,
        }
    }

    pub(crate) fn with_imports(
        mut self,
        imports: Option<&'operation ValueImportIndex<'a, 'a>>,
    ) -> Self {
        self.imports = imports;
        self
    }

    fn root(&self) -> Option<tree_sitter::Node<'_>> {
        if let Some(tree) = self.upstream {
            return Some(tree.root_node());
        }
        self.fallback
            .get_or_init(|| {
                let mut parser = tree_sitter::Parser::new();
                parser
                    .set_language(&crate::compression::language::safe_typescript_language()?)
                    .ok()?;
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|counts| {
                    counts.form_shape_parses += 1
                });
                parser.parse(self.source, None)
            })
            .as_ref()
            .map(tree_sitter::Tree::root_node)
    }

    pub(crate) fn reactive(&mut self) -> Option<&ReactiveFormShape> {
        if self.reactive.is_none() {
            let shape = if reactive_forms::potential_source(self.source) {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|counts| {
                    counts.reactive_form_evaluations += 1
                });
                if let Some(tree) = self.upstream {
                    reactive_forms::extract_with_root(
                        self.source,
                        self.regions,
                        Some(tree.root_node()),
                        self.imports,
                    )
                } else {
                    reactive_forms::extract_with_root(self.source, self.regions, self.root(), None)
                }
            } else {
                None
            };
            self.reactive = Some(shape);
        }
        self.reactive.as_ref().and_then(Option::as_ref)
    }

    pub(crate) fn formly(&mut self) -> Option<&FormlyShape> {
        if self.formly.is_none() {
            let import_gated = formly::has_formly_import(self.source, self.regions);
            let shape = if import_gated || formly::potential_typed_source(self.source) {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|counts| {
                    counts.formly_evaluations += 1
                });
                formly::extract_with_root(self.source, self.regions, import_gated, self.root())
            } else {
                None
            };
            self.formly = Some(shape);
        }
        self.formly.as_ref().and_then(Option::as_ref)
    }

    pub(crate) fn take_reactive(&mut self) -> Option<ReactiveFormShape> {
        let _ = self.reactive();
        self.reactive.as_mut().and_then(Option::take)
    }

    pub(crate) fn take_formly(&mut self) -> Option<FormlyShape> {
        let _ = self.formly();
        self.formly.as_mut().and_then(Option::take)
    }
}
