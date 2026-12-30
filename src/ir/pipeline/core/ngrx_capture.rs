//! NgRx evidence collection from the existing TypeScript core capture.
use super::{CapturedNode, PassContext};
use crate::angular_meta::ngrx::{self, factory_profile::{self, Profile}};

pub(super) fn collect(
    state: &mut PassContext,
    source: &str,
    captures: &mut Vec<CapturedNode>,
) {
    #[cfg(feature = "angular")]
    let installed = state.installed_framework_roles.angular.as_ref()
        .filter(|roles| state.canonical_path.as_deref().is_some_and(|owner| roles.scope.admits(owner)))
        .and_then(|roles| roles.written_shapes.clone());
    #[cfg(feature = "angular")]
    let current = installed.as_ref().map(|installed| installed.witnesses_current());
    #[cfg(feature = "angular")]
    { state.installed_framework_roles.written_shape_witnesses_current = current; }
    #[cfg(feature = "angular")]
    let profile = match installed.as_ref() {
        Some(installed) => installed.ngrx_profile(state.canonical_path.as_deref().unwrap_or(""), current),
        None => Some(factory_profile::profile()),
    };
    #[cfg(not(feature = "angular"))]
    let profile = Some(factory_profile::profile());
    if let Some(profile) = profile {
        collect_with_profile(state, source, captures, profile);
    }
    captures.retain(|capture| {
        !capture.name.starts_with("ngrx.service.")
            && !capture.name.starts_with("ngrx.ctor.")
            && !capture.name.starts_with("ngrx.transition.")
            && !capture.name.starts_with("ngrx.legacy.")
            && !capture.name.starts_with("ngrx.selector.")
            && !capture.name.starts_with("ngrx.type.")
    });
}

fn collect_with_profile(state: &mut PassContext, source: &str, captures: &[CapturedNode], profile: &Profile) {
    state.ngrx_class_actions = ngrx::legacy::collect(source, captures, profile);
    state.ngrx_selector_declarations = ngrx::selector_declarations::collect(
        source,
        state.canonical_path.as_deref(),
        captures,
        state.typescript_tree.as_ref(),
        profile,
    );
    state.ngrx_action_type_bindings = ngrx::type_binding::collect(
        source,
        state.canonical_path.as_deref(),
        captures,
        &state.ngrx_class_actions,
        profile,
    );
    state.ngrx_legacy_discriminants = ngrx::discriminants::collect(
        source,
        state.canonical_path.as_deref(),
        captures,
        state.typescript_tree.as_ref(),
        profile,
    );
    state.ngrx_legacy_transitions = ngrx::transitions::collect(
        source,
        state.canonical_path.as_deref(),
        captures,
        &state.ngrx_action_type_bindings,
        profile,
    );
    state.ngrx_constructor_dispatches = ngrx::constructors::collect(
        source,
        state.canonical_path.as_deref(),
        captures,
        &state.ngrx_class_actions,
        &state.invocation_occurrences,
        profile,
    );
    state.ngrx_service_dispatches = ngrx::service_owners::collect(
        source,
        state.canonical_path.as_deref(),
        captures,
        &state.invocation_occurrences,
        &state.angular_initializers,
        &state.ngrx_constructor_dispatches,
        state.typescript_tree.as_ref(),
    );
}
