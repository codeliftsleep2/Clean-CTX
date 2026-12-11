//! Demand-scoped invocation positions use the existing resolver and lexical binder.
use super::package_evidence::PackageExportEvidence;
use super::{Resolution, Resolver};
use crate::ir::invocation_evidence::SourceSpan;
use std::path::Path;

type CapturedInvocationSites = (
    Vec<(usize, usize, Resolution)>,
    Vec<PackageExportEvidence>,
    Vec<(usize, usize)>,
);

/// The grammar also uses call_expression for tagged templates. Their
/// substitutions do not have ordinary positional argument semantics.
pub(super) fn ordinary_arguments(node: tree_sitter::Node<'_>) -> Option<tree_sitter::Node<'_>> {
    node.child_by_field_name("arguments")
        .filter(|arguments| arguments.kind() == "arguments")
}

/// A grouping expression preserves the reference used as the callee.
/// Sequence expressions, assertions and other operands keep their own shape.
pub(super) fn ordinary_callee(call: tree_sitter::Node<'_>) -> Option<tree_sitter::Node<'_>> {
    let mut callee = call.child_by_field_name("function")?;
    while callee.kind() == "parenthesized_expression" {
        let mut cursor = callee.walk();
        let mut expressions = callee
            .named_children(&mut cursor)
            .filter(|node| node.kind() != "comment");
        let inner = expressions.next()?;
        if expressions.next().is_some() {
            return None;
        }
        callee = inner;
    }
    Some(callee)
}

fn is_angular_query_decorator(package: &str, export: &str) -> bool {
    package == "@angular/core"
        && matches!(
            export,
            "ViewChild" | "ContentChild" | "ViewChildren" | "ContentChildren"
        )
}

fn is_angular_field_decorator(package: &str, export: &str) -> bool {
    is_angular_query_decorator(package, export)
        || (package == "@angular/core" && matches!(export, "Input" | "Output"))
}

pub(super) fn capture(
    resolver: &mut Resolver,
    file: &Path,
    source: &str,
    apis: &[(&str, &str)],
) -> CapturedInvocationSites {
    let mut sites = Vec::new();
    let mut packages = Vec::new();
    let mut selected = Vec::new();
    if apis.is_empty() {
        return (sites, packages, selected);
    }
    let Some(tree) = resolver.source_tree(file) else {
        return (sites, packages, selected);
    };
    let mut pending = vec![tree.root_node()];
    let field_decorators = apis
        .iter()
        .any(|(package, export)| is_angular_field_decorator(package, export));
    while let Some(node) = pending.pop() {
        let mut cursor = node.walk();
        pending.extend(node.named_children(&mut cursor));
        if node.kind() != "call_expression" || node.has_error() {
            continue;
        }
        let Some(arguments) = ordinary_arguments(node) else {
            continue;
        };
        let Some(callee) = ordinary_callee(node) else {
            continue;
        };
        let Ok(span) = SourceSpan::new(callee.start_byte(), callee.end_byte()) else {
            continue;
        };
        let field_decorator = node.parent().is_some_and(|parent| {
            parent.kind() == "decorator"
                && parent
                    .parent()
                    .is_some_and(|field| field.kind() == "public_field_definition")
        });
        if field_decorator && !field_decorators {
            continue;
        }
        let lookup = if field_decorator {
            Resolver::value_reference_for_field_decorator
        } else {
            Resolver::value_reference_for_invocation
        };
        let Some(resolution @ Resolution::Resolved(_)) = lookup(resolver, file, source, span)
        else {
            continue;
        };
        let proof = super::package_evidence::capture(
            resolver,
            file,
            &[(callee.start_byte(), callee.end_byte(), resolution.clone())],
        );
        if !proof.iter().any(|package| {
            apis.binary_search(&(package.name.as_str(), package.declaration.name.as_str()))
                .is_ok()
                && if field_decorator {
                    is_angular_field_decorator(&package.name, &package.declaration.name)
                } else {
                    package.name != "@angular/core"
                        || !matches!(package.declaration.name.as_str(), "Input" | "Output")
                }
        }) {
            continue;
        }
        if !field_decorator {
            selected.push((callee.start_byte(), callee.end_byte()));
        }
        sites.push((callee.start_byte(), callee.end_byte(), resolution));
        let capture_arguments = !field_decorator
            || proof.iter().any(|package| {
                is_angular_query_decorator(&package.name, &package.declaration.name)
            });
        packages.extend(proof);
        if !capture_arguments {
            continue;
        }
        {
            let mut cursor = arguments.walk();
            let mut references = Vec::new();
            for argument in arguments.named_children(&mut cursor) {
                if matches!(argument.kind(), "identifier" | "member_expression") {
                    references.push(argument);
                } else if field_decorator && argument.kind() == "object" {
                    let mut cursor = argument.walk();
                    for property in argument
                        .named_children(&mut cursor)
                        .filter(|node| node.kind() == "pair")
                    {
                        let name = property
                            .child_by_field_name("key")
                            .and_then(|key| key.utf8_text(source.as_bytes()).ok());
                        if matches!(name, Some("read" | "'read'" | "\"read\""))
                            && let Some(value) =
                                property.child_by_field_name("value").filter(|node| {
                                    matches!(node.kind(), "identifier" | "member_expression")
                                })
                        {
                            references.push(value);
                        }
                    }
                }
            }
            for argument in references {
                let Ok(span) = SourceSpan::new(argument.start_byte(), argument.end_byte()) else {
                    continue;
                };
                if let Some(resolution) = lookup(resolver, file, source, span) {
                    sites.push((argument.start_byte(), argument.end_byte(), resolution));
                }
            }
        }
    }
    sites.sort_by_key(|(start, end, _)| (*start, *end));
    sites.dedup();
    selected.sort();
    selected.dedup();
    (sites, packages, selected)
}
