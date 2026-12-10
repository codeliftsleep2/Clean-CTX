use super::*;

#[test]
fn effect_output_refines_exact_written_action_returns() {
    let _serial = crate::protocol::handler_response_serial();
    let source = "import {createEffect as effect} from '@ngrx/effects'; import {map as project} from 'rxjs'; import {saveThing as save} from './actions'; export class Example { output = effect(() => this.actions.pipe(project(() => save()))); }";
    for (body, expected) in [
        (source.to_owned(), true),
        (format!("{source} export class Other {{ output = effect(() => this.actions.pipe(project(() => save()))); }}"), false),
        ("import * as effects from '@ngrx/effects'; import * as rx from 'rxjs/operators'; import * as actions from './actions'; export class Example { output = effects.createEffect(() => { return this.actions.pipe(rx.map(() => { return actions.saveThing(); })); }, { dispatch: true }); }".to_owned(), true),
        (source.replace("from 'rxjs'", "from './foreign'"), false),
        (
            source.replace(
                "project(() => save()))",
                "project(() => save())), {dispatch:false}",
            ),
            false,
        ),
        (
            source.replace("() => save()", "(save: () => unknown) => save()"),
            false,
        ),
        (
            source.replace("project(() => save()))", "project(() => save())), {dispatch:false, dispatch:true}"),
            false,
        ),
        (
            source.replace("() => save()", "() => { if (true) return save(); }"),
            false,
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        let action = root.path().join("actions.ts");
        let consumer = root.path().join("consumer.ts");
        std::fs::write(&action, ACTION).unwrap();
        std::fs::write(&consumer, body).unwrap();
        std::fs::write(
            root.path().join("foreign.ts"),
            "export const map = (value: unknown) => value;",
        )
        .unwrap();
        let state = state(root.path());
        publish(&state, root.path(), &action);
        publish(&state, root.path(), &consumer);
        let output: Vec<_> = edges(
            &state,
            root.path(),
            "ngrx",
            "Effect",
            "output",
            Some(&consumer),
        )
        .into_iter()
        .filter(|edge| edge["relation"] == "ProducesAction")
        .collect();
        assert_eq!(output.len(), usize::from(expected), "{output:?}");
        if let Some(edge) = output.first() {
            assert_eq!(edge["object"]["name"], "saveThing");
            assert_eq!(edge["object"]["file"], json!(action.to_string_lossy()));
        }
    }
}

#[test]
fn exact_action_operator_binding_controls_effect_and_reducer_refinement() {
    let _serial = crate::protocol::handler_response_serial();
    for (source, effect_expected, reducer_expected) in [
        (CONSUMER.to_owned(), true, true),
        (
            CONSUMER.replace(", createEffect", "").replace(
                "import { saveThing }",
                "import {createEffect} from './foreign'; import { saveThing }",
            ),
            false,
            true,
        ),
        (
            CONSUMER.replace(", createReducer", "").replace(
                "import { saveThing }",
                "import {createReducer} from './foreign'; import { saveThing }",
            ),
            true,
            false,
        ),
        (
            CONSUMER.replace("on(saveThing, state => state)", "wrap(on(saveThing, state => state))"),
            true,
            false,
        ),
        (
            CONSUMER
                .replace(", ofType", "")
                .replace("import { saveThing }", "import {ofType} from './foreign'; import { saveThing }"),
            false,
            true,
        ),
        (
            CONSUMER
                .replace(", on", "")
                .replace("import { saveThing }", "import type {on} from '@ngrx/store'; import { saveThing }"),
            true,
            false,
        ),
        (
            CONSUMER.replace(
                "() => this.actions.pipe(ofType(saveThing))",
                "() => { const ofType = (_: unknown) => 0; return this.actions.pipe(ofType(saveThing)); }",
            ),
            false,
            true,
        ),
    ] {
        let root = tempfile::tempdir().unwrap();
        let action = root.path().join("actions.ts");
        let consumer = root.path().join("consumer.ts");
        std::fs::write(&action, ACTION).unwrap();
        std::fs::write(&consumer, source).unwrap();
        std::fs::write(
            root.path().join("foreign.ts"),
            "export const ofType = (_: unknown) => 0; export const createEffect = ofType; export const createReducer = ofType;",
        )
        .unwrap();
        let state = state(root.path());
        publish(&state, root.path(), &action);
        publish(&state, root.path(), &consumer);
        let effect = edges(&state, root.path(), "ngrx", "Effect", "effect", Some(&consumer));
        let reducer = edges(&state, root.path(), "ngrx", "Action", "saveThing", Some(&action));
        let component = edges(&state, root.path(), "angular", "Component", "ProbeComponent", Some(&consumer));
        assert_eq!(effect.iter().any(|edge| edge["relation"] == "HandlesAction"), effect_expected, "{effect:?}");
        assert_eq!(reducer.iter().any(|edge| edge["relation"] == "TriggersReducer"), reducer_expected, "{reducer:?}");
        assert!(component.iter().any(|edge| edge["relation"] == "Dispatches"), "{component:?}");
    }
}
