# E8 limited interactive Claude pilot

Agent: **MaxHeadRoom**. Owner authority: **E8 Field Disposition and Interactive
Transition**, received after review of
[originating report 7422698042](https://github.com/codeliftsleep2/Clean-CTX/issues/191#issuecomment-7422698042).
The **originating engineer is authorized to proceed**. E8-A/B are accepted for
demonstrated local and originating-workspace behavior. Implementation is frozen;
interactive utility remains to be demonstrated. Both #190/#191 remain open.

## Tested build and fixed operating conditions

Use the tested originating E8 build from `3471c2bf`, release with
`--features resolver_evidence_v2`, using its actual executable hash and settings
from the retained field receipts. This is an originating rebuild, not the pinned
local artifact. Do not rebuild merely to start the pilot. Keep proprietary source,
requests, responses, client transcripts and detailed receipts on that machine.

Use the actual Angular workspace and its existing dependency/TypeScript policy.
Keep the previously successful resource allowances and protections. Every
resolver-evidence request must select:

- `type: "resolver_registrations"` and explicit `contract_version: 2`.
- Compact `response_representation_version: 2`.
- `mode: "interactive"` and `canonical_policy: "none"` where explicitly supplied.
- Experimental effective `active_expensive_tasks: 4`, capped consistently in the
  request budget and isolated operator profile. Verify effective width and actual
  peak rather than assuming the requested value was honored.

Preserve the existing 60-second watchdog and 512-MiB aggregate committed-memory
protection, with the same documented protection scope. Use the originating
engineer's protected interactive Claude/MCP arrangement; the one-request
`field_once.py` benchmark client is not an interactive Claude host. Record how
the existing protections cover the pilot. If that arrangement cannot preserve
them, report the setup limitation rather than silently dropping protection or
introducing a new runtime architecture. Do not change production defaults,
increase ceilings, or add automatic retries.

## Small set of real development questions

Use real known-positive routes/symbols from the developer's current work. Do not
invent repository paths or use a deliberately absent route as the utility test.
Keep the pilot bounded to a positive question and a targeted refinement, plus
source clarification only when necessary to make the answer useful.

1. **Positive resolver evidence.** Ask a practical question such as which written
   resolver mapping is associated with an existing route and which source should
   be examined before changing its behavior. Use `direction: "forward"`,
   `selector_basis: "route_literal"`, and the actual `route_path`. Capture what
   Claude concludes from the returned observations, direct evidence and
   qualifications. Check that it distinguishes written mapping evidence from
   canonical/runtime registration and does not promote unknown identity to fact.
2. **Targeted source acquisition / refinement.** Supply `source_files` using only
   actual returned or independently discovered authorized file paths, with explicit
   `workspaceRoot`. Refine the real question to the relevant owner/source rather
   than rediscovering the entire workspace. If useful, ask a reverse written-
   reference question with the actual reference text. Confirm that the answer
   keeps the narrowed source scope explicit; targeted completeness is not
   workspace-wide completeness or an absence proof outside that scope.
3. **Necessary follow-up only.** Observe whether Claude requests the right source
   or method body, handles qualified/unsupported evidence correctly, and reaches
   a useful development decision. Use the existing code-context tools on known
   paths when bodies are necessary. Record any redundant broad discovery, repeated
   acquisition or requests that lose qualifiers. Do not turn this into a benchmark
   matrix, corpus/grammar investigation or application implementation assignment.

The six-zero acquisition-counter result from the field report concerns its
absent-route/source-only workload. Positive evidence can require selected support
acquisition: record its actual counters and purpose under the existing contract,
rather than assuming all support counters must remain zero or silently permitting
legacy fallback/canonical publication. No new acquisition behavior is authorized.

## Evidence to return

Retain raw evidence locally; return a concise anonymized table for each question:

| Dimension | Record |
| --- | --- |
| Identity/settings | Actual tested executable SHA, reported ref/build features, effective contract/representation/worker limits, protection scope and observed peak |
| Practical latency | Tool round-trip and available server phase timings; distinguish model thinking/client time, cumulative worker durations and elapsed wall time |
| Model-facing consumption | Payload bytes and actual client token/context metrics only where observable; unavailable metrics remain unavailable, bytes are not measured tokens |
| Evidence interpretation | Whether Claude's answer correctly follows source/hash identity, direct versus qualified evidence, omissions, scope/currentness and refusal/unknown semantics |
| Qualification handling | Whether compact references and mandatory qualifications survive into the answer and any proposed development decision; note mistaken certainty or false absence |
| Follow-up acquisition | Number, scope and purpose of subsequent tool/source requests; source counts/bytes where available; whether targeting reduced unnecessary work |
| Task usefulness | Concrete question answered, decision unblocked, necessary manual reconstruction, remaining uncertainty and any misleading/unhelpful result |

Save the actual question, tool request/response, relevant Claude answer and necessary
follow-ups on the originating machine. Describe any partial response or protection
stop truthfully. A failed or unhelpful interaction remains evidence; do not retry
automatically, loosen protections or change defaults to obtain a favorable outcome.
Do not infer interactive utility from the completed absent-route benchmark alone.

## Scope and return disposition

No synchronization optimization, persistent worker pool, mutable freshness cache,
stat-only substitution or removal of independent content validation. No additional
optimization increment, repeated local verification/build campaign, full local CI,
consolidated suite, AF-PERF or full feature matrix. Optional cold width-eight
observation remains backlog, not an added pilot requirement. Do not disable endpoint
protection, alter cache settings, manufacture coldness, transfer proprietary source,
commit, push, open a PR, merge or deploy under this directive.

Return pilot evidence for owner disposition. The pilot is authorized, not already
passed; it does not itself close #190 or #191. MaxHeadRoom awaits those results.
