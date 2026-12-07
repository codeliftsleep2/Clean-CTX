# E8 filesystem acquisition candidate

Agent: **MaxHeadRoom**. Issues #190 and #191 remain open.

The operator's R3 run passed compilation, all 13 required E8 regressions, focused
controls, scoped all-feature Clippy and local stdio comparisons. Distinct A/B
executables, complete material evidence equivalence and actual peaks 1/2/4/8 were
verified from receipts. B's eight-worker local median round-trip reductions versus
serial were 24.73% inline / 26.99% compact, with higher retained reservations.
The owner now accepts E8-A/B for demonstrated local and originating-workspace
behavior, based on [field report 7422698042](https://github.com/codeliftsleep2/Clean-CTX/issues/191#issuecomment-7422698042).
The report concerns an originating release rebuild of `3471c2bf`, not exact-artifact
acceptance of the pinned local executable. Implementation is frozen. The
[limited interactive Claude pilot](INTERACTIVE_PILOT_HANDOFF.md) is authorized for
the originating engineer at explicit v2 / compact 2 / experimental effective width
four with existing protections. Interactive evidence remains pending; absence
discovery does not establish interactive utility. CI is not established by these
receipts. No runtimes were agent-run.

Historical failures remain in the report: R1's frozen-control module path failed
compilation; R2 repaired it and verified A, but its B evidence was invalid because
Cargo reused A artifacts and the public adapter still forced width one. R3 fixed
both defects and verified registration, outcomes, identities and effective limits.
Do not reuse R2 B measurements. Exact final identities, limitations and the
owner-authorized originating field command are in
[Originating-agent handoff](ORIGINATING_AGENT_HANDOFF.md). MaxHeadRoom performs no
additional implementation, rebuild, local gates or proprietary field execution.

Controlling evidence: [originating-engineer comment 7415762440](https://github.com/codeliftsleep2/Clean-CTX/issues/191#issuecomment-7415762440),
retrieved through GitHub's API on 2026-12-04. The independent Rust/.NET probes
support an environmental first-open penalty; its OS mechanism is unidentified.
The reported filesystem tally was inferred, not traced. The successor-build
reservation result is corroboration, not exact-artifact field acceptance.

## E8-A implementation boundary

- `filesystem.rs` instruments actual API invocations, including failures and EOF:
  open, metadata, symlink metadata, canonicalization, handle metadata, each Win32
  final-path API invocation, directory open/advance and data reads. Four fixed
  buckets distinguish inventory, capture, admission and serving. Nanosecond sums
  include call latency, not telemetry-lock acquisition after the call. These are
  API counts, not kernel syscall/ETW counts. Handle identity here means the
  existing final-path check; no new file-ID syscall is invented.
- Shared canonical-root/narrowing helpers are instrumented when v2 is compiled.
  Direct Host acquisition and bounded validators are covered. Legacy unbounded
  witness reads, compiler-provider internals and unrelated filesystem APIs are
  not a complete syscall census. Counts emitted by the public v2 adapter remain
  fixed-size stderr diagnostics; no per-file model-response payload was added.
- `source_read_us` now begins **before File::open**, ending after handle checks
  and bounded data reading. It includes failed opens. This deliberately changes
  its former post-open boundary. Existing logical `read_events`, successful
  reader-entry open counts and byte counters retain their meanings; actual
  invocations live separately under `filesystem`. Timings are nested attribution
  spans, not additive wall-clock partitions.
- Immutable root aliases are constructed once per execution. Each capture still
  creates a fresh Host/InputLog, root witnesses and separately reserved ownership.
  On Windows, normalization is reused through kind/read operations, with the
  existing actual-open-handle final-path containment check before bytes are read.
  On other platforms the prior normalization sequence is retained because an
  equivalent opened-handle containment boundary has not been established.
- Inventory uses a min-heap for the same lexical pending order and a BTreeSet for
  physical membership, retaining duplicate-explicit-source behavior, counters,
  witnesses, exclusions and final ordering. Additional set ownership is reserved.
- Admission still creates a fresh Boundary per source. Reusing its mutable
  witness-validity cache would weaken independent freshness; those checks remain.
  Serving independently reads/hashes content as before. No stat-only freshness,
  timestamp trust, shared witness log or cross-request cache was introduced.
- Reads remain bounded 4-KiB quanta with cancellation, short-read behavior and
  expected-size-plus-one growth protection. Larger reads have no demonstrated
  benefit here. Ineligible-file stat/canonicalization skipping is also retained:
  the current inventory facade does not carry verified DirEntry kind/parent
  identity sufficient to reproduce physical exclusion witnesses without another
  proof-boundary change. This is a remaining optimization, not measured savings.

Operation scope: one inventory plus one execution-local root context; no reuse
survives that execution. Root construction is O(roots), per-source root witness
ownership remains O(roots), and source I/O/parsing/extraction remains O(bytes).
Pending ordering is O(entries log entries); physical membership is O(log sources)
per lookup, replacing repeated complete-list sorting and linear scans. Independent
admission/serving obligations are not reduced to prior validation results.

## E8-B implementation boundary

`Session::execute_inner -> capture_window::run -> capture_progress` shares the
existing Request. Effective width is the smaller of remaining source count and
the existing active-task limit. Width one uses the caller-thread capture path,
without worker/window allocation. No operator profile or production default changed.

Parallel execution submits one bounded window, joins it completely, then admits
in inventory order. There is no unbounded queue or separate global scheduler.
Each worker takes the existing active permit. The window prepays explicit 2-MiB
worker stacks plus an 8-KiB-per-slot metadata/vector envelope; each candidate's
source/AST/evidence continues to own its separate permits. Window credit remains
live through joins and reconciliation. This is conservative declared accounting,
not allocator interception or a replacement for process memory limits.

Worker telemetry attaches to the request's fixed-size counters. Workers cannot
publish or outlive finalization. An OS thread-creation failure joins successful
workers before using caller-thread fallbacks, preserving the ledger without
inventing a resource stop. Worker panic propagation remains failure, not success.

Optional-stop checkpoints withhold parallel results before ordered admission;
another check precedes moving an admitted source into the result owner. Previously
admitted windows remain independently eligible for protected serving validation.
Resource exhaustion order can vary with worker scheduling and may withhold a
whole window that serial execution would partially admit. **Identical stop behavior
is not claimed.** Diagnostics separately count submitted/completed/refused/stopped,
late and withheld captures, actual snapshots, completed scans and peak window size.
Compact progress counts speculative read/scan work and marks incomplete lists when
those snapshots cannot be returned as admitted evidence.

Filesystem calls are cooperative, non-interruptible quanta. Cancellation prevents
further optional work/publication; it cannot forcibly interrupt an OS-blocked open.
Scoped joins can therefore overshoot a deadline. Existing finalization allowances
and final deadline checks remain in force; no absolute wall-time guarantee is added.

## Focused question and regression matrix

| Question / adversary | Authority and production consumer | Tracked control |
| --- | --- | --- |
| Are material source identity, hashes, records and unique witnesses preserved? | Frozen E7 capture control versus E8 capture; actual call counters | `e8_a_capture_exact_material_and_filesystem_work` |
| Are both content-validation opens retained? | Request admission and independent serving Boundary | E8-A counter assertions; existing `e6b_` mutation/growth controls |
| Does concurrency preserve complete public answers? | Registered workspace_query v2 dispatcher -> Session -> capture -> admission -> serving -> DTO/transport | `e8_b_public_dispatch_caps_concurrency_and_preserves_complete_claims` |
| Are 1/2/4/8 real task limits honored? | Same Request, active permits, explicit test barriers | `e8_b_limits_1_2_4_8_exact_complete_evidence_and_actual_overlap` |
| Can later work finish first without reordered admission? | Joined bounded windows, caller-only admission | `e8_b_out_of_order_completion_has_inventory_order_admission` |
| Are refusal and mutation isolated by source? | Distinct Host logs; fresh content admission | `e8_b_earlier_source_refusal_and_later_completion_remain_isolated`, `e8_b_captured_mutation_is_rejected_at_independent_admission` |
| Does cancellation retain a protected honest partial response? | Same cancellation ledger; prepaid compact minimum/finalization | `e8_b_cancelled_window_withholds_all_and_protects_partial_response`, `e8_b_cancellation_in_next_window_preserves_prior_current_sources` |
| Are exhaustion, retention and permit release bounded? | Per-candidate owners plus window/stack grant | `e8_b_shared_exhaustion_is_truthful_bounded_and_releases_permits`, `e8_b_completed_window_does_not_submit_successor_after_admission_stop` |
| Are inventory exclusions and symlink protections preserved? | Existing physical scope, directory witnesses and registered query path | Existing `e6b_` discovery/junction, `e6c_` and E7 controls |

The existing later-admission-exhaustion regression explicitly sets width one so
its injection remains between serial capture/admission boundaries. Its assertions
remain intact; E8 tests separately cover parallel stopping. Synthetic ordering
injections establish interleavings, not the originating OS first-open mechanism.

The public lifecycle was statically traced through
`mcp/resolver_evidence::handle/execute -> Session -> inventory/capture windows ->
Request::admit -> response::finish -> bounded serving validation -> existing
owned DTO/prepared transport`. Actual binary/stdio reachability was verified by
the R3 local operator run; originating-workspace behavior is corroborated by the
reported rebuild. Interactive utility remains pending.
No canonical index, durable cache, v1 acquisition path or response schema changed.

## Completed operator execution — command provenance

The R3 command below has already completed. Its receipts were reviewed; do not
repeat the unchanged gates. The retained command documents how evidence was made.

From `C:\Users\MNasty\Desktop\RustContextLayerAI`:

```powershell
python -X utf8 verification/ops-r1/e8/verify.py --reuse-a-receipts target/ops-r1/e8-20261204/operator-r2
```

This exact command is handed to the operator under repository Rule #1. It needs
the revised E8-A snapshot at `target/ops-r1/e8-20261204/e8-a-r2/source`, the historical
reference at `target/ops-r1/e7-r3-20261203/candidate.exe`, existing Python/jsonschema,
Cargo and Windows prerequisites. A fresh run exports the pinned base without modifying Git
state, overlays A into an isolated build tree, archives exact executables and full
source manifests, runs focused tracked controls/scoped Clippy/guards, and uses the
existing schema-validating stdio driver under external watchdog/Job Object limits.
It establishes and saves A measurements before building/measuring B. It then checks
complete evidence equivalence for B limits 1/2/4/8 against the same physical fixture.
Fresh R3 receipts go to `target/ops-r1/e8-20261204/operator-r3`; prior directories
and A source snapshots remain unchanged. The command verifies and reuses A's
source/executable/receipt identities and comparisons, rebuilding/testing/measuring
only B. Cargo uses a distinct `target/e8-build-b-r3` directory to prevent the
observed A/B artifact collision; its first build must compile dependencies.
Compiler JSON errors are printed by the runner and retained in stdout receipts.
No full suite, AF-PERF or feature matrix is invoked. Failed receipts remain; there
is no retry or automatic acceptance. Fresh output is required for any later run.

Default study: three paired local samples, 1,000 sources/~17 MB, 32-MiB response,
512-MiB retained allowance, existing 512-MiB external process-family ceiling.
Experimental concurrency is explicitly supplied to isolated operator profiles;
no existing production ceiling is raised implicitly. The fixture is newly written
and repeatedly read, so it does **not** establish OS-cold speedup. Historical
reference build settings and source receipt must accompany any latency attribution.
Reference per-call filesystem telemetry is unavailable; the frozen tracked serial
capture control provides before/after capture counts. Whole-inventory before-call
counts remain unavailable rather than inferred as measured.

## Originating field protocol — completed; interactive transition authorized

The completed originating protocol used the existing E8 driver, compact
representation, actual Angular workspace and previously successful allowances.
Compare effective widths 1/4/8, plus one bounded 4-MiB compact case at width four.
Preserve the 60-second watchdog and 512-MiB aggregate committed-memory protection.
Classify naturally high first-open costs using telemetry, separately from warm
conditions; process startup is not evidence of cold sources. Do not attribute a
cold-serial/warm-parallel difference entirely to concurrency. No endpoint-protection
or cache-setting changes, artificial purging, retries or resource escalation.
Required evidence, timing/retention coverage limits, rebuild identity handling
and the original command are retained in the originating-agent handoff. Field
results were returned and accepted for demonstrated scope; do not repeat the
benchmark case set. The cold width-four observation was outside the predeclared
set, and differing cold-open averages prevent exclusive concurrency attribution.
Use the interactive pilot handoff for the authorized next activity. Keep all
proprietary evidence on the originating machine and return pilot results for
owner disposition; no additional optimization increment is authorized.

## Authority and verification limits

`pcg_knowledge_v1` is not exposed in this host; no PCG preflight or reconciliation
is claimed. Governing repository rules, the owner directive and current source
were inspected directly. No protected graph/corpus amendment, enrollment or
authorization was submitted. No normative amendment is proposed for the retained
freshness checks. Source checkpoint evidence lives under `target/ops-r1/e8-20261204`;
those copies are archives, while all new regression definitions live under
`src/tests/**` and are registered through `#[path]`.

Static syntax formatting, changed-file UTF-8/BOM/size inspection and diff inspection
are separate from compilation/tests. A and B have operator receipts establishing
their focused local outcomes and executable identities. Originating field
corroboration is accepted on the identified rebuild; exact-artifact field acceptance
of the pinned local candidate is not claimed. The originating engineer reports
using a hash-pin-adjusted copy of the existing driver; the pinned local copy was
not thereby exercised as an exact-artifact run. CI and interactive pilot evidence
remain pending.
