use super::*;
use crate::semantic_intelligence::catalog::{Plan, written_shapes::embedded_ngrx_package};
use std::num::NonZeroUsize;

#[test]
fn issue_192_ngrx_written_shape_uses_one_compiled_revision() {
    let mut package = embedded_ngrx_package();
    let mut rows: serde_json::Value = serde_json::from_str(&package.rules[0].claim).unwrap();
    for row in rows.as_array_mut().unwrap() {
        match row["role"].as_str().unwrap() {
            "action" => row["name"] = "defineAction".into(),
            "feature" => row["feature_name_property"] = "featureKey".into(),
            "legacy_action" => row["discriminant"] = "kind".into(),
            "dispatch_method" => row["name"] = "send".into(),
            "effect" => {
                row["effect_chain"]["service_operators"] = serde_json::json!(["mergeMap", "switchMap"]);
                row["effect_chain"]["error_operator"] = "recover".into();
                row["effect_chain"]["error_wrapper"] = "emit".into();
                row["effect_options"]["emitActions"] = "dispatch_enabled".into();
                row["effect_options"].as_object_mut().unwrap().remove("dispatch");
            }
            _ => {}
        }
    }
    package.revision = 2;
    package.descriptors[0].revision = 2;
    package.rules[0].descriptor_revision = 2;
    package.rules[0].claim = rows.to_string();
    let mut invalid = package.clone();
    let mut alternate = rows.as_array().unwrap().iter()
        .find(|row| row["role"] == "effect").unwrap().clone();
    alternate["name"] = "alternateEffect".into();
    let alternate_fields = alternate.as_object_mut().unwrap();
    alternate_fields.remove("written");
    alternate_fields.remove("effect_chain");
    let mut native_only = rows.clone();
    native_only.as_array_mut().unwrap().push(alternate.clone());
    let mut allowed = package.clone();
    allowed.rules[0].claim = native_only.to_string();
    assert!(Plan::compile([allowed], NonZeroUsize::MIN, NonZeroUsize::MIN, |claim| Some(claim.to_owned())).is_ok());
    alternate["effect_options"]["secondDispatchFlag"] = "dispatch_enabled".into();
    rows.as_array_mut().unwrap().push(alternate);
    invalid.rules[0].claim = rows.to_string();
    assert!(Plan::compile([invalid], NonZeroUsize::MIN, NonZeroUsize::MIN, |claim| Some(claim.to_owned())).is_err());
    let plan = Plan::compile([package], NonZeroUsize::MIN, NonZeroUsize::MIN, |claim| Some(claim.to_owned())).unwrap();
    #[cfg(feature = "angular")]
    assert_ne!(
        plan.ngrx_factory_revision().unwrap().digest,
        crate::semantic_intelligence::catalog::written_shapes::embedded_ngrx_plan()
            .ngrx_factory_revision().unwrap().digest,
    );
    let source = "import { defineAction, createFeature } from '@ngrx/store';\n\
        const old = createAction('[Old] Action');\n\
        const next = defineAction('[New] Action');\n\
        const feature = createFeature({featureKey: 'next', name: 'legacy'});\n\
        store.dispatch({type: OLD_TYPE});\n\
        store.send({kind: NEXT_KIND});\n\
        const load = createEffect(() => stream.pipe(mergeMap(() => svc.next()),\n\
            switchMap(() => svc.old()), catchError(err => of(oldFailure(err))),\n\
            recover(err => emit(nextFailure(err)))));";
    let regions = crate::meta_util::LexicalRegions::new(source);
    let (baseline, baseline_sites) = extract_ngrx_shape_with_sites(source, Fidelity::High, &regions).unwrap();
    let (revised, revised_sites) = extract_ngrx_shape_with_profile(source, &regions, plan.ngrx_factory_profile().unwrap()).unwrap();
    assert_eq!(baseline.actions.len(), 1);
    assert_eq!(baseline.actions[0].name, "old");
    assert_eq!(baseline.feature_name.as_deref(), Some("legacy"));
    assert_eq!(baseline.dispatch_sites[0].action_name, "OLD_TYPE");
    assert_eq!(baseline_sites, [source.find("store.dispatch(").unwrap()]);
    assert_eq!(baseline.effects[0].service_call.as_deref(), Some("svc.old"));
    assert_eq!(baseline.effects[0].failure_action.as_deref(), Some("oldFailure"));
    assert_eq!(revised.actions.len(), 1);
    assert_eq!(revised.actions[0].name, "next");
    assert_eq!(revised.feature_name.as_deref(), Some("next"));
    assert_eq!(revised.dispatch_sites[0].action_name, "NEXT_KIND");
    assert_eq!(revised_sites, [source.find("store.send(").unwrap()]);
    assert_eq!(revised.effects[0].service_call.as_deref(), Some("svc.next"));
    assert_eq!(revised.effects[0].failure_action.as_deref(), Some("nextFailure"));

    #[cfg(feature = "angular")]
    {
        use crate::angular_meta::ngrx::{action_imports::refine_candidates, factory_profile::Profile};
        use crate::ir::typescript_value_import_binding::ValueImportIndex;
        use crate::layers::meta::semantic::SemanticRelation;

        let source = "import { createAction, defineAction } from '@ngrx/store';\n\
            import { createEffect } from '@ngrx/effects'; import { map } from 'rxjs';\n\
            const old = createAction('[Old] Action'); const next = defineAction('[New] Action');\n\
            const oldEffect = createEffect(() => stream.pipe(map(() => old())), {dispatch: true});\n\
            const nextEffect = createEffect(() => stream.pipe(map(() => next())), {emitActions: true});";
        let owner = "/fixture/effects.ts";
        let tree = crate::angular_meta::ngrx::object_registration::parse(source).unwrap();
        let imports = ValueImportIndex::new(owner, source, tree.root_node());
        let project = |profile: &Profile| {
            refine_candidates(owner, source, Vec::new(), &[], Some(&tree), Some(&imports), profile)
                .into_iter().filter(|edge| edge.relation == SemanticRelation::ProducesAction)
                .map(|edge| (edge.subject.name, edge.object.name)).collect::<Vec<_>>()
        };
        assert_eq!(project(crate::angular_meta::ngrx::factory_profile::profile()),
            [("oldEffect".to_owned(), "old".to_owned())]);
        assert_eq!(project(plan.ngrx_factory_profile().unwrap()),
            [("nextEffect".to_owned(), "next".to_owned())]);

        let source = "function reduce(action: unknown) { switch (action.kind) { case NEXT_KIND: return; } }";
        let tree = crate::angular_meta::ngrx::object_registration::parse(source).unwrap();
        let detects = |profile: &Profile| {
            crate::angular_meta::ngrx::discriminants::has_switch_handlers(source, tree.root_node(), profile)
        };
        assert!(!detects(crate::angular_meta::ngrx::factory_profile::profile()));
        assert!(detects(plan.ngrx_factory_profile().unwrap()));
    }
}
