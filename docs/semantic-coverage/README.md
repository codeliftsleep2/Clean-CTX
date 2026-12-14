# Native and framework coverage

Agent MaxHeadRoom · Issue #192

Each supported adapter and framework family needs a versioned inventory of applicable obligations. Use specifications, compiler behavior, grammar changes and native contracts. A parser version and a framework version are independent inputs. A semantic verification result covers the evidence and versions exercised by the test.

## Native inventory

The [native matrix](native-migration.tsv) covers TypeScript, C#, Java and Rust across 15 construct families. A family row records the scope and follow-on obligation. Each family still needs its applicable specification forms and interactions enumerated before it can be declared fully inventoried. Multiple obligations may refer to one grammar node because written occurrence, resolved identity and qualification are independent.

Each row records the native capability, implementation coverage, expected evidence outcome, verification status and limitation category independently. An implemented ambiguity or stale-evidence refusal can be complete. A runtime-dependent computed key has an inherent static limit, while a statically determined key can have an implementation gap. Broad rows awaiting implementation assessment use the unassessed status.

The focused control pins the dependency-published node schemas for TypeScript and TSX 0.23.2, C# and Java 0.23.5, and Rust 0.24.2. Review the applicable obligations before advancing a changed pin. The regression validates family presence, stable identities, outcome and limitation combinations, named nodes, implementation paths and test anchors. A linked control carries no execution status. Mark a row verified or failed only after reviewing that the control exercises the obligation and recording the result against the tested source and command. Receipt rows use tab-separated obligation ID, result, exact control reference, source identity and command. A recorded failure fails the inventory regression.

Report inventoried obligations, outstanding inventory scope, implementation coverage, qualified static limits, verification status and regressions independently. A family-presence check does not establish that every applicable construct within that family is inventoried. The matrix does not roll selectively enumerated obligations into an overall language completeness percentage.

## Framework inventory

The [framework migration matrix](framework-migration.tsv) links each scoped framework obligation to its native prerequisites. The regression rejects missing prerequisite IDs and rejects an authoritative inventory disposition when any required native obligation has a weaker disposition. This check governs inventory claims. Runtime catalog admission remains under the existing contract.

| ID | Version source and family | Established coverage | Remaining dispositions |
| --- | --- | --- | --- |
| angular.roles | Angular NgModule and standalone API reference. The resolved package supplies its version. | Exact export and owner proof for Component, Directive, Injectable, NgModule and Pipe. | Version-specific defaults and target variants need individual rows and verification. |
| angular.composition | Angular NgModule declarations, imports and exports. | Existing native projection and source-owned shadow differential. Written boolean proof is independent of class role. | Inventory imported metadata, arrays and spreads, cyclic composition, runtime factories, provider composition and standalone defaults. The protected descriptor remains open. |
| spring.mvc.direct-mapping | Spring Framework 7.0 MVC reference. The bounded compiler fixture uses Spring 6.1.4. | The compatibility path recognizes written annotation names. Shadow evaluation uses enrolled compiler evidence for direct method alternatives, one type prefix and catalog-qualified path aliases and defaults. | Operator receipts, project completeness, multi-valued type prefixes, inherited and custom composed annotations, and runtime registration remain open. |
| aspnet.mvc.routing | ASP.NET Core 8.0 controller routing reference. | Existing resolved external ancestry and attribute evidence for selected controller forms. | Inventory conventional routes, attribute routes, inheritance, action selection, token expansion, custom conventions and constructor binding. Framework applicability and protected route descriptors remain open. |

Authoritative framework references include [Angular NgModule](https://angular.dev/api/core/NgModule), [Spring Framework 7.0 request mapping](https://docs.spring.io/spring/reference/7.0/web/webmvc/mvc-controller/ann-requestmapping.html) and [ASP.NET Core 8.0 controller routing](https://learn.microsoft.com/en-us/aspnet/core/mvc/controllers/routing?view=aspnetcore-8.0).

The Spring inventory tracks written path members, type-prefix composition and runtime registration separately. The focused Rust and Spring stdio receipts in the [completion ledger](../../verification/research/issue-192/COMPLETION_PLAN.md) verify the bounded Spring 6.1.4 shadow slice. Registration still requires evaluated project coverage and independent runtime operation proof. The lexical compatibility path stays in place pending the family cutover gates.

## Verification and admission

Extend coverage by semantic family using alternate forms, ambiguity, incomplete evidence, version boundaries and production-entry tests. Use compiler differential and property-based controls when they can isolate an obligation. Reuse compatible native evidence across consumers. Continue catalog, compiler and lifecycle work as inventories expand.

## Definition of done

A native capability family is complete within a declared language and version scope when every applicable form has an evidence-backed disposition and every statically establishable obligation is implemented and verified against its governing semantics. For TypeScript invocation, assess the applicable call and construction forms, target and argument binding, interactions such as optional chaining and spread, and the limits on static resolution. A verified direct call establishes coverage for that form. Unsupported implementation gaps remain open obligations. Inherent static limits require verification that the adapter preserves written evidence and qualifies the unresolved result.

Dependent framework families inherit the limits of their native capabilities. Establish native evidence and reusable operators once. When those contracts can express a framework convention, deliver the mapping through a governed knowledge revision that can activate with the same executable. Keep specialized executable algorithms for semantics that require them.

Issue #192 applies this gate to families proposed for migration and retirement. Broader language coverage gaps remain tracked follow-on work.

The initial TypeScript invocation rows distinguish ordinary, optional, computed, constructor, super, tagged-template and import forms, plus written arguments, binding, generics, overloads, containment and parser recovery. The governing sources are the [ECMAScript expression grammar](https://tc39.es/ecma262/multipage/ecmascript-language-expressions.html), [TypeScript function semantics](https://www.typescriptlang.org/docs/handbook/2/functions.html) and [TypeScript 3.7 optional chaining](https://www.typescriptlang.org/docs/handbook/release-notes/typescript-3-7.html#optional-chaining). The current rows identify open obligations within those families. Substitution expressions in a tagged template require a separate receipt before they can be exposed as invocation arguments.

PCG admission and document-checker verification remain pending because the live PCG endpoint was unavailable. This initial inventory uses the existing parser, resolver and catalog admission contracts. Profile capability enforcement and automated detection of framework knowledge leakage remain implementation work.
