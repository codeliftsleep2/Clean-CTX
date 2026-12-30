//! Operation-local Reactive Forms and Formly presentation evidence.
use super::{
    formly::{self, FormlyShape},
    reactive_forms::{self, ReactiveFormShape},
};
use crate::ir::typescript_value_import_binding::ValueImportIndex;
use crate::meta_util::LexicalRegions;
use std::cell::OnceCell;

#[cfg(feature = "angular")]
#[derive(Clone)]
pub(crate) struct InstalledWrittenProjection {
    pub(crate) owner: String,
    pub(crate) enrolled: [bool; 2],
    pub(crate) ngrx_enrolled: bool,
    pub(crate) plan: Option<std::sync::Arc<crate::semantic_intelligence::catalog::Plan<String>>>,
    pub(crate) dependencies: Vec<crate::layers::meta::semantic::SemanticDependency>,
}

#[cfg(feature = "angular")]
impl std::fmt::Debug for InstalledWrittenProjection {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("InstalledWrittenProjection")
            .field("owner", &self.owner)
            .field("enrolled", &self.enrolled)
            .field("ngrx_enrolled", &self.ngrx_enrolled)
            .field("has_plan", &self.plan.is_some())
            .field("dependencies", &self.dependencies)
            .finish()
    }
}

#[cfg(feature = "angular")]
impl InstalledWrittenProjection {
    pub(crate) fn current_plans(&self, owner: &str, current: Option<bool>) -> [Option<&crate::semantic_intelligence::catalog::Plan<String>>; 2] {
        let installed = self.enrolled.contains(&true).then(|| self.current_plan(owner, current)).flatten();
        self.enrolled.map(|enrolled| if enrolled { installed } else { Some(crate::semantic_intelligence::catalog::written_shapes::embedded_plan()) })
    }

    pub(crate) fn witnesses_current(&self) -> bool {
        use crate::layers::meta::semantic::SemanticDependency;
        if self.plan.is_none() {
            return false;
        }
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|counts| {
            counts.angular_written_projection_witness_checks += 1;
        });
        SemanticDependency::all_current(&self.dependencies)
    }

    fn current_plan(&self, owner: &str, current: Option<bool>) -> Option<&crate::semantic_intelligence::catalog::Plan<String>> {
        self.plan.as_deref().filter(|_| {
            crate::dictionary::path::canonical_identity_key(owner)
                == crate::dictionary::path::canonical_identity_key(&self.owner)
                && current.unwrap_or_else(|| self.witnesses_current())
        })
    }

    pub(crate) fn ngrx_profile(&self, owner: &str, current: Option<bool>) -> Option<&super::ngrx::factory_profile::Profile> {
        if self.ngrx_enrolled {
            self.current_plan(owner, current)?.ngrx_factory_profile()
        } else {
            Some(super::ngrx::factory_profile::profile())
        }
    }
}

/// Both extractors consume the same upstream tree, or one lazily acquired
/// presentation tree when the standalone entry point has no upstream capture.
pub(crate) struct FormShapeEvidence<'a, 'operation> {
    source: &'a str,
    regions: &'a LexicalRegions,
    upstream: Option<&'a tree_sitter::Tree>,
    imports: Option<&'operation ValueImportIndex<'a, 'a>>,
    reactive_profile: Option<&'operation reactive_forms::profile::Profile>,
    formly_profile: Option<&'operation formly::profile::Profile>,
    dependencies: Vec<crate::layers::meta::semantic::SemanticDependency>,
    fallback: OnceCell<Option<tree_sitter::Tree>>,
    reactive: Option<Option<ReactiveFormShape>>,
    formly: Option<Option<FormlyShape>>,
}

impl<'a, 'operation> FormShapeEvidence<'a, 'operation> {
    pub(crate) fn for_context(
        context: &crate::layers::meta::MetaLayerContext<'a>,
        imports: Option<&'operation ValueImportIndex<'a, 'a>>,
    ) -> Self {
        #[cfg(feature = "angular")]
        if let Some(roles) = context.installed_angular_roles
            && let Some(owner) = context.path.to_str().filter(|owner| roles.scope.admits(owner))
            && let Some(forms) = roles.written_shapes.as_ref()
        {
            return Self::from_installed(context, owner, forms, imports);
        }
        Self::new(context.source, context.lexical_regions, context.typescript_tree).with_imports(imports)
    }

    #[cfg(feature = "angular")]
    pub(crate) fn from_installed(
        context: &crate::layers::meta::MetaLayerContext<'a>,
        owner: &str,
        forms: &'operation InstalledWrittenProjection,
        imports: Option<&'operation ValueImportIndex<'a, 'a>>,
    ) -> Self {
        let [reactive, formly] = forms.current_plans(owner, context.written_shape_witnesses_current);
        let config = context.config.and_then(|config| config.meta_layers.get("angular"));
        let reactive = reactive.filter(|_| config.is_none_or(|config| config.reactive_forms.enabled));
        let formly = formly.filter(|_| config.is_none_or(|config| config.formly.enabled));
        let packages = [
            reactive.and_then(|plan| plan.form_shape_version_packages()[0]),
            formly.and_then(|plan| plan.form_shape_version_packages()[1]),
        ];
        let demanded: Vec<_> = packages.into_iter().flatten()
            .filter(|package| context.source.contains(package)).collect();
        let observed = if demanded.is_empty() {
            Default::default()
        } else {
            context.typescript_authority.filter(|authority| {
                authority.source.to_str().is_some_and(|source| {
                    crate::dictionary::path::canonical_identity_key(source)
                        == crate::dictionary::path::canonical_identity_key(owner)
                }) && authority.package_exports.iter().any(|package| {
                    demanded.contains(&package.name.as_str())
                        && package.direct_entries(&authority.source).next().is_some()
                })
            }).and_then(|authority| crate::semantic_intelligence::typescript::Operation::open(
                authority, context.source, crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION, None,
            ).ok()).map(|operation| crate::semantic_intelligence::typescript::source_package_versions(
                &operation, &demanded,
            )).unwrap_or_default()
        };
        let version = |index: usize| {
            packages[index].and_then(|package| observed.get(package))
                .and_then(Option::as_ref).map(|proof| proof.version)
        };
        let mut evidence = Self::new_with_profiles(
            context.source, context.lexical_regions, context.typescript_tree,
            reactive.and_then(|plan| plan.reactive_forms_profile_for(version(0))),
            formly.and_then(|plan| plan.formly_profile_for(version(1))),
        ).with_imports(imports);
        let witnesses: std::collections::BTreeSet<_> = observed.values().flatten()
            .flat_map(|proof| proof.witnesses()).collect();
        evidence.dependencies = witnesses.into_iter().map(|(path, hash)| {
            crate::layers::meta::semantic::SemanticDependency {
                file_path: path.to_string_lossy().into_owned(),
                source_hash: Some(hash.to_owned()),
            }
        }).collect();
        evidence
    }

    pub(crate) fn take_dependencies(&mut self) -> Vec<crate::layers::meta::semantic::SemanticDependency> {
        std::mem::take(&mut self.dependencies)
    }

    pub(crate) fn new(
        source: &'a str,
        regions: &'a LexicalRegions,
        upstream: Option<&'a tree_sitter::Tree>,
    ) -> Self {
        #[cfg(feature = "typescript")]
        {
            let plan = crate::semantic_intelligence::catalog::written_shapes::embedded_plan();
            Self::new_with_catalog(source, regions, upstream, Some(plan), Some(plan))
        }
        #[cfg(not(feature = "typescript"))]
        Self::new_with_profiles(
            source,
            regions,
            upstream,
            Some(reactive_forms::profile::profile()),
            Some(formly::profile::profile()),
        )
    }

    #[cfg(feature = "typescript")]
    pub(crate) fn new_with_catalog(
        source: &'a str,
        regions: &'a LexicalRegions,
        upstream: Option<&'a tree_sitter::Tree>,
        reactive: Option<&'operation crate::semantic_intelligence::catalog::Plan<String>>,
        formly: Option<&'operation crate::semantic_intelligence::catalog::Plan<String>>,
    ) -> Self {
        Self::new_with_profiles(
            source,
            regions,
            upstream,
            reactive.and_then(|plan| plan.reactive_forms_profile()),
            formly.and_then(|plan| plan.formly_profile()),
        )
    }

    /// Pin the chosen definitions before applicability or evidence acquisition.
    /// An unavailable selected definition cannot trigger embedded fallback.
    pub(super) fn new_with_profiles(
        source: &'a str,
        regions: &'a LexicalRegions,
        upstream: Option<&'a tree_sitter::Tree>,
        reactive_profile: Option<&'operation reactive_forms::profile::Profile>,
        formly_profile: Option<&'operation formly::profile::Profile>,
    ) -> Self {
        Self {
            source,
            regions,
            upstream,
            imports: None,
            reactive_profile,
            formly_profile,
            dependencies: Vec::new(),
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
            let shape = if let Some(profile) = self.reactive_profile.filter(|profile| {
                reactive_forms::potential_source(self.source, profile)
            }) {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|counts| {
                    counts.reactive_form_evaluations += 1
                });
                if let Some(tree) = self.upstream {
                    reactive_forms::extract_with_profile(
                        self.source,
                        self.regions,
                        Some(tree.root_node()),
                        self.imports,
                        profile,
                    )
                } else {
                    reactive_forms::extract_with_profile(self.source, self.regions, self.root(), None, profile)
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
            let shape = self.formly_profile.and_then(|profile| {
                let import_gated = formly::has_formly_import(self.source, self.regions, profile);
                if !import_gated && !formly::potential_typed_source(self.source, profile) {
                    return None;
                }
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|counts| {
                    counts.formly_evaluations += 1
                });
                formly::extract_with_profile(self.source, self.regions, import_gated, self.root(), profile)
            });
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
