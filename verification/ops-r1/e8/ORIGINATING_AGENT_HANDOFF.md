# E8 originating-agent verification handoff

Agent: **MaxHeadRoom**. Current owner disposition: E8-A/B are accepted for their
demonstrated local and originating-workspace behavior. The originating field
report is received and retained; implementation and existing driver are frozen.
The **originating engineer** may now proceed with the
[limited interactive Claude pilot](INTERACTIVE_PILOT_HANDOFF.md), using the tested
originating E8 build, explicit contract v2, compact representation 2 and effective
width four. Pilot evidence is pending. Both #190/#191 remain open.

The completed field protocol below is retained for provenance, not a request to
rerun its cases. The [field report](https://github.com/codeliftsleep2/Clean-CTX/issues/191#issuecomment-7422698042)
concerns an originating release rebuild of `3471c2bf`, not exact-artifact acceptance
of the pinned local candidate. MaxHeadRoom runs neither a local campaign nor the
proprietary pilot. No additional optimization increment is authorized.

## Completed local candidate — retained historical build identity

The exact Windows candidate is
`target/ops-r1/e8-20261204/operator-r3/b.exe`, SHA-256
`63fef274bbb102cc410cf34bf9632ee3b0c41759ab26f450b93cb61818e7c425`.
Its full Rust/Cargo source-manifest SHA-256 is
`726b21c79fd137bc4e3a3966434a28b5373e016d5d967b9d47b6f96cc509b435`
(`operator-r3/candidate-sources.json`). Base Git commit alone is insufficient:
the local candidate was uncommitted when built. Build flags and exact test/binary hashes
are retained with `operator-r3/b-*/receipt.json` and `b-identities.json`.

Accepted delivery overlay SHA-256:
`d11f39f56397cce91089f048badd1312addb6e2f7b3ce508b05ea5b65d48d22c`.
The accepted overlay bytes are archived under
`target/ops-r1/e8-20261204/accepted-delivery`; this updated handoff records the
subsequent owner authorization and does not replace that accepted identity.
Invalid R2 B attribution remains rejected; preserve both it and corrected R3 receipts.

All 13 required E8 regressions, applicable focused controls and scoped all-feature
Clippy passed. Local stdio verified complete material evidence/channel equivalence
and actual peaks 1/2/4/8. At eight workers, median warm/local round-trip improvement
over B serial was 24.73% inline / 26.99% compact, with higher conservative retained
reservations. These results do not establish originating cold-open performance,
CI or field acceptance. The earlier R2 B rows are invalid and must not be reused.

## Completed originating field protocol — bounded driver and original instructions

`verification/ops-r1/e8/field_once.py` preserves the existing E7-R2 driver mechanics:
one request, external 60-second watchdog / 512-MiB Job Object, exact PID memory
sampling, retained configuration/request/executable identities and stderr receipts.
Only the executable pin and E8 provenance labels differ. Driver SHA-256:
`f4f56ce82f94450e338aa8a3bd011d8b0f648e3e7937514c90dc5bf39ac1090d`.
The E8 copy was statically checked; it has not been executed. The original E7
driver remains unchanged and is pinned to a different executable.

Under the current authorization, resolve the following PowerShell variables from
the actual originating machine's known successful E7 configuration. Do not invent
paths or require a historical workspace snapshot. `$Binary` identifies the exact
candidate above; `$Profile`, `$LaunchDirectory` and `$RequestJson` identify real
operator-owned configuration and a full JSON-RPC tools/call request. Use a fresh
`$EvidenceDirectory` outside application sources for each invocation.

```powershell
python -X utf8 verification/ops-r1/e8/field_once.py --binary "$Binary" --profile "$Profile" --launch-directory "$LaunchDirectory" --request-json "$RequestJson" --output "$EvidenceDirectory"
```

If the originating machine must rebuild instead of consuming this exact binary,
retain the exact source manifest, feature/profile/build command and new executable
SHA. Explicitly identify it as an originating rebuild. Keep the accepted driver
unchanged; in an originating-machine copy, change only the executable pin to the
identified rebuild and retain that copy's SHA/diff with the receipt. A rebuilt
successor is not exact-artifact acceptance of the accepted local binary. The owner
authorizes necessary originating rebuilds; MaxHeadRoom performs no local rebuild.

## Consolidated field questions

Keep repository dependencies, TypeScript policy (including `types: []` where
effective), CBM/persistence/proxy settings and query predicate unchanged. Keep all
proprietary requests, responses, paths and source evidence on that machine.

Use **compact representation 2** and the previously successful effective resource
allowances. Preserve the existing **60-second watchdog and 512-MiB aggregate
committed-memory protection**, shared across launcher/MCP/workers, not per worker.
Do not raise retained, elapsed, validation, support, source or response ceilings.
Only the explicit worker selection and the bounded response-case reduction below
differ from the successful configuration. Keep this a bounded, predeclared set of
requests; a failed request is retained, not automatically retried.

| Case | Effective width | Response allowance | Purpose |
| --- | ---: | --- | --- |
| Serial control | 1 | Previously successful | Matched-condition reference |
| Primary experiment | 4 | Previously successful | Main originating concurrency comparison |
| Scaling comparison | 8 | Previously successful | Benefit/resource scaling |
| Protected compact response | 4 | 4 MiB | One bounded fallback case |

For each width, set the requested `budget.active_expensive_tasks` and the isolated
operator profile ceiling consistently; verify response effective limits and
observed `capture_window.active_peak`. Do not change production defaults or raise
other ceilings. For the single 4-MiB case, set both request `budget.response_bytes`
and `budget.finalization.response_bytes` to **4194304**, with representation 2 and
width four. Preserve the other successful allowances and external protections.

Measure warm behavior separately from naturally occurring high first-open cost.
A new MCP process does **not** establish cold source files. Classify each request
from its actual capture-open count/cost and admission/serving-open costs. Report
mixed or unclassified conditions honestly: aggregate telemetry does not provide
per-file percentiles or prove every source was cold. A naturally cold request can
warm subsequent requests; do not compare cold serial with warm parallel and
attribute the whole difference to concurrency. Compare within matched conditions,
or report that a matched cold comparison was not obtained.

Use naturally available first-open opportunities across the selected widths in
the fewest practical sessions. If that condition does not occur, report it as
unobserved; do not keep retrying to manufacture it. Do not disable endpoint
protection, change cache settings, purge caches, introduce unrelated read pressure,
or start an indefinite monitoring/waiting workload.

## Required field receipts

Retain raw proprietary evidence on the originating machine and return an anonymized
case table plus non-proprietary artifact identities and limitations for owner
disposition. Preserve exact requests, effective profiles, executable/driver hashes,
initialization/tools/list, both response channels, stderr, lifecycle/watchdog
receipts and PID-specific physical/private-memory samples.

| Evidence | Existing source and interpretation |
| --- | --- |
| Effective/observed workers | Response effective limits and `capture_window.active_peak`; distinguish requested width, active peak and completed-window size |
| Opens by phase | `filesystem.capture/admission/serving.open.invocations` and `.elapsed_ns`; retain inventory values too, even if zero; report count, sum and sum/count |
| Identity/metadata work | Per-phase `canonicalize`, `metadata`, `symlink_metadata`, `handle_metadata` and `final_path` invocation counts/costs; final-path sizing/retry calls count individually |
| Inventory wall time | `stages.inventory_us` |
| Capture/acquisition wall interval | `stages.source_acquisition_us` includes capture, ordered admission and coordination; label it inclusive, not exclusive capture time |
| Admission/serving | `counts.admission_validation_us`, `counts.serving_validation_us`, and `stages.serving_validation_us`; identify validation span totals versus enclosing wall intervals |
| Worker durations | `source_read_us`, `parse_us`, `extraction_us` and filesystem duration sums are cumulative worker-operation durations; overlapping workers can make them exceed wall time |
| Request latency | Saved tools/call receipt round-trip duration; distinguish adapter `public_us` and process/watchdog/shutdown time |
| Memory | Execution retained peak/released/live reservations and samples of MCP working set/private commit; include aggregate Job peak; reservations are not physical memory |
| Windows/results | `windows`, `submitted`, `completed`, `completed_window_peak`, `snapshots_read`, `complete_scans`, `capture_refusals`, `capture_stops`, `completed_after_stop`, `withheld`, `spawn_fallbacks`; completed-result count and global retained peak do not establish per-result byte sizes |

Pure capture-only wall time, individual open start/finish intervals and isolated
completed-result retained-byte peaks are not emitted by the frozen implementation.
Record those coverage limits; do not invent a partition by subtracting overlapping
timings or add instrumentation in this increment.

Explicitly record whether naturally high-cost capture-open calls overlap across
workers. Actual task concurrency alone is insufficient. A cumulative capture-open
duration greater than the enclosing acquisition wall interval supports overlap
of measured open-call spans in that request. If this aggregate condition is not
met, overlap may still exist but is not established by that test. State the
inference and its limits; this does not identify or trace the OS mechanism.

For the existing absent-route/source-only scope, require zero
`program_attempts`, `program_results`, `program_successes`, `dependency_parses`,
`automatic_type_calls` and `compiler_library_calls`. Save actual counter values;
missing telemetry is a coverage gap, not an observed zero. Preserve no-canonical-
publication and no-legacy-fallback behavior.

Complete executions must have equivalent material evidence across widths, after
excluding execution/resource accounting. Validate response/channel/schema identity,
source hashes/currentness, claims, omissions, coverage and conclusions; equal counts
alone are insufficient. For partial responses, inspect explicit stop/withholding
reasons, established/returned/withheld counts, coverage and lower-bound/unknown
semantics. Serial/parallel stop order is not promised identical.

For the 4-MiB case, establish whether protected fallback was actually exercised and
whether its communicated claims, withheld counts and coverage are truthful. If
the full compact answer fits, record **fallback not exercised**; if only a resource
error is returned, record that outcome rather than a fallback pass. Do not lower
other limits, alter the workspace, or automatically retry to force a result. A
missing current claim must never be presented as established absence.

The OS first-open mechanism remains unidentified. Do not assert Defender causation.
Report missing historical per-call counters honestly. Return anonymized conclusions
and exact non-proprietary artifact identities for owner disposition; do not close
either issue, publish, commit, deploy or request repeated Claude rebuilds yourself.

## Frozen boundary and return

Do not optimize synchronization, add a persistent worker pool, share mutable
freshness-validation caches, change production defaults, substitute stat-only
freshness, or initiate remaining backlog work. No full local CI, consolidated
suite, AF-PERF or feature matrix is part of this field run. No proprietary source
transfer, automatic retry or resource escalation is authorized. Return field
results for owner disposition; this authorization is not field acceptance.

The paragraph above belongs to the completed field protocol. The subsequent
owner disposition accepts the reported originating behavior. Current next activity
is only the limited interactive pilot linked at the top; its results remain pending.
