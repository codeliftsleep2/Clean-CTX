# Engineering Constitution

Agent MaxHeadRoom · Owner directive applies during protected admission

## Universal principles

1. **Correctness and evidence.** Preserve behavioral contracts, data integrity and trust before optimizing time, memory, tokens or code size. Base decisions on observed evidence. Preserve distinctions between established, ambiguous, incomplete, unsupported, stale and inapplicable outcomes. Missing evidence cannot establish a negative claim.
2. **Canonical ownership.** Assign every production responsibility an owner. Inspect existing paths before adding one. Prefer direct reuse, extension, and consolidation in that order. Introduce or replace a capability when existing boundaries cannot meet the requirement. Justify distinct implementations by differences in responsibility, authority or behavior.
3. **Modularity and separation.** Use cohesive modules and controlled dependency directions. Keep evidence, interpretation, execution, persistence and presentation responsibilities distinct. Use typed canonical identities across those boundaries. Presentation must preserve qualification.
4. **Deduplication.** Maintain one authoritative knowledge definition per responsibility. Normalize compatible demands before acquisition and evaluation. Include all material identity, scope, revision, compatibility and qualification inputs in reuse keys. Preserve independent provenance and diagnostics. Remove redundant production paths after verification.
5. **Determinism and lifecycle.** Make qualification and conflict handling explicit. Check the authority, identity and dependencies consumed by state transitions. Preserve unrelated compatible state. Cover replacement, invalidation, retirement, restore, recovery and revocation. Where uniqueness depends on candidate coverage, retain the consumed coverage and distinguish a complete empty set from incomplete evidence.
6. **Trust and proportional work.** Keep external execution, privileged operations and access within their authorization boundaries. Use bounded, indexed and incremental work where appropriate. Measure material costs with matched inputs and include acquisition, maintenance, invalidation and enclosing-operation costs.
7. **Coverage and completion.** Track version-specific obligations, authority, implementation, verification and static limits separately. Prevent regressions through focused, production-entry controls and actual execution receipts. Require parity, lifecycle and proportional performance evidence before retirement. An implementation that violates a governing authority remains incomplete.
8. **Enforcement integrity.** Preserve or strengthen controls. Changes to assertions, coverage, qualifying diagnostics or acceptance criteria require evidence and applicable authority. Goal execution grants neither protected amendment authority nor permission to suppress failed controls.

## Clean-CTX applicability

The repository contracts own Clean-CTX semantics and precedence. Apply the universal principles through each applicable contract. Use [PCG authoring](../agent/pcg-authoring.md) to retrieve controlling revisions, typed context and governing source bodies as needed.

| Responsibility | Canonical starting point |
| --- | --- |
| Semantic, framework and native authority, canonical identity and provenance | [Semantic Authority](SEMANTIC_AUTHORITY_ARCHITECTURE.md), [Canonical IR](CANONICAL_IR_AUTHORITY.md), [native and framework coverage](../semantic-coverage/README.md) |
| Catalogs, semantic domains, descriptors and protected relationship lifecycle | [Semantic Authority](SEMANTIC_AUTHORITY_ARCHITECTURE.md), [HTTP durable relationships](contracts/http-durable-relationships.md) |
| Workspace scope, dependency currentness, compatibility and recovery | [Workspace batch](contracts/workspace-batch.md), [Durable compatibility](contracts/durable-compatibility.md), [Persistence recovery](contracts/persistence-recovery.md) |
| Trust, network effects, acquisition and presentation | [Network effects](contracts/network-effects.md), [Architectural invariants](../ARCHITECTURAL_INVARIANTS.md), [tooling](../agent/tooling.md) |
| Performance and verification | [Repository policy](../../AGENTS.md), [verification](../agent/verification.md) |
| Protected document admission, checking, supersession and retirement | [PCG document authoring](PCG_DOCUMENT_AUTHORING.md) |

Ordinary semantic execution consumes authorized, compatible evidence. External compiler and runtime acquisition stays explicit and independent. The [enforcement inventory](../agent/engineering-enforcement.md) identifies what existing controls prove and where review is required.

## Goal execution

Use the [goal convention](../agent/goals.md) to bind the authorized implementation and verification scope to current governing context. If authorities conflict, identify the exact conflict and controlling revisions, prepare any necessary protected amendment for the owner, and continue independent authorized work. Apply the owner directive while graph admission is pending. An admitted graph relationship requires the existing predecessor-bound owner grant and document check.

## Proposed PCG declaration

The declaration and registry rows are staged as a protected candidate. Compare the descriptor with the accepted predecessor and check complete current context after owner authorization.

```architecture-graph
node: AUTH.ENGINEERING_CONSTITUTION
kind: AUTHORITY
status: IMPLEMENTED
title: Engineering Constitution
track: REPOSITORY
artifact: docs/architecture/ENGINEERING_CONSTITUTION.md
consumes_authority:
  - AUTH.CANONICAL_IR
  - AUTH.DURABLE_COMPATIBILITY
  - AUTH.FINAL_VERIFICATION
  - AUTH.HTTP_DURABLE_RELATIONSHIPS
  - AUTH.NETWORK_EFFECTS
  - AUTH.PCG_DOCUMENTS
  - AUTH.PCG_PREAUTHORING
  - AUTH.PERSISTENCE_RECOVERY
  - AUTH.SEMANTIC_MODEL
  - AUTH.WORKSPACE_BATCH
knowledge_scope: authority
knowledge_content:
  - statement self#whole
```

Corpus candidate row `"docs/architecture/ENGINEERING_CONSTITUTION.md","AUTH.ENGINEERING_CONSTITUTION"`. Protection candidate row `AUTH.ENGINEERING_CONSTITUTION,statement,,whole`.
