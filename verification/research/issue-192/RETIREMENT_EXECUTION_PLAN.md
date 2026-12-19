# Issue #192 — Production retirement execution plan

**Agent MaxHeadRoom**  
**Status:** Detailed retirement target inventory within the owner-selected infrastructure-first sequence.  
**Baseline:** `84e57921ce176cb892aad71ce6c95788cc64ae4d`.  
**Companion evidence:** [Post-Phase E retirement inventory](POST_PHASE_E_RETIREMENT_INVENTORY.md), [Phase E acceptance ledger](PHASE_E.md), [completion plan](COMPLETION_PLAN.md).

## 1. Objective and scope

Remove redundant production code that the existing semantic infrastructure can replace. Consolidate framework recognition, interpretation and projection using the admitted catalog, compiled plans, typed operators, native evidence, canonical artifacts and lifecycle infrastructure.

The previous release passed its focused and CI gates. This plan addresses remaining executable duplication. It defines a bounded retirement campaign using the architecture already implemented. It does not depend on building a general declarative relationship engine, comprehensive language coverage or completing new framework capabilities.

Review the exact symbol list below against current callers at implementation time. A candidate becomes eligible for deletion when its replacement covers every applicable production consumer, including embedded, installed, enrolled, unenrolled and written-only paths.

**Sequencing amendment:** Execute under the [unified infrastructure-first milestones](DECLARATIVE_EXPANSION_AND_RETIREMENT_PLAN.md#6-unified-infrastructure-first-milestones-and-execution-sequence). Complete E1-E8 foundation readiness in M1, migrate and compare all eligible R/F families in M2, then complete R1-R6 physical retirement together with the broader framework families in M3. The following R-series details remain the exact existing-architecture retirement targets. No separate early retirement campaign or final CI.

The two complete file-removal candidates contain 77 lines today. Further savings should come from retiring duplicate projection and recognition within larger files. Final reporting must distinguish gross deleted code from the replacement cost and identify remaining necessary code. No arbitrary line-count target.

## 2. Controlling obligations

Follow the [Engineering Constitution](../../../docs/architecture/ENGINEERING_CONSTITUTION.md), [Angular class-role authority](../../../docs/architecture/contracts/angular-class-role-catalog.md), [HTTP durable relationship authority](../../../docs/architecture/contracts/http-durable-relationships.md) and the existing semantic model, durable compatibility and recovery contracts.

The available Clean-CTX connector does not expose the PCG knowledge query. The source contracts were inspected during plan preparation; the last admitted Phase E reconciliation is historical evidence. This plan is an implementation proposal, not a new or amended protected authority. Before any protected semantic or relationship change, resolve current governing context and obtain the established predecessor-bound admission. Applicable publication requires the document checker. Retain all existing receipts.

- Preserve independently qualified native evidence, compatibility, exact identity and proof boundaries.
- Embedded or written compatibility knowledge must never become a fallback for an enrolled decision that is absent, ambiguous, stale, refused or unavailable.
- Preserve ordinary markers, canonical semantic facts, ordering and fidelity.
- Use unchanged executable identity across independently activated compatible knowledge revisions.
- Share acquisition and evaluation through existing operation-local owners. Do not add unrelated cache, traversal, persistence or graph mechanisms.
- Keep optional compiler/runtime acquisition external to normal execution.
- CI remains CI-owned. Batch operator verification at meaningful milestones and stop source edits while the user runs the batch.

## 3. Eligibility categories

| Category | Meaning | Action |
| --- | --- | --- |
| Ready for retirement after parity | Existing types, operators and output contract already express the responsibility. | Implement replacement and establish parity in M2; physically remove old code during coordinated M3 retirement. |
| Conditional retirement | The same conceptual output exists, but evidence shape, feature availability or presentation semantics differ. | Reuse the existing native owner and typed operators; delete only the portions proven equivalent. |
| Retain / outside current scope | A required native algorithm, distinct responsibility or unavailable output contract. | Record justification and dependencies. Any required new catalog output capability is covered by the companion infrastructure plan, subject to applicable protected admission. |

There is no assertion that any live production implementation can be removed unconditionally from the baseline.

## 4. Retirement target queue

### R1 — Canonical HTTP knowledge compilation

**Scope:** existing HTTP request and endpoint recipe types only.

1. Trace `src/angular_meta/rx/http_profile.rs::request_recipe` into `http.rs::written_http_call`, `request_fact` and the Rx artifact consumers.
2. Trace `src/dotnet_meta/semantic/aspnet_http_profile.rs::{identities,resolved_method,method_for_identity}` into `semantic/known_types.rs`, `semantic.rs`, `semantic/aspnet_http.rs` and CLR catalog candidates.
3. Treat `http-reference.json` and `aspnet-http-reference.json` as embedded bootstrap knowledge. Consolidate their compile/lookup through the existing catalog plan and typed `RequestRecipe` / `EndpointRecipe` compiler where that plan can express the existing policy. Preserve deterministic identity registration order and independent native evidence. Existing `compile_reference` is already a shared parser; avoid replacing it with a second framework-specific compiler.
4. Resolve applicable embedded or admitted plans before projection where the owner and currentness are known. Keep explicit weaker compatibility observations where installed authority is unavailable.
5. Delete each dedicated loader module and its module declaration when all callers now use the canonical compiled representation. Remove old-format JSON only after its replacement contains every existing recipe. Preserve an independently reviewed knowledge fixture for parity.

| Retirement ID | Exact target | Baseline lines | Disposition |
| --- | --- | ---: | --- |
| R1.1 | `src/angular_meta/rx/http_profile.rs` | 29 | Whole-file deletion candidate |
| R1.2 | `src/dotnet_meta/semantic/aspnet_http_profile.rs` | 48 | Whole-file deletion candidate; native identity bootstrap caller must be replaced |
| R1.3 | Legacy reference formats and their obsolete decode/lookup call sites | Measure actual diff | Delete once one canonical definition serves all callers |

**Feature boundary:** `semantic_intelligence` currently compiles under TypeScript or C# + dotnet, while some compatibility paths exist independently. The Angular and dotnet Cargo features imply their native language feature, but reduced/default configurations still matter for public compatibility modules. Check the actual cfg reachability. Avoid enabling additional features globally simply to remove a 29- or 48-line loader. If a loader remains the smallest justified adapter, record its remaining distinct responsibility and retire only duplicated logic. Do not create a generic compiler wrapper that costs more than the duplicate it replaces.

### R2 — Eliminate repeated HTTP consumer projection

**Depends on:** R1's canonical recipe representation.

- `src/angular_meta/rx/http.rs::written_http_call` currently preselects an embedded recipe; `request_fact` projects its method and path. `src/semantic_intelligence/catalog/shadow_http_consumer.rs::Observer::project` selects an installed rule and projects them again.
- Reuse the retained invocation, receiver proof and positional argument observations. Existing `RequestRecipe::project` and `project_method`, written literal selection and operation-local qualification are the canonical mechanism. Pin the applicable recipe in the existing owner operation. Coalesced equivalent rules should acquire/qualify one argument slot once with independent provenance.
- Remove obsolete `WrittenCall.recipe` or its separate selection path, and duplicate recipe interpretation inside the two projection paths, once every caller uses the shared result. Keep independently different projections when actually required by different admitted recipes; reuse compatible observations.
- Preserve `prove_client`, lexical class/assignment analysis and package/currentness witnesses. Preserve unrecognized invocation acquisition, including newly supported catalog APIs without a built-in recipe. Ordinary Rx marker behavior and qualified facts must survive a missing method or path.

**Gate:** native Angular artifact tests, exact positional selection before spread, same-executable API/slot revision changes, foreign receiver refusal, independently missing method/path, equivalent and overlapping demands, and durable consumer retirement. Check actual native/literal operation counts.

### R3 — Eliminate duplicate ASP.NET action interpretation

**Depends on:** R1's compiled endpoint verb identity lookup.

- `src/dotnet_meta/semantic/aspnet_http.rs::project`, `retain_occurrences`, `embedded_fact`, `action_route_fallback` and `src/dotnet_meta/semantic.rs::project_resolved_aspnet_edges` are the principal targets. Reuse one resolved action occurrence and verb decision for ordinary native ControllerAction projection and HTTP facts when evidence, plan and scope match.
- Inspect `RetainedEndpoint::Embedded` and `RetainedEndpoint::Occurrence`. Collapse the duplicate representation only if source-owned raw occurrences, independent method/route qualification and ordinary/native versus enrolled decisions can still be represented. Do not erase retained evidence merely because a catalog supplies a method.
- Reuse `project_occurrences`, exact attribute extraction and action span ownership. The catalog's `shadow_http_endpoint.rs::evaluate` and `reconcile_method_qualified` own installed-rule evaluation. Keep compiler reference and deployment proof independent.
- `src/dotnet_meta/aspnet.rs::extract_action_facts` and `extract_route` are conditional retirement candidates. The ordinary marker path also consumes method signatures, authorization and DTO information. Move shared recognition to the normalized action observation and preserve qualified written presentation. Delete helpers only when every ordinary marker consumer has equivalent output. Keep raw written behavior if the native proof operation cannot legitimately supply it.

**Gate:** all seven verbs, inherited/foreign/ambiguous attributes, method-only and route-template facts, MVC enrolled and unenrolled ordinary edges, native evidence reuse, independent proof refusal, marker fidelity, deployment ambiguity, compatibility retirement and stale restore. Compare exact action and parameter spans and source-owned snapshots. The CLR fixture must cover the actual ordinary action consumer, not just the HTTP composition result.

### R4 — Spring HTTP interpretation and ordinary metadata deduplication

**Depends on:** R1-R3 establishing the shared HTTP recipe boundary. Spring native evidence has distinct JVM semantics.

- Reconcile `spring_meta/annotations.rs::{decode_verb_mappings,parse_request_mappings,visit_mapping_fields}`, `annotations/capture.rs::MethodAnnotation::mappings`, `project_annotations` and `spring_meta/semantic.rs::project_edges` with the existing `EndpointRecipe` and `shadow_java_routes.rs::{select_written_route,project_route_alternatives}` operators.
- Compare the two paths at the field level: literal-first ordering, positional versus named values, aliases, competing explicit values, arrays, class-prefix alternatives, missing/default paths and unsupported shapes. The compiler-qualified path can refuse where a written marker can still present text.
- Extract only equivalent field/route transformation into the current HTTP operator owner. Keep source extraction and evidence qualification with their owners. Have markers and ordinary edges reuse one capture and evaluated mapping interpretation.
- Retire redundant `decode_verb_mappings` / `parse_request_mappings` branches and duplicate ordinary endpoint classification only after identical observable legacy presentation for its supported inputs. If an interpretation genuinely differs, keep the small projection-specific operation and justify it.
- Keep written annotation vocabulary as the single existing JSON reference for ordinary Spring. Reuse its compiled roles for existing marker and edge consumers. Do not promote textual stereotypes, injection, bean or configuration data into compiler-authoritative facts. New installed output descriptors for those families remain outside this plan.

**Gate:** existing high/low fidelity markers and autowired output, body/class annotation ordering, Spring route recipe missing/competing members, equivalent/conflicting rules, one scan/one decode counters, authoritative JVM registration, third-framework HTTP composition, scoped retirement and restore. Retain compiler/classpath and runtime deployment provenance.

### R5 — Angular class-role and existing classification cleanup

Can begin independently of R2-R4.

- `src/angular_meta/class_role_reference.rs::written_role` currently builds a separate BTreeMap over the embedded Package. `native_plan` separately compiles that Package.
- The written lookup is a qualified presentation path and cannot simply call `Plan::classify` with fabricated PackageExport proof. Reuse validated compiled vocabulary and written export selection wherever the existing feature boundary permits. Remove the duplicate map construction and feature-disabled `Profile`/`WrittenRule` only if all written-only supported configurations keep equivalent behavior without inflating the executable or enabling a native parser.
- Consolidate the five established detection vocabulary entries in `detect.rs::STRONG_DECORATORS` and `decorator_scan::classify_decorator` through the canonical registration data if the cheap written prefilter retains its exact matching, ordering and weak-signal policy. Preserve other decorator kinds.
- Inspect `class_role_embedded.rs` and `class_role_catalog.rs` for duplicate lookup/evaluation only. The existing plan selection, role-generation dependency and protected PCG fast path are required infrastructure. Do not remove them.

**Gate:** all five role markers, exact native identity/version, refusal and ambiguity, enrolled/un-enrolled mixed owners, one shared role decision across constructors/injection/members, same-executable activation and native reuse, role removal and stale publication/restore, protected lookup currentness and cold cost.

### R6 — Final legacy reachability and footprint closure

- Recheck each touched production module's callers and feature conditions. Remove dead private helpers, obsolete module declarations and dependencies made unnecessary by R1-R5. Preserve public compatibility wrappers if real callers rely on their contracts; remove their duplicate implementation body.
- Check compile-time identity/recognition vocabulary against the embedded knowledge definitions touched by this plan. Record retained written prefilters explicitly. Do not add a second source of truth or a blanket source-string lint.
- Compare complete code changes against the pinned baseline using the same production inventory categories. Include added/replaced JSON separately. Identify files physically deleted, symbol bodies deleted, paths consolidated, net production lines and preserved native owners.
- Retain independent regression fixtures and exact receipts in place of retired executable oracles. Keep all prior accepted evidence and historical binary identities.

## 5. Explicit retained responsibilities

| Retained code or family | Reason |
| --- | --- |
| TypeScript/C#/Java native resolution, capture, source and version authority | Required to establish facts regardless of which rules apply |
| Existing Angular role operation, enrollment, compatibility and protected reconciliation | Required to pin authority and prevent invalid fallback or stale publication |
| HTTP route comparison, candidate partitions, bindings and deployment registration proof | Shared domain and native evidence responsibilities, required for established relationship identity |
| Canonical graph, SQLite reverse subscriptions, invalidation and checked restore | Existing durable owners |
| Angular template and styles, route recursion, provider composition, NgRx dataflow, forms shape and native type binding | Specialized algorithms and relationship outputs not fully expressible by current catalog |
| Spring stereotype/bean/injection/configuration semantics and other .NET framework projections | Current catalog HTTP and classification outputs are insufficient for general relationship projection |
| Marker formatting and public compatibility DTOs | Existing observable consumers; share interpreted facts where compatible |

Follow-on opportunities in the companion inventory require extending existing typed semantic projection contracts where necessary. They do not block this bounded deletion queue and should not be counted as deletions delivered by it.

## 6. Acceptance and verification

### Unified M2 — HTTP and role replacement parity

After M1 foundation readiness, implement the R1-R5 replacements as part of the unified M2 migration and parity sequence. Preserve existing reference implementations until M2 parity is established. Perform their physical retirement in M3 alongside the F-series targets. Keep intermediate checkpoints internal. Before operator execution, prepare one source-pinned focused batch. Use existing tracked regressions and existing production lifecycle harnesses; add a tracked control only for missing equivalence or work-count obligations. Relevant current controls from `Invoke-PhaseDFocusedVerification.ps1` include:

| Area | Existing focused controls |
| --- | --- |
| Consumer recipes | `semantic_catalog_http_recipe_slots_change_across_sqlite_activations`, `semantic_http_positional_selection_keeps_proof_before_spread` |
| HTTP authority | `semantic_http_batch_comparison_uses_artifact_facts_and_refuses_overstatement`, `semantic_catalog_http_endpoint_requires_its_own_proof_and_domain_revision`, `issue_192_http_reference_receipt_checks_produced_occurrence_and_assembly_revision` |
| CLR action | `semantic_http_aspnet_artifact_retains_exact_action_and_positional_template`, `r11_aspnet_attributes_resolve_role_route_and_actions_for_every_supported_spelling`, `r11_aspnet_attribute_shadows_and_competing_imports_fail_closed`, `issue_192_mvc_action_plan_changes_only_semantic_compatibility` |
| Spring ordinary and installed | `issue_192_spring_semantic_members_are_scanned_once_for_combined_roles`, `spring_rest_controller_with_mappings_e2e`, `test_all_mapping_annotations`, `issue_192_java_route_recipe_preserves_missing_and_competing_members`, `issue_192_java_endpoint_projections_coalesce_only_agreeing_routes` |
| Angular roles | `issue_192_angular_role_is_shared_by_constructor_injection_and_members`, `issue_192_angular_mixed_owners_share_package_observation`, `issue_192_class_role_generation_preserves_canonical_compatibility`, all five existing decorator marker controls |
| Lifecycle | `issue_192_reconciled_http_facts_follow_canonical_owner_replacement`, `issue_192_http_restore_receipt_requires_current_binding_authority_and_partitions`, `issue_192_durable_http_empty_partition_retires_only_subscribers_and_rolls_back`, `semantic_catalog_receipt_reproves_claim_after_compatible_activation_only` |

Reuse the existing focused wrapper and its live CLR/Angular/Spring/JVM options with pinned applicable fixtures. Run only impacted controls and actual production-entry comparisons; provide complete copy-pasteable commands at the milestone based on the final changes and current saved receipts. Preserve strict Clippy, build, relevant reduced-feature compatibility, exact work counts, same-executable activation and applicable document checking. Use historical receipts where inputs and changed code cannot invalidate their evidence. Avoid repeating a full historical research campaign.

### Unified M3 — Retirement and closure

Complete R1-R6 physical retirement with the eligible F-series targets and record the final retirement ledger. If R6 changes executable behavior, include affected controls in the final batch. Reuse the matched HTTP publication harness when changing production work; compare identical inputs, published rows, reverse subscriptions, operation counts, latency and memory. Preserve the distinction between measured outcomes and causal attribution. Full CI is the final publication gate and runs once on the final pushed source identity, subject to actual failures requiring repair.

## 7. Retirement ledger and completion criteria

Maintain this ledger in the execution report when implementing. A row is complete only when replacement parity, deletion and lifecycle/work evidence are recorded, or when a specific technical reason and retained scope have been established.

| ID | Expected retirement | State |
| --- | --- | --- |
| R1.1 | Angular HTTP loader | Pending replacement and parity |
| R1.2 | ASP.NET HTTP loader | Pending replacement, bootstrap and parity |
| R1.3 | Superseded profile formats and decode/lookup branches | Pending |
| R2 | Redundant request selection/projection and repeated literal work | Pending |
| R3 | Redundant verb/action interpretation, eligible textual extraction | Pending |
| R4 | Equivalent Spring mapping interpretation branches | Pending |
| R5 | Duplicate role vocabulary compilation/lookup | Pending feature and authority parity |
| R6 | Unused private helpers/dependencies and retirement inventory | Pending |

Completion requires:

- Every retirement row implemented or dispositioned with specific source/consumer/evidence reasoning.
- Superseded executable paths physically removed when parity is demonstrated, including ordinary consumers.
- Gross Rust additions, deletions and net physical line totals by category, using the Phase D/E inventory methodology.
- Specific before/after operation counts and matched production behavior where applicable.
- Preserved authority, provenance, lifecycle and same-executable knowledge activation.
- Focused receipts and final CI bound to the actual source identity; applicable PCG/document-checker status recorded.
- No fabricated performance or reduction claims. Explicitly distinguish the bounded completed retirement campaign from new declarative framework expansion.

Implement the queue continuously under the unified sequence, with consolidated verification at M1, M2 and M3. Escalate only genuine protected changes or unresolved architecture decisions.
