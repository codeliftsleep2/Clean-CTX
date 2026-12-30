//! Existing Angular applicability, retained separately from owned evaluation.
use crate::angular_meta::form_shapes::FormShapeEvidence;
use crate::angular_meta::ngrx::{discriminants, factory_profile::{self, Profile}};
use crate::compression::Fidelity;
use crate::ir::typescript_value_import_binding::ValueImportIndex;

pub(super) fn operation_imports<'a>(
    context: &super::MetaLayerContext<'a>,
) -> Option<ValueImportIndex<'a, 'a>> {
    let source_id = context
        .invocation_evidence
        .map(|view| view.source_id())
        .or_else(|| context.path.to_str())
        .unwrap_or("<memory>");
    context
        .typescript_tree
        .map(|tree| ValueImportIndex::new(source_id, context.source, tree.root_node()))
}

fn applies<'a, 'operation>(
    context: &super::MetaLayerContext<'a>,
    imports: Option<&'operation ValueImportIndex<'a, 'a>>,
    forms: Option<FormShapeEvidence<'a, 'operation>>,
    ngrx: Option<&Profile>,
) -> Option<(bool, FormShapeEvidence<'a, 'operation>, Option<bool>)> {
    let meta_config = context
        .config
        .and_then(|config| config.meta_layers.get("angular"));
    if meta_config.is_some_and(|config| !config.enabled) {
        return None;
    }
    let is_angular = crate::angular_meta::detect::is_angular_file_with_regions(
        context.source,
        context.lexical_regions,
    );
    #[cfg(feature = "typescript")]
    let is_angular = is_angular
        || context.typescript_authority.is_some_and(|authority| {
            crate::angular_meta::class_role_authority::has_class_role(authority)
                || crate::angular_meta::functional_authority::has_role(authority)
                || crate::angular_meta::application_config_providers::has_owner(authority)
                || crate::angular_meta::bootstrap_references::has_call(authority)
                || crate::angular_meta::config_composition::has_owner(authority)
        });
    let testing_enabled = meta_config
        .map(|config| config.testing.enabled)
        .unwrap_or(true);
    let reactive_forms_enabled = meta_config
        .map(|config| config.reactive_forms.enabled)
        .unwrap_or(true);
    let formly_enabled = meta_config
        .map(|config| config.formly.enabled)
        .unwrap_or(true);
    let mut forms = forms.unwrap_or_else(|| FormShapeEvidence::for_context(context, imports));
    let mut testing_relevance = None;
    let applicable = is_angular
        || crate::angular_meta::rx::has_rx_context_imports(context.source)
        || ngrx.is_some_and(|profile| {
            profile.detects(context.source)
                || discriminants::has_switch_action_type_handlers(context.source, context.typescript_tree, profile)
        })
        || crate::angular_meta::signals::has_signal_imports(context.source)
        || reactive_forms_enabled && forms.reactive().is_some()
        || formly_enabled && forms.formly().is_some()
        || crate::angular_meta::routing::has_router_imports(context.source)
        || testing_enabled && {
            let relevant = crate::angular_meta::testing::is_testing_source(context.source, context.path);
            testing_relevance = Some(relevant);
            relevant
        };
    applicable.then_some((is_angular, forms, testing_relevance))
}

pub(super) fn ngrx_profile<'a>(context: &super::MetaLayerContext<'a>) -> Option<&'a Profile> {
    let owner = context.path.to_str().unwrap_or("");
    match context.installed_angular_roles
        .filter(|roles| roles.scope.admits(owner))
        .and_then(|roles| roles.written_shapes.as_ref()) {
        Some(plans) => plans.ngrx_profile(owner, context.written_shape_witnesses_current),
        None => Some(factory_profile::profile()),
    }
}

pub(super) fn evaluate_if_applicable(
    layer_name: &'static str,
    context: &super::MetaLayerContext<'_>,
) -> Option<super::MetaLayerOwnedEvaluation> {
    let imports = operation_imports(context);
    let ngrx = ngrx_profile(context);
    applies(context, imports.as_ref(), None, ngrx).map(|(is_angular, forms, testing_relevance)| {
        super::angular_semantic::evaluate_owned(
            layer_name,
            context,
            Some(is_angular),
            Some(forms),
            imports.as_ref(),
            ngrx,
            testing_relevance,
        )
    })
}

/// Rebind only producer applicability on decoded source; no semantic evaluation.
#[cfg(feature = "typescript")]
pub(crate) fn registrations_apply(
    source: &str,
    path: &std::path::Path,
    fidelity: Fidelity,
    config: &crate::config::CleanCtxConfig,
    authority: &crate::ir::typescript_resolution::TypeScriptAuthority,
    #[cfg(feature = "angular")] installed_forms: Option<&crate::angular_meta::form_shapes::InstalledWrittenProjection>,
) -> bool {
    if !super::resolver_registrations::enabled(config) {
        return false;
    }
    let regions = crate::meta_util::LexicalRegions::new(source);
    let mut context =
        super::MetaLayerContext::new(source, path, &[], &[], fidelity, Some(config), &regions);
    context.typescript_authority = Some(authority);
    context.written_shape_witnesses_current = installed_forms.map(|plans| plans.witnesses_current());
    #[cfg(feature = "angular")]
    let forms = installed_forms.map(|forms| {
        FormShapeEvidence::from_installed(&context, path.to_str().unwrap_or(""), forms, None)
    });
    #[cfg(not(feature = "angular"))]
    let forms = None;
    let ngrx = match installed_forms {
        Some(plans) => plans.ngrx_profile(path.to_str().unwrap_or(""), context.written_shape_witnesses_current),
        None => Some(factory_profile::profile()),
    };
    applies(&context, None, forms, ngrx).is_some()
}
