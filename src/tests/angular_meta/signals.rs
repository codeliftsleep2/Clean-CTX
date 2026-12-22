// src/tests/angular_meta/signals.rs
//
// Unit tests for the Signals Meta-Layer (Phase 3 of the Angular
// Ecosystem Deepening).

use crate::angular_meta::phi::PhiMarker;
use crate::angular_meta::signals::{
    SignalKind, expand_phi, expand_phi_in_line, extract_signal_shape, has_signal_imports,
};
use crate::compression::Fidelity;

// ── Import gate ────────────────────────────────────────────────────

#[test]
fn detects_signal_imports() {
    let src = "import { signal } from '@angular/core';";
    assert!(has_signal_imports(src));
}

#[test]
fn detects_computed_imports() {
    let src = "import { computed } from '@angular/core';";
    assert!(has_signal_imports(src));
}

#[test]
fn interop_export_requires_its_configured_module_in_the_import_gate() {
    assert!(!has_signal_imports("import { toSignal } from '@angular/core';"));
    assert!(has_signal_imports("import { toSignal } from '@angular/core/rxjs-interop';"));
}

#[test]
fn exact_signal_imports_cover_core_and_interop_as_a_group() {
    let source = r#"
import {signal as state, effect as watch, linkedSignal as linked} from '@angular/core';
import * as core from '@angular/core';
import * as interop from '@angular/core/rxjs-interop';
import {computed} from './foreign';
import type {toObservable} from '@angular/core/rxjs-interop';
const value = state<Map<string, number>>(new Map());
const derived = core.computed(() => value());
const linkedValue = linked(() => derived());
const fromStream = interop.toSignal(stream);
const stream = interop.toObservable(value);
const lookalike = computed(() => 0);
const typeOnly = toObservable(value);
const wrongModule = core.toSignal(stream);
function shadow(state: (n: number) => number) { const hidden = state(0); }
class Example {
  constructor() { this.watcher = watch(() => value()); core.effect(() => value()); this.notRegistration = state(0); }
}
"#;
    crate::work_observations_af_perf_002::reset();
    let shape = extract_signal_shape(source, Fidelity::High).unwrap();
    assert_eq!(
        crate::work_observations_af_perf_002::snapshot().typescript_value_import_index_builds,
        1
    );
    let (capture, tree) = crate::ir::invocation_evidence::collect_typescript_source_with_tree(source).unwrap();
    let view = capture.view(capture.source_id(), source).unwrap();
    let imports = crate::ir::typescript_value_import_binding::ValueImportIndex::new(view.source_id(), source, tree.root_node());
    crate::work_observations_af_perf_002::reset();
    let retained = super::extract_signal_shape_with_tree(source, Some(&tree), Some(&imports), Some(&view)).unwrap();
    assert_eq!(retained.render(Fidelity::High), shape.render(Fidelity::High));
    assert_eq!(crate::work_observations_af_perf_002::snapshot().typescript_value_import_index_builds, 0);
    let lookups = crate::work_observations_af_perf_002::snapshot().angular_signal_call_node_lookups;
    assert!(lookups > 0 && lookups < view.occurrences().len());
    let expanded = format!("{source}\n{}", "core.unrelated();\n".repeat(32));
    let (capture, expanded_tree) = crate::ir::invocation_evidence::collect_typescript_source_with_tree(&expanded).unwrap();
    let expanded_view = capture.view(capture.source_id(), &expanded).unwrap();
    let expanded_imports = crate::ir::typescript_value_import_binding::ValueImportIndex::new(expanded_view.source_id(), &expanded, expanded_tree.root_node());
    crate::work_observations_af_perf_002::reset();
    let expanded_shape = super::extract_signal_shape_with_tree(&expanded, Some(&expanded_tree), Some(&expanded_imports), Some(&expanded_view)).unwrap();
    assert_eq!(expanded_shape.render(Fidelity::High), shape.render(Fidelity::High));
    assert_eq!(crate::work_observations_af_perf_002::snapshot().angular_signal_call_node_lookups, lookups);
    assert!(!view.borrows_source(&expanded));
    let facts: Vec<_> = shape
        .signals
        .iter()
        .map(|signal| (signal.name.as_str(), signal.kind))
        .collect();
    assert_eq!(
        facts,
        [
            ("value", SignalKind::Signal),
            ("derived", SignalKind::Computed),
            ("linkedValue", SignalKind::LinkedSignal),
            ("fromStream", SignalKind::ToSignal),
            ("stream", SignalKind::ToObservable),
            ("watcher", SignalKind::SignalEffect),
            ("?", SignalKind::SignalEffect),
        ]
    );
    assert_eq!(
        shape.signals[0].type_param.as_deref(),
        Some("Map<string, number>")
    );
}

#[test]
fn rejects_non_signal_imports() {
    let src = "import { Component } from '@angular/core';";
    assert!(!has_signal_imports(src));
}

// ── Signal extraction ──────────────────────────────────────────────

#[test]
fn signal_extraction_does_not_use_legacy_prefix_membership_scans() {
    let source = r#"
import { signal, computed, effect } from '@angular/core';
const count = signal(0);
const doubled = computed(() => count() * 2);
effect(() => console.log(doubled()));
"#;
    crate::meta_util::reset_legacy_membership_call_count();

    let shape = extract_signal_shape(source, Fidelity::High).expect("signal shape");

    assert_eq!(shape.signals.len(), 3);
    assert_eq!(
        crate::meta_util::legacy_membership_call_count(),
        0,
        "signal extraction must query a reusable lexical index"
    );
}

#[test]
fn extracts_signal_declaration() {
    let src = r#"
import { signal } from '@angular/core';

export class UserComponent {
  count = signal(0);
}
"#;
    let shape = extract_signal_shape(src, Fidelity::Medium).expect("should detect signals");
    assert_eq!(shape.signals.len(), 1);
    assert_eq!(shape.signals[0].name, "count");
    assert_eq!(shape.signals[0].kind, SignalKind::Signal);
}

#[test]
fn extracts_signal_with_type_param() {
    let src = r#"
import { signal } from '@angular/core';

export class UserComponent {
  firstName = signal<string>('John');
}
"#;
    let shape = extract_signal_shape(src, Fidelity::Medium).expect("should detect signals");
    assert_eq!(shape.signals.len(), 1);
    assert_eq!(shape.signals[0].name, "firstName");
    assert_eq!(shape.signals[0].type_param.as_deref(), Some("string"));
}

#[test]
fn extracts_typed_signal_field_name() {
    let src = r#"
import { signal, WritableSignal } from '@angular/core';

export class UserComponent {
  count: WritableSignal<number> = signal(0);
}
"#;
    let shape = extract_signal_shape(src, Fidelity::Medium).expect("should detect signals");
    assert_eq!(shape.signals.len(), 1);
    assert_eq!(shape.signals[0].name, "count");
    assert_eq!(shape.signals[0].kind, SignalKind::Signal);
}

#[test]
fn extracts_computed_signal() {
    let src = r#"
import { computed, signal } from '@angular/core';

export class UserComponent {
  firstName = signal('John');
  fullName = computed(() => this.firstName());
}
"#;
    let shape = extract_signal_shape(src, Fidelity::Medium).expect("should detect signals");
    assert_eq!(shape.signals.len(), 2);
    assert_eq!(shape.signals[0].kind, SignalKind::Signal);
    assert_eq!(shape.signals[1].kind, SignalKind::Computed);
    assert_eq!(shape.signals[1].name, "fullName");
}

// ── Round-9 audit: partial-identifier guard ─────────────────────────
//
// The extractor patterns are partial identifiers (`= signal`, `= computed`,
// `= toSignal`, etc.). Without a next-char guard, `= signalName(` or
// `= computedTotal(` (longer identifiers that merely START with the
// pattern) would be falsely captured as signal declarations. A genuine
// signal call is followed by `(` or `<` (the generic type-parameterized
// form).

#[test]
fn does_not_match_longer_identifiers() {
    let src = r#"
import { signal, computed } from '@angular/core';

export class UserComponent {
  signalName = 'not a signal';       // longer identifier, not a signal call
  computedTotal = 42;                // longer identifier, not a signal call
  realSignal = signal(0);            // genuine signal() call
}
"#;
    let shape = extract_signal_shape(src, Fidelity::Medium).expect("should detect signals");
    // Only the genuine `signal(0)` should be captured — `signalName` and
    // `computedTotal` are just identifiers that start with the pattern.
    assert_eq!(
        shape.signals.len(),
        1,
        "only the genuine signal() should be captured, got: {:?}",
        shape.signals
    );
    assert_eq!(shape.signals[0].name, "realSignal");
    assert_eq!(shape.signals[0].kind, SignalKind::Signal);
}

#[test]
fn extracts_effect_registration() {
    let src = r#"
import { effect, signal } from '@angular/core';

export class UserComponent {
  count = signal(0);

  constructor() {
    effect(() => {
      console.log('Count:', this.count());
    });
  }
}
"#;
    let shape = extract_signal_shape(src, Fidelity::Medium).expect("should detect signals");
    assert_eq!(shape.signals.len(), 2);
    assert_eq!(shape.signals[0].kind, SignalKind::Signal);
    assert_eq!(shape.signals[1].kind, SignalKind::SignalEffect);
}

// ── Round-7 audit: named effect() assignments ──────────────────────
//
// `this.logEffect = effect(...)` must capture the assignment LHS as the
// marker name. The old token-split hit the trailing `=` and rendered
// `Φsig-effect:?` — the doc comment promised the name but the code
// didn't skip the `=` token.

#[test]
fn extracts_named_effect_assignment() {
    let src = r#"
import { effect, signal } from '@angular/core';

export class UserComponent {
  count = signal(0);

  constructor() {
    this.logEffect = effect(() => {
      console.log('Count:', this.count());
    });
  }
}
"#;
    let shape = extract_signal_shape(src, Fidelity::Medium).expect("should detect signals");
    assert_eq!(shape.signals.len(), 2, "signals: {:?}", shape.signals);
    let effect_sig = shape
        .signals
        .iter()
        .find(|s| s.kind == SignalKind::SignalEffect)
        .expect("should have an effect");
    assert_eq!(
        effect_sig.name, "logEffect",
        "named effect LHS should be captured"
    );
}

// ── NgRx createEffect collision guard (Round-3 audit) ──────────────
//
// The bare `effect(` pattern matches inside `createEffect(`, which would
// produce garbage `Φsig-effect:createEffect` markers in every NgRx effects
// file. The extractor must reject occurrences preceded by an identifier
// character (`createEffect`, `useEffect`, `myEffect`, `obj.effect`).

#[test]
fn does_not_match_ngrx_create_effect() {
    let src = r#"
import { Injectable } from '@angular/core';
import { createEffect, ofType } from '@ngrx/effects';
import { map, switchMap } from 'rxjs/operators';

@Injectable()
export class UserEffects {
  loadUsers$ = createEffect(() =>
    this.actions$.pipe(
      ofType(loadUsers),
      switchMap(() => this.userService.getUsers()),
      map(users => loadUsersSuccess({ users }))
    )
  );
}
"#;
    let shape = extract_signal_shape(src, Fidelity::Medium);
    // The file has no @angular/core import, so the import gate rejects it.
    // But even if it did, `createEffect(` must not be captured as `effect(`.
    assert!(
        shape.is_none(),
        "NgRx effects file must not produce Signals markers"
    );
}

#[test]
fn does_not_match_use_effect_or_method_effect() {
    let src = r#"
import { effect } from '@angular/core';

export class UserComponent {
  constructor() {
    // These are NOT Angular Signals effect() calls.
    useEffect(() => {});
    this.obj.effect(() => {});
    // This one IS a genuine Angular effect().
    effect(() => {});
  }
}
"#;
    let shape = extract_signal_shape(src, Fidelity::Medium).expect("should detect signals");
    // Only the genuine `effect(` should be captured.
    assert_eq!(
        shape.signals.len(),
        1,
        "only genuine effect() should be captured"
    );
    assert_eq!(shape.signals[0].kind, SignalKind::SignalEffect);
}

// ── High-fidelity generic rendering (Round-3 audit) ────────────────
//
// `signal<number>()` must render as `signal<number>()`, not `signal()number`.

#[test]
fn high_fidelity_renders_generic_type_param_correctly() {
    let src = r#"
import { signal } from '@angular/core';

export class UserComponent {
  count = signal<number>(0);
}
"#;
    let shape = extract_signal_shape(src, Fidelity::High).expect("should detect signals");
    let rendered = shape.render(Fidelity::High);
    assert!(
        rendered.contains("signal<number>()"),
        "should render signal<number>(), got: {}",
        rendered
    );
    assert!(
        !rendered.contains("signal()number"),
        "must not render signal()number, got: {}",
        rendered
    );
}

// ── Single-colon marker rendering (Round-6 audit) ───────────────────
//
// `marker_prefix()` already includes the trailing `:` (e.g. `"Φsignal:"`).
// The renderer must NOT add a second colon — `Φsignal::count` is a bug.
// Prior audits missed this because the round-trip tests used a
// correctly-formatted single-colon input and the generic-param test only
// checked `contains("signal<number>()")`, which passes despite the broken
// prefix.

#[test]
fn renders_single_colon_markers() {
    let src = r#"
import { signal, computed, effect } from '@angular/core';

export class UserComponent {
  count = signal(0);
  fullName = computed(() => 'x');
  constructor() {
    effect(() => {});
  }
}
"#;
    let shape = extract_signal_shape(src, Fidelity::Medium).expect("should detect signals");
    let rendered = shape.render(Fidelity::Medium);
    // Every marker line must have exactly one colon after the Φ prefix.
    for line in rendered.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Φ") {
            assert!(
                !trimmed.contains("::"),
                "marker must not contain double colon, got: {}",
                trimmed
            );
        }
    }
    // Spot-check the exact expected forms.
    assert!(rendered.contains("Φsignal:count"), "got: {}", rendered);
    assert!(rendered.contains("Φcomputed:fullName"), "got: {}", rendered);
    assert!(rendered.contains("Φsig-effect:?"), "got: {}", rendered);
}

#[test]
fn low_fidelity_renders_single_colon_markers() {
    let src = r#"
import { signal } from '@angular/core';

export class UserComponent {
  count = signal(0);
}
"#;
    let shape = extract_signal_shape(src, Fidelity::Low).expect("should detect signals");
    let rendered = shape.render(Fidelity::Low);
    assert!(rendered.contains("Φsignal:count"), "got: {}", rendered);
    assert!(!rendered.contains("::"), "got: {}", rendered);
}

#[test]
fn extracts_to_signal_interop() {
    let src = r#"
import { toSignal } from '@angular/core/rxjs-interop';
import { of } from 'rxjs';

export class UserComponent {
  users$ = of([{ id: 1 }]);
  users = toSignal(this.users$, { initialValue: [] });
}
"#;
    let shape = extract_signal_shape(src, Fidelity::Medium).expect("should detect signals");
    assert_eq!(shape.signals.len(), 1);
    assert_eq!(shape.signals[0].kind, SignalKind::ToSignal);
    assert_eq!(shape.signals[0].name, "users");
}

#[test]
fn extracts_to_observable_interop() {
    let src = r#"
import { toObservable } from '@angular/core/rxjs-interop';
import { signal } from '@angular/core';

export class UserComponent {
  count = signal(0);
  count$ = toObservable(this.count);
}
"#;
    let shape = extract_signal_shape(src, Fidelity::Medium).expect("should detect signals");
    assert_eq!(shape.signals.len(), 2);
    assert_eq!(shape.signals[0].kind, SignalKind::Signal);
    assert_eq!(shape.signals[1].kind, SignalKind::ToObservable);
    assert_eq!(shape.signals[1].name, "count$");
}

// ── Round-11 audit: trailing comments must NOT create phantom signals ──
//
// The global `= signal(` / `effect(` scans only skipped lines whose content
// BEGAN with `//` / `*`. A trailing `// count = signal(0)` comment on a code
// line produced a phantom signal. The shared `is_inside_comment_or_string`
// guard rejects these.

#[test]
fn ignores_signals_in_trailing_comments() {
    let src = r#"
import { signal, effect } from '@angular/core';

export class UserComponent {
  count = signal(0);  // phantom = signal(99)
  constructor() {
    effect(() => {});  // phantomEffect = effect(() => {})
  }
}
"#;
    let shape = extract_signal_shape(src, Fidelity::Medium).expect("should detect signals");
    assert_eq!(
        shape.signals.len(),
        2,
        "trailing-comment signals must not be extracted, got: {:?}",
        shape.signals
    );
    assert_eq!(shape.signals[0].name, "count");
    assert_eq!(shape.signals[1].kind, SignalKind::SignalEffect);
}

// ── No-signal no-op ────────────────────────────────────────────────

#[test]
fn no_signal_imports_produces_none() {
    let src = r#"
import { Component } from '@angular/core';

@Component({ selector: 'app-plain' })
export class PlainComponent {}
"#;
    let shape = extract_signal_shape(src, Fidelity::Medium);
    assert!(shape.is_none(), "non-signal file should return None");
}

// ── Marker round-trip ──────────────────────────────────────────────

#[test]
fn expand_phi_round_trip() {
    assert_eq!(expand_phi("Φsignal"), Some("signal()"));
    assert_eq!(expand_phi("Φcomputed"), Some("computed()"));
    assert_eq!(expand_phi("Φsig-effect"), Some("effect()"));
    assert_eq!(expand_phi("ΦtoSignal"), Some("toSignal()"));
    assert_eq!(expand_phi("ΦtoObservable"), Some("toObservable()"));
    assert_eq!(expand_phi("ΦlinkedSignal"), Some("linkedSignal()"));
    assert_eq!(expand_phi("Φunknown"), None);
}

#[test]
fn expand_phi_in_line_rewrites_signal_markers() {
    let line = "  Φsignal:count";
    let expanded = expand_phi_in_line(line);
    assert!(expanded.contains("signal() count"));
}

#[test]
fn signal_kind_marker_prefixes_are_unique() {
    let mut seen = std::collections::HashSet::new();
    for kind in SignalKind::all_in_expand_order() {
        let prefix = kind.marker_prefix();
        assert!(seen.insert(prefix), "duplicate prefix: {}", prefix);
    }
}
