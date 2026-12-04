# E7-R3 transport ownership correction

Agent MaxHeadRoom. Implementation is written; runtime verification and measurements
are operator-owned and pending. This file is an execution/evidence record, not a
new contract or budget policy. No normative amendment is proposed.

## Existing evidence and authority

Reviewed field comment:
https://github.com/codeliftsleep2/Clean-CTX/issues/191#issuecomment-7394516966.
The rebuild of b39ff03a demonstrated equivalent resolved evidence, approximately
48% wire compaction and protected fallback. It was not the exact accepted E7-R2
artifact. First-run delay and 1,793 unsupported-container omissions remain separate
uninvestigated backlog items. Neither issue is closed.

Reused the acquired applicable E7-R2 authority context and compared its referenced
source hashes against current sources before implementation; none changed. The
controlling representation clause requires metered owned output, protected minima,
shared batch budgets and truthful exhaustion. It does not require an allowance-sized
memory prepayment. No graph runtime or normative edit was performed in E7-R3.
Accepted authority generation remains
`bbb966a6f4b7f12568190ee8115ed4e7c35f291cfba63b993d47600ff6c16aec`.

## Demonstrated formula and implementation

Let R be effective response_bytes, F existing framing_capacity and
C=floor((R-F)/8). Previously the adapter protected response-byte credit R-C and
separately reserved **32C + 4(R-C) = 4R + 28C** retained bytes before acquisition.
This approaches 7.5R regardless of output. For example a 128-MiB allowance alone
implies approximately 960 MiB public memory reservation, before source/proof/DTO
owners. This formula is verified in source; exact field component attribution
awaits the existing field's unavailable raw profile/ledger detail. Do not claim
the rounded field 1.19-GB peak is fully decomposed by that example.

Response-byte partition/credit is unchanged. Retained memory now protects 8F once,
plus 8N for each produced item's counted serialized body N (including its existing
512-byte accounting margin). The factor derives from simultaneous buffers:
one N-byte model text plus a wire containing N-byte structured JSON and at most
6N-byte escaped text. It is not an empirically tuned multiplier. Representation
2 naturally reserves less when its directly built tables encode fewer bytes.

Every compact Plan additionally owns an 8M memory permit for its maximum-width
minimum envelope M before optional work. A successful full item reserves its own
body-sized buffers, then releases that minimum. If a full item is denied retention
or response capacity, it drops full owners and serializes the truthful fallback
using the already owned minimum permit. The same request ledger owns all permits;
all batch minima are planned before inventory, without resetting allowances.

Ownership boundary:

| Stage | Simultaneously owned data and reservation |
| --- | --- |
| Before optional work | Existing ingress/context, root/batch framing grant, every compact minimum DTO/validation/response credit and public-buffer grant |
| Core finalization | Existing source/inventory DTO and lookup permits, checked DTO and core encoded bytes; full body-derived public-buffer grant is obtained before returning Output |
| Public handoff | Both representations move the original DTO and permits; core encoded bytes are dropped. The former inline DTO clone and retained Output copy are removed. |
| Counting | Borrowed DTO; raw/escaped UTF-8 counters. No first model-text allocation or expanded compact tables. |
| Encoding | DTO plus one model-text buffer plus final wire buffer. Both buffers are pre-sized and reject growth beyond their owned grant; text/DTO are dropped on return. |
| Send/drop | Frame retains wire and permits through synchronous prepared-json send; production protocol writes/flushes the borrowed wire without another owned JSON tree. Permits are released after wire ownership ends. |

The old ingress and source/lookup envelopes remain conservative. Public item
permits remain until Frame drops even after transient text/DTO ends; this is bounded
over-retention tied to actual body size, not a new allowance-sized owner elsewhere.
Allocator overhead remains outside exact interception. External process ceilings
remain necessary. Root/framing sizing and the 512-byte ledger-width margin are
existing conservative bounds, not a new public contract.

Complexity: operation scope is one v2 request/batch; serialization/counting visits
the actual body a constant number of times, O(encoded bytes), with no source I/O
or acquisition. Existing source freshness, identity, classification and canonical
publication boundaries are unchanged. No cross-request cache or authority reuse
was added. Work-count and ownership tests are tracked under src/tests, not here.

## Canonical question and regression matrix

| Question / adversary | Production reachability and expected evidence | Gate |
| --- | --- | --- |
| Can a small answer fit small retention with a large response ceiling? | workspace_query v2 -> Session -> encoding -> public ownership -> prepared wire; default and compact claim/channel equality, peak independent of unused allowance | e7_r3_large_response_allowance_does_not_require_allowance_sized_memory |
| Are escapes and batch owners charged once to the shared request? | Real registered dispatcher, two items, quoted/control/Unicode IDs, exact channel equality and shared source/response costs | e7_r3_escaped_channels_and_batch_remain_metered |
| Is an unaffordable minimum refused before acquisition? | Real dispatcher -> request/minimum admission, resource error and zero acquisition | e7_r3_restrictive_minimum_refuses_before_acquisition |
| Does denied full-output retention preserve a minimum? | Plan's actual same-ledger fallback; open coverage, unknown, explicit retention stop and retained diagnostic count | e7_r3_retention_denial_uses_prepaid_truthful_fallback |
| Do grants follow lifetime and nested request ownership? | Same Request, clone, permit drops and overflow refusal | e7_r3_public_memory_is_owned_and_request_local |
| Are currentness, exact claims, default/v1 and partial-response behavior retained? | Existing 13 E7-R2 and 85 focused controls, including serving mutation and optional-memory exhaustion | Focused operator controls; no full suite |
| Does the public result survive actual stdio with bounded memory? | Accepted old binary versus revised binary, same physical 1,000-source/~17-MB fixture and budgets; structured/model/wire, component and process measurements | Reusable measure_compact.py via external watchdog |

Tests and measurements are **not run yet**. A regression failure stays a failure;
operator evidence never substitutes for a tracked regression. CI remains separate.

## Exact operator invocation

From the Clean-CTX root on this development machine:

```powershell
python -X utf8 verification/ops-r1/e7-r3/verify.py
```

Requires the retained accepted executable at
`target/ops-r1/e7-r2-implementation-20261203/clean-ctx.exe`, hash
`9bdc144a47cc7329444278a41850047cb8fe97fc6de4c63ce9c7bfa271fb9272`.
Do not rebuild that baseline. The command archives a new candidate separately.
Requires existing Windows/Python/jsonschema/Cargo prerequisites from E7-R2.

The script stops on the first failure and saves fresh receipts under
`target/ops-r1/e7-r3-20261203`. It compiles all-feature library tests but executes
only five new regressions and the existing focused controls, then scoped library
Clippy and an all-feature MCP build. No full-suite execution, AF-PERF or feature
matrix. Every child test has a 180-second/512-MiB external bound; builds use
1500 seconds/8192 MiB and scoped Clippy 900 seconds/8192 MiB.

Before/after stdio runs share the exact same physical synthetic fixture. Both
binaries run the four existing cases at 512-MiB logical retention (4/32-MiB response
allowances, inline/compact). An additional pair per binary uses 192-MiB logical
retention and 32-MiB response allowance. Expected baseline retention refusals are
explicitly retained; arbitrary errors are not accepted. Each comparison driver has
an external 180-second/512-MiB aggregate Job Object watchdog. These are local
synthetic runs, not the separately governed originating field executions.

Receipts include exact source/test/executable hashes, wire/structured/model byte
counts, table/validation work, stage/component counters, MCP working set/private
commit and aggregate job commit. Missing telemetry remains missing, not zero.
Peak memory samples cover process sessions; query-only RSS remains unavailable.
Source identities are checked after every gate; fixture identities must match
across all comparisons. Ordered samples are not a controlled cold/warm attribution.
Job assignment retains its known immediately-after-spawn window.

Return the receipts for analysis; do not raise limits, retry failed cases, begin
backlog investigations or run the proprietary workspace. No commit/push/PR/merge.
