# Accepted E7-R3 originating-machine comparison

Agent MaxHeadRoom. Owner authorization: E7-R3 Acceptance and Field Transition. Prepare here; execute only on the originating engineer's machine.
No live Claude, rebuild, legacy v1 baseline or automatic retry.

## Accepted artifact and inputs

Transfer the exact non-proprietary executable from
`target/ops-r1/e7-r3-20261203/candidate.exe`.
SHA-256: `9c4f4212cc263ddce428bfa5a3b87b98d78289c6b83668077b70cc8eb29e0055`.
Do not substitute target/debug, rebuild it, or use the older E7-R1 executable.
Accepted source manifest SHA-256:
`43280f7085c83313df9bf3ee6a56eb5601a50dd732687ace8096c8885b42fc02`.
Governing generation:
`bbb966a6f4b7f12568190ee8115ed4e7c35f291cfba63b993d47600ff6c16aec`.

Use this checkout's reusable definitions, preserving relative paths:

- `verification/ops-r1/e7-r2/field_accepted.py`
- `verification/ops-r1/e7-r2/field_once.py`
- `verification/ops-r1/e1/measure.py`
- `verification/ops-r1/p0/run_bounded.py`

Windows and Python are required; no new server configuration is required. The new
wrapper reuses the established field driver's process, memory and transport code.
It pins the accepted E7-R3 hash in both parent and worker. The inherited initialize
client label still says E7-R1; the executable hash and E7-R3 receipt category identify
this comparison. This is not product runtime modification.

Locate the original absent-route discovery tools/call JSON, previously successful
operator profile and isolated launch directory. Retain the actual selector, live
workspaceRoot, source/configuration/dependency environment and all other budgets.
No source_files override. Preserve types:[] and other actual TS options. The launch
configuration must retain CBM/persistence/proxy disabled as in the prior field run.
If those prerequisites differ, stop and report the difference rather than silently
create a replacement environment.

Use the current live application repository, not a frozen application revision.
Record its revision, dirty state and effective configuration/dependency identities
locally. Pause edits, package installation and generators across B/C; confirm no
relevant mutation occurred. A changed workspace prevents an equivalence claim; do
not reset it or rerun automatically. Keep proprietary inputs and raw receipts there.

## Prepare requests without starting MCP

From the Clean-CTX checkout on the work machine, bind these paths to the existing
field artifacts. The receipt directory must be fresh and outside application roots.
This command prompts only for local paths; it does not request source transfer.

```powershell
$acceptedExe = Read-Host 'Absolute path to the transferred accepted E7-R3 executable'
$profile = Read-Host 'Absolute path to the previously successful operator profile'
$launch = Read-Host 'Absolute path to the previous isolated launch directory'
$originalRequest = Read-Host 'Absolute path to the original successful absent-route tools-call JSON'
$receipts = Read-Host 'Absolute fresh receipt directory outside application roots'
if ((Get-FileHash -LiteralPath $acceptedExe -Algorithm SHA256).Hash.ToLowerInvariant() -ne '9c4f4212cc263ddce428bfa5a3b87b98d78289c6b83668077b70cc8eb29e0055') { throw 'Wrong executable' }
python -X utf8 verification/ops-r1/e7-r2/field_accepted.py prepare --request-json "$originalRequest" --output "$receipts"
if ($LASTEXITCODE -ne 0) { throw 'Request preparation failed; do not run cases' }
```

Inspect request-B/C.json and preparation.json. Both explicitly select compact
representation 2. B preserves the successful response and retention allowances.
C sets request and finalization response_bytes to 4,194,304 and preserves the
other limits.
The successful response allowance must exceed 4 MiB; preparation refuses otherwise.
Use the same original profile for all three. The server's actual effective limits,
not merely requested JSON, determine whether the comparison is valid. If profile
clamping alters the intended comparison, report it without changing the profile.

## Two explicit, independent executions

Run each command separately, inspect its receipt, and retain failures. A case failure
does not authorize a retry or ceiling increase. Other authorized cases may run once
if the prior process tree ended and no environmental safety problem remains.

```powershell
python -X utf8 verification/ops-r1/e7-r2/field_accepted.py --binary "$acceptedExe" --profile "$profile" --launch-directory "$launch" --request-json "$receipts/request-B.json" --output "$receipts/B"
```

```powershell
python -X utf8 verification/ops-r1/e7-r2/field_accepted.py --binary "$acceptedExe" --profile "$profile" --launch-directory "$launch" --request-json "$receipts/request-C.json" --output "$receipts/C"
```

Each performs initialize, tools/list and one contract-version-2 workspace query in
a fresh MCP process. Both cases use compact representation 2.
There is no warm-up, fallback or retry. The external watchdog is 60 seconds and the
kill-on-close Windows Job Object ceiling is 512 MiB aggregate committed memory,
including launcher and descendants. Memory sampling is 10 ms. Assignment immediately
after spawn leaves the documented preassignment window. Per-RPC waiting is 45 seconds;
this may end a request before the outer watchdog. Preserve that diagnostic too.
On a boundary stop retain receipt.json, stderr/stdout and any partial evidence;
confirm the owned tree ended. Never infer zero work from missing final telemetry.

## Required return, retained locally

For each case capture and compare:

- Exact executable, driver, request, profile and launch-configuration hashes;
  actual effective limits and all environmental differences. The driver records
  executable/request/profile/configuration identities before and after. Record
  relevant application/TS config/package-lock identities separately, without
  treating this as a frozen-revision prerequisite.
- Raw initialize/tools-list/query responses and error or disposition. Check actual
  capability advertisement includes compact representation before interpreting B/C.
- stderr stage costs: inventory and acquisition, metadata/enumeration, parse,
  extraction, admission and serving freshness validation, DTO construction,
  scope-reference tables/entries/validation and serialization. Preserve unavailable
  fields explicitly; do not substitute estimates for observations.
- Source opens, validation opens, chunks/read events, bytes, witness checks, parses;
  program attempts/results/successes, automatic types, compiler libraries and
  dependency-body parses. A nonzero forbidden acquisition counter is a finding.
- Retained reservation peak and inventory/source/lookup/DTO components. Distinguish
  conservative reservations from actual simultaneously resident allocations.
- Exact MCP PID working-set and private-commit samples in actual-mcp/working-set.json;
  outer receipt peak_job_committed_bytes includes launcher plus MCP. Record sampling
  errors, missing metrics, watchdog and termination status.
- calls.json wire and model-text bytes; response-summary.json compact structured
  UTF-8 bytes. These are different metrics. No actual client token count is measured.
  Structured/model JSON must agree including material qualifications.
- Established/returned/withheld counts, discovery progress, inventory/written/angular/
  workspace coverage, omissions, obligations, failures, execution stops and conclusion.

Compare B/C against the corresponding cases in the
[#191 field receipt](https://github.com/codeliftsleep2/Clean-CTX/issues/191#issuecomment-7394516966).
That run used a rebuild of b39ff03a and reported roughly 1.19 GB logical retention
for B and 211 MB for C. Record binary, live workspace, effective profile, launch
and dependency differences. Compare logical retention separately from sampled
process memory. Attribute the difference using stderr framing, predecessor
prepayment, item buffer grants and final text/wire capacities. Check whether
the allowance-sized grant disappeared without a corresponding increase at send.
For complete responses compare exact resolved claims, source/hash identities,
currentness and qualifications wherever prior local evidence and inputs permit.
Report unavailable or noncomparable fields explicitly.

For partial responses, verify arithmetic and truthful withholding instead of
requiring identical lists. Completed discovery is not examination or currentness;
counts alone do not prove inventory closure. A protected progress response may have
lists_complete=false and open coverage. Empty evidence must remain
not_observed_unknown, never proven absent. Previously established positive records
withheld for capacity require honest established/returned/withheld counts and
observed_not_returned where applicable.

Return an owner-sanitized summary with references to locally retained raw evidence.
Do not transfer proprietary sources, paths, raw outputs or fingerprints without
separate owner disposition. No field success is claimed by preparing this handoff.
Stop after B/C for owner review. #190/#191 remain open.


## Limited Claude pilot after successful originating verification

Use the existing Clean-CTX MCP server entry with the accepted executable and
the same launch configuration. Set CLEAN_CTX_RESOLVER_EVIDENCE_PROFILE to the
existing operator profile path in the server environment. Confirm tools/list
advertises contract 2 and representation 2. Keep the current default settings.

For each workspace_query call use the live workspaceRoot, type
resolver_registrations, contract_version 2, response_representation_version 2,
mode interactive, canonical_policy none, and the proven bounded request budget
including finalization from the field receipt.

1. Ask which resolver mappings are written for a known route. Set direction
   forward, selector_basis route_literal and route_path to that route.
2. Ask where a known resolver is written in specific route files. Set direction
   reverse, selector_basis written_reference, resolver_name to that spelling,
   and source_files to explicit paths relative to workspaceRoot. Interpret
   coverage within those sources.

Inspect the returned spans, mappings, support, omissions and conclusion. Keep
written observations and qualified interpretations distinct from canonical
registrations. Stop after these two calls and retain a sanitized summary locally.
