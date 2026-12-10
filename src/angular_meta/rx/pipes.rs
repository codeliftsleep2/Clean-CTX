// RxJS pipe-chain and static-combinator extraction.

use super::{CombinatorDecl, ObservableDecl, PipeChain, PipeOperator, RxJsKind, RxShape};
use crate::ir::invocation_evidence::{
    InvocationEvidenceView, InvocationOccurrence, SourceSpan, WrittenCallee,
};
use crate::ir::typescript_value_import_binding::bind_value_callee_in_tree;
use crate::meta_util::LexicalRegions;

/// Structural pipe discovery and ordered argument boundaries. Owner resolution
/// remains the existing RxJS textual policy, outside this migrated slice.
pub(super) fn extract_pipe_chains(
    source: &str,
    shape: &mut RxShape,
    lexical_regions: &LexicalRegions,
    evidence: &InvocationEvidenceView<'_>,
    root: Option<tree_sitter::Node<'_>>,
) {
    let calls: std::collections::BTreeMap<_, _> = evidence
        .occurrences()
        .iter()
        .map(|call| (call.span(), call))
        .collect();
    let mut pipes = evidence
        .occurrences()
        .iter()
        .filter_map(|call| {
            let WrittenCallee::Member { receiver, terminal } = call.callee() else {
                return None;
            };
            (evidence.slice(*terminal).ok()? == "pipe").then_some((call, *receiver, *terminal))
        })
        .collect::<Vec<_>>();
    pipes.sort_by_key(|(_, _, terminal)| terminal.start_byte());
    let mut consumed_until = 0;
    for (call, receiver, terminal) in pipes {
        // Preserve legacy outer-body advancement: a pipe inside an operator
        // callback is not separately emitted; receiver chains still are.
        if terminal.start_byte() < consumed_until {
            continue;
        }
        consumed_until = call.span().end_byte();
        let owner = pipe_owner(source, receiver.end_byte(), lexical_regions);
        let operators = call
            .arguments()
            .iter()
            .filter_map(|argument| {
                let written = evidence.slice(argument.span()).ok()?;
                let bound = calls
                    .get(&argument.span())
                    .and_then(|call| rx_import(evidence, source, root?, call));
                parse_operator(written, bound.as_deref())
            })
            .collect::<Vec<_>>();
        if operators.is_empty() {
            continue;
        }
        if owner != "?" && !shape.observables.iter().any(|o| o.name == owner) {
            shape.observables.push(ObservableDecl {
                name: owner.clone(),
                source: None,
                type_param: None,
            });
        }
        shape.pipes.push(PipeChain { owner, operators });
    }
}

fn pipe_owner(source: &str, pipe_start: usize, lexical_regions: &LexicalRegions) -> String {
    let before = &source[..pipe_start];
    let statement_start = before.rfind([';', '{', '}']).map_or(0, |index| index + 1);
    let statement = before[statement_start..].trim();

    if let Some(eq_index) = statement.rfind('=') {
        if let Some(owner) = assignment_owner(&statement[..eq_index]) {
            return owner;
        }
    }

    enclosing_method_name(source, pipe_start, lexical_regions)
        .or_else(|| expression_owner(statement))
        .unwrap_or_else(|| "?".to_string())
}

fn assignment_owner(lhs: &str) -> Option<String> {
    let name_part = lhs.split(':').next().unwrap_or(lhs).trim();
    let candidate = name_part.split_whitespace().rfind(|word| {
        !matches!(
            *word,
            "private" | "public" | "protected" | "readonly" | "static" | "const" | "let" | "var"
        )
    })?;
    let candidate = candidate.trim();
    (!candidate.is_empty() && candidate != "=" && candidate != ":").then(|| candidate.to_string())
}

fn expression_owner(statement: &str) -> Option<String> {
    statement
        .split_whitespace()
        .next_back()
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "return" && *value != ")" && *value != "}")
        .map(str::to_string)
}

fn enclosing_method_name(
    source: &str,
    position: usize,
    lexical_regions: &LexicalRegions,
) -> Option<String> {
    let bytes = source.as_bytes();
    let mut cursor = position;
    let mut closed_depth = 0usize;

    while cursor > 0 {
        cursor -= 1;
        match bytes[cursor] {
            b'}' if !lexical_regions.contains(cursor) => {
                closed_depth += 1;
            }
            b'{' if !lexical_regions.contains(cursor) => {
                if closed_depth > 0 {
                    closed_depth -= 1;
                } else if let Some(name) = method_name_before_brace(source, cursor) {
                    return Some(name);
                }
            }
            _ => {}
        }
    }
    None
}

fn method_name_before_brace(source: &str, brace: usize) -> Option<String> {
    let prefix = &source[..brace];
    let head_start = prefix.rfind([';', '{', '}']).map_or(0, |index| index + 1);
    let head = prefix[head_start..].trim();
    let (params_open, _) = crate::compaction::method::find_method_params(head)?;
    let parts = crate::compaction::signature::split_head_parts(head, params_open)?;
    if matches!(
        parts.bare_name,
        "if" | "for" | "while" | "switch" | "catch" | "with"
    ) {
        return None;
    }
    Some(parts.bare_name.to_string())
}

/// Parse a single operator expression (e.g. `switchMap(x => x.getUsers())`).
fn parse_operator(op_text: &str, bound: Option<&str>) -> Option<PipeOperator> {
    let trimmed = op_text.trim().trim_end_matches(')').trim();
    if trimmed.is_empty() {
        return None;
    }

    // The operator name is the first word before '('
    let paren_idx = trimmed.find('(')?;
    let name = &trimmed[..paren_idx];
    let args = &trimmed[paren_idx + 1..];

    if name.is_empty() {
        return None;
    }

    // Determine the RxJsKind from the operator name
    let kind = bound.map_or(RxJsKind::PipeRx, operator_to_kind);

    // Build arg summary (High fidelity only — we store it but
    // the caller decides fidelity)
    let arg_summary = if args.is_empty() {
        None
    } else {
        // Truncate long arguments
        let summary = if args.len() > 40 {
            let mut end = 37;
            while !args.is_char_boundary(end) {
                end -= 1;
            }
            format!("{}...", &args[..end])
        } else {
            args.to_string()
        };
        Some(summary)
    };

    Some(PipeOperator {
        kind,
        operator_name: bound.unwrap_or(name).to_string(),
        arg_summary,
    })
}

/// Map an operator name to its RxJsKind.
fn operator_to_kind(name: &str) -> RxJsKind {
    match name {
        "map" | "mergeMap" | "switchMap" | "concatMap" | "exhaustMap" => RxJsKind::Map,
        "tap" | "do" => RxJsKind::Tap,
        "filter" => RxJsKind::Filter,
        "catchError" | "catch" => RxJsKind::Catch,
        "finalize" | "finally" => RxJsKind::Finalize,
        "delay" | "debounceTime" | "throttleTime" | "sampleTime" | "auditTime" => RxJsKind::Delay,
        "combineLatest" | "forkJoin" | "zip" | "race" | "merge" | "concat" => RxJsKind::Combine,
        "share" | "shareReplay" | "publish" | "publishReplay" | "multicast" => RxJsKind::Share,
        "firstValueFrom" | "lastValueFrom" | "toPromise" => RxJsKind::To,
        "withLatestFrom" => RxJsKind::With,
        "scan" | "reduce" => RxJsKind::Scan,
        "distinctUntilChanged" | "distinct" | "distinctUntilKeyChanged" => RxJsKind::Distinct,
        "retry" | "retryWhen" => RxJsKind::Retry,
        _ => RxJsKind::PipeRx, // fallback — generic pipe operator
    }
}

/// Extract supported native combinators with exact written argument boundaries.
pub(super) fn extract_combinators(
    source: &str,
    shape: &mut RxShape,
    evidence: &InvocationEvidenceView<'_>,
    root: tree_sitter::Node<'_>,
) {
    let mut covered_until = 0;
    for call in evidence.occurrences() {
        if call.span().start_byte() < covered_until {
            continue;
        }
        let Some(name) = rx_import(evidence, source, root, call).filter(|name| {
            matches!(
                name.as_str(),
                "combineLatest" | "forkJoin" | "merge" | "zip" | "race"
            )
        }) else {
            continue;
        };
        let Some(args) = call
            .arguments()
            .iter()
            .map(|argument| evidence.slice(argument.span()).ok().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        covered_until = call.span().end_byte();
        shape.combinators.push(CombinatorDecl {
            kind: RxJsKind::Combine,
            name,
            args,
        });
    }
}

fn rx_import(
    evidence: &InvocationEvidenceView<'_>,
    source: &str,
    root: tree_sitter::Node<'_>,
    call: &InvocationOccurrence,
) -> Option<String> {
    let (span, member) = match call.callee() {
        WrittenCallee::Free { terminal } => (*terminal, false),
        WrittenCallee::Member { receiver, terminal } => (
            SourceSpan::new(receiver.start_byte(), terminal.end_byte()).ok()?,
            true,
        ),
        WrittenCallee::Unsupported { .. } => return None,
    };
    let (module, name) =
        bind_value_callee_in_tree(evidence.source_id(), source, root, span, member)?;
    matches!(module.as_str(), "rxjs" | "rxjs/operators").then_some(name)
}
