//! Demanded syntax/reference facets, acquired by the existing snapshot resolver.
use super::demanded_occurrences::{DemandedOccurrence, DemandedValue};
use super::{DeclarationId, Resolution, Resolver};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[path = "declaration_facets/satisfies.rs"]
mod satisfies;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ExpressionFacet {
    pub start: usize,
    pub end: usize,
    pub value: ExpressionValue,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum ExpressionValue {
    Reference(Resolution),
    Array(Vec<ExpressionFacet>),
    Object(Vec<(String, ExpressionFacet)>),
    Spread(Box<ExpressionFacet>),
    Call(Box<ExpressionFacet>, Vec<ExpressionFacet>),
    Member(Box<ExpressionFacet>, String),
    Literal,
    /// Exact UTF-16 code units; containing facet and declaration retain the
    /// immutable source/hash/occurrence. No framework meaning is implied.
    StringValue(Vec<u16>),
    Boolean(bool),
    Unsupported(String),
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct DecoratorFacet {
    pub start: usize,
    pub end: usize,
    pub callee: ExpressionFacet,
    pub arguments: Vec<ExpressionFacet>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct DeclarationFacet {
    pub declaration: DeclarationId,
    pub decorators: Vec<DecoratorFacet>,
    pub initializer: Option<ExpressionFacet>,
    #[serde(default)]
    pub type_annotation: Option<ExpressionFacet>,
}

mod invocations;
mod objects;
mod resolve_mappings;
pub(crate) use invocations::InvocationFacet;
pub(crate) use resolve_mappings::ResolveMapping;

struct Demand<'a> {
    resolver: &'a mut Resolver,
    visited: BTreeSet<DeclarationId>,
    facets: BTreeMap<DeclarationId, DeclarationFacet>,
    packages: Vec<super::package_evidence::PackageExportEvidence>,
    fields: BTreeSet<String>,
    source_hashes: BTreeMap<std::path::PathBuf, String>,
    occurrences: BTreeMap<(std::path::PathBuf, usize, usize), DemandedOccurrence>,
    invocations: Vec<InvocationFacet>,
    invocation_sites: BTreeSet<(std::path::PathBuf, usize, usize)>,
    selections: Vec<super::arrow_selection::ArrowSelection>,
    mappings: Vec<ResolveMapping>,
}

type CaptureResult = (
    Vec<DeclarationFacet>,
    Vec<super::package_evidence::PackageExportEvidence>,
    Vec<DemandedOccurrence>,
    Vec<InvocationFacet>,
    Vec<super::arrow_selection::ArrowSelection>,
    Vec<ResolveMapping>,
);

pub(super) fn capture(
    resolver: &mut Resolver,
    request: &Path,
    declarations: &[DeclarationId],
    fields: &[&str],
    parameters: &[super::constructor_parameters::ConstructorParameter],
    selected_calls: &[(usize, usize)],
) -> CaptureResult {
    resolver.in_source_project(request, |resolver| {
        let mut demand = Demand {
            resolver,
            visited: BTreeSet::new(),
            facets: BTreeMap::new(),
            occurrences: BTreeMap::new(),
            source_hashes: BTreeMap::new(),
            packages: Vec::new(),
            invocations: Vec::new(),
            selections: Vec::new(),
            mappings: Vec::new(),
            invocation_sites: BTreeSet::new(),
            fields: fields.iter().map(|field| (*field).to_string()).collect(),
        };
        // Source-owned decorated classes are the demand roots. Dependencies are
        // visited only through their decorator arguments and array references.
        for id in declarations.iter().filter(|id| {
            matches!(
                id.kind.as_str(),
                "class_declaration" | "abstract_class_declaration"
            )
        }) {
            demand.declaration(id);
        }
        // Directly annotated source-owned callables and demanded array/object syntax
        // retain neutral declaration/type/initializer association. Framework
        // consumers still prove their exact native root; no role comes from shape.
        if let Some(tree) = demand.resolver.source_tree(request) {
            for id in declarations
                .iter()
                .filter(|id| id.kind == "variable_declarator")
            {
                if exact(tree.root_node(), id).is_some_and(|node| {
                    let annotated = node.child_by_field_name("type").is_some();
                    node.child_by_field_name("value").is_some_and(|value| {
                        if !annotated {
                            return !fields.is_empty()
                                && (satisfies::typed_root_candidate(
                                    demand.resolver,
                                    request,
                                    value,
                                ) || selected_merge_initializer(
                                    demand.resolver,
                                    request,
                                    value,
                                    selected_calls,
                                ));
                        }
                        matches!(value.kind(), "arrow_function" | "function_expression")
                            || (!fields.is_empty()
                                && (matches!(value.kind(), "array" | "object")
                                    || (value.kind() == "call_expression"
                                        && value.child_by_field_name("function").is_some_and(
                                            |callee| {
                                                selected_calls.contains(&(
                                                    callee.start_byte(),
                                                    callee.end_byte(),
                                                ))
                                            },
                                        ))))
                    })
                }) {
                    demand.declaration(id);
                }
            }
        }
        // Only references demanded by retained parameter decorators are roots;
        // this does not enumerate unrelated program initializers.
        for argument in parameters
            .iter()
            .flat_map(|parameter| &parameter.decorator_facets)
            .flat_map(|decorator| &decorator.arguments)
        {
            if let ExpressionValue::Reference(Resolution::Resolved(id)) = &argument.value {
                demand.declaration(id);
            }
        }
        demand.capture_invocations(request, selected_calls);
        (
            demand.facets.into_values().collect(),
            demand.packages,
            demand.occurrences.into_values().collect(),
            demand.invocations,
            demand.selections,
            demand.mappings,
        )
    })
}

fn selected_merge_initializer(
    resolver: &mut super::Resolver,
    file: &Path,
    value: tree_sitter::Node<'_>,
    selected: &[(usize, usize)],
) -> bool {
    if !direct_call(value) {
        return false;
    }
    let Some(callee) = value.child_by_field_name("function") else {
        return false;
    };
    let key = (callee.start_byte(), callee.end_byte());
    if !selected.contains(&key) {
        return false;
    }
    let Some(source) = resolver.host.read(file) else {
        return false;
    };
    let Ok(span) = crate::ir::invocation_evidence::SourceSpan::new(key.0, key.1) else {
        return false;
    };
    matches!(resolver.value_reference_for_invocation(file, &source, span),
        Some(Resolution::Resolved(api)) if api.name == "mergeApplicationConfig")
}

fn direct_call(node: tree_sitter::Node<'_>) -> bool {
    node.kind() == "call_expression"
        && !node
            .children(&mut node.walk())
            .any(|child| matches!(child.kind(), "optional_chain" | "?."))
}

impl Demand<'_> {
    fn occurrence(
        &mut self,
        node: tree_sitter::Node<'_>,
        file: &Path,
        source: &str,
        value: DemandedValue,
    ) {
        let hash = self
            .source_hashes
            .entry(file.to_path_buf())
            .or_insert_with(|| crate::cache::content_hash(source.as_bytes()))
            .clone();
        self.occurrences.insert(
            (file.to_path_buf(), node.start_byte(), node.end_byte()),
            DemandedOccurrence {
                source: file.to_path_buf(),
                source_hash: hash,
                start: node.start_byte(),
                end: node.end_byte(),
                value,
            },
        );
    }

    fn declaration(&mut self, id: &DeclarationId) {
        if !matches!(
            id.kind.as_str(),
            "class_declaration" | "abstract_class_declaration" | "variable_declarator"
        ) || !self.visited.insert(id.clone())
        {
            return;
        }
        let Some(source) = self.resolver.host.read(&id.source) else {
            return;
        };
        if crate::cache::content_hash(source.as_bytes()) != id.source_hash {
            return;
        }
        let Some(tree) = self.resolver.source_tree(&id.source) else {
            return;
        };
        let Some(node) = exact(tree.root_node(), id) else {
            return;
        };
        let mut decorators = Vec::new();
        let mut cursor = node.walk();
        let mut nodes: Vec<_> = node
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "decorator")
            .collect();
        if let Some(parent) = node
            .parent()
            .filter(|parent| parent.kind() == "export_statement")
        {
            let mut cursor = parent.walk();
            nodes.extend(
                parent
                    .named_children(&mut cursor)
                    .filter(|child| child.kind() == "decorator"),
            );
        }
        nodes.sort_by_key(|node| node.start_byte());
        for decorator in nodes {
            let mut cursor = decorator.walk();
            let Some(call) = decorator
                .named_children(&mut cursor)
                .find(|node| node.kind() == "call_expression")
            else {
                continue;
            };
            let Some(callee) = call.child_by_field_name("function") else {
                continue;
            };
            let callee = self.reference(callee, &id.source, &source, false);
            let arguments: Vec<ExpressionFacet> = call
                .child_by_field_name("arguments")
                .map(|args| {
                    let mut cursor = args.walk();
                    args.named_children(&mut cursor)
                        .filter(|node| node.kind() != "comment")
                        .map(|node| self.expression(node, &id.source, &source))
                        .collect()
                })
                .unwrap_or_default();
            self.occurrence(
                decorator,
                &id.source,
                &source,
                DemandedValue::Structure {
                    kind: "decorator".into(),
                    children: std::iter::once(("callee".into(), callee.start, callee.end))
                        .chain(
                            arguments
                                .iter()
                                .enumerate()
                                .map(|(i, a)| (format!("argument:{i}"), a.start, a.end)),
                        )
                        .collect(),
                },
            );
            decorators.push(DecoratorFacet {
                start: decorator.start_byte(),
                end: decorator.end_byte(),
                callee,
                arguments,
            });
        }
        // Only const initializers can supply immutable composition structure.
        let initializer = (node.kind() == "variable_declarator"
            && node.parent().is_some_and(|parent| {
                let mut cursor = parent.walk();
                parent.kind() == "lexical_declaration"
                    && parent
                        .children(&mut cursor)
                        .any(|child| child.kind() == "const")
            }))
        .then(|| {
            let value = node.child_by_field_name("value")?;
            let facet = self.expression(value, &id.source, &source);
            let unannotated_merge = node.child_by_field_name("type").is_none()
                && matches!(&facet.value, ExpressionValue::Call(callee, _)
                    if matches!(&callee.value, ExpressionValue::Reference(Resolution::Resolved(api))
                        if api.name == "mergeApplicationConfig"));
            (!unannotated_merge || direct_call(value)).then_some(facet)
        })
        .flatten();
        // Neutral exact annotation occurrence; no framework role is inferred.
        let type_annotation = node.child_by_field_name("type").and_then(|annotation| {
            let mut cursor = annotation.walk();
            let mut children = annotation.named_children(&mut cursor);
            let value = children.next()?;
            if children.next().is_some()
                || !matches!(value.kind(), "type_identifier" | "nested_type_identifier")
            {
                return None;
            }
            let span = crate::ir::invocation_evidence::SourceSpan::new(
                value.start_byte(),
                value.end_byte(),
            )
            .ok()?;
            let resolution = self.resolver.type_reference(&id.source, &source, span)?;
            self.occurrence(
                value,
                &id.source,
                &source,
                DemandedValue::TypeReference(resolution.clone()),
            );
            self.packages
                .extend(super::package_evidence::capture_in_namespace(
                    self.resolver,
                    &id.source,
                    &[(value.start_byte(), value.end_byte(), resolution.clone())],
                    super::Namespace::Type,
                ));
            Some(ExpressionFacet {
                start: value.start_byte(),
                end: value.end_byte(),
                value: ExpressionValue::Reference(resolution),
            })
        });
        let initializer_span = initializer.as_ref().map(|a| {
            self.satisfies_initializer(node, id, &source)
                .unwrap_or((a.start, a.end))
        });
        self.occurrence(
            node,
            &id.source,
            &source,
            DemandedValue::Declaration {
                id: id.clone(),
                is_const: initializer.is_some(),
                annotation: type_annotation
                    .as_ref()
                    .map(|a| (a.start, a.end))
                    .or_else(|| {
                        node.child_by_field_name("type")
                            .map(|written| (written.start_byte(), written.end_byte()))
                    }),
                initializer: initializer_span,
                decorators: decorators.iter().map(|d| (d.start, d.end)).collect(),
            },
        );
        self.facets.insert(
            id.clone(),
            DeclarationFacet {
                declaration: id.clone(),
                decorators,
                initializer,
                type_annotation,
            },
        );
    }

    fn reference(
        &mut self,
        node: tree_sitter::Node<'_>,
        file: &Path,
        source: &str,
        expand: bool,
    ) -> ExpressionFacet {
        let resolution =
            crate::ir::invocation_evidence::SourceSpan::new(node.start_byte(), node.end_byte())
                .ok()
                .and_then(|span| {
                    if self.invocation_sites.contains(&(
                        file.to_path_buf(),
                        node.start_byte(),
                        node.end_byte(),
                    )) {
                        self.resolver
                            .value_reference_for_invocation(file, source, span)
                    } else {
                        self.resolver.value_reference(file, source, span)
                    }
                })
                .unwrap_or_else(|| {
                    Resolution::Unresolved("No exact runtime reference authority".into())
                });
        self.occurrence(
            node,
            file,
            source,
            DemandedValue::Reference(resolution.clone()),
        );
        self.packages.extend(super::package_evidence::capture(
            self.resolver,
            file,
            &[(node.start_byte(), node.end_byte(), resolution.clone())],
        ));
        if expand {
            match &resolution {
                Resolution::Resolved(id) => self.declaration(id),
                Resolution::Merged(ids) => {
                    for id in ids {
                        self.declaration(id);
                    }
                }
                _ => {}
            }
        }
        ExpressionFacet {
            start: node.start_byte(),
            end: node.end_byte(),
            value: ExpressionValue::Reference(resolution),
        }
    }

    fn expression(
        &mut self,
        node: tree_sitter::Node<'_>,
        file: &Path,
        source: &str,
    ) -> ExpressionFacet {
        if matches!(node.kind(), "string" | "number" | "true" | "false" | "null")
            && !node.has_error()
            && let Ok(raw) = node.utf8_text(source.as_bytes())
        {
            self.occurrence(
                node,
                file,
                source,
                DemandedValue::Literal {
                    kind: node.kind().to_owned(),
                    text: raw.to_owned(),
                },
            );
        }
        let mut cursor = node.walk();
        let value = match node.kind() {
            "identifier" | "shorthand_property_identifier" => {
                return self.reference(node, file, source, true);
            }
            "member_expression" => {
                // A qualified namespace reference gets its native endpoint first.
                let reference = self.reference(node, file, source, true);
                if matches!(
                    &reference.value,
                    ExpressionValue::Reference(Resolution::Resolved(_) | Resolution::Merged(_))
                ) {
                    return reference;
                }
                match (
                    node.child_by_field_name("object"),
                    node.child_by_field_name("property"),
                ) {
                    (Some(object), Some(property)) => ExpressionValue::Member(
                        Box::new(self.expression(object, file, source)),
                        property
                            .utf8_text(source.as_bytes())
                            .unwrap_or_default()
                            .into(),
                    ),
                    _ => ExpressionValue::Unsupported(node.kind().into()),
                }
            }
            "array" => ExpressionValue::Array(
                node.named_children(&mut cursor)
                    .filter(|node| node.kind() != "comment")
                    .map(|node| self.expression(node, file, source))
                    .collect(),
            ),
            "object" => ExpressionValue::Object(self.object(node, file, source)),
            "spread_element" => node
                .named_child(0)
                .map(|child| {
                    ExpressionValue::Spread(Box::new(self.expression(child, file, source)))
                })
                .unwrap_or_else(|| ExpressionValue::Unsupported(node.kind().into())),
            "call_expression" => {
                match (
                    super::invocation_sites::ordinary_callee(node),
                    super::invocation_sites::ordinary_arguments(node),
                ) {
                    (Some(function), Some(args)) => {
                        let function = self.expression(function, file, source);
                        let mut cursor = args.walk();
                        let args = args
                            .named_children(&mut cursor)
                            .filter(|node| node.kind() != "comment")
                            .map(|node| self.expression(node, file, source))
                            .collect();
                        ExpressionValue::Call(Box::new(function), args)
                    }
                    _ => ExpressionValue::Unsupported(node.kind().into()),
                }
            }
            "parenthesized_expression" | "as_expression" | "satisfies_expression" => {
                if let Some(child) = node.named_child(0) {
                    return self.expression(child, file, source);
                }
                ExpressionValue::Unsupported(node.kind().into())
            }
            "true" => ExpressionValue::Boolean(true),
            "false" => ExpressionValue::Boolean(false),
            "string" if !node.has_error() => node
                .utf8_text(source.as_bytes())
                .ok()
                .and_then(super::string_literal::decode)
                .map(ExpressionValue::StringValue)
                .unwrap_or_else(|| ExpressionValue::Unsupported("unproved string literal".into())),
            "number" | "null" => ExpressionValue::Literal,
            _ => ExpressionValue::Unsupported(node.kind().into()),
        };
        let structure = match &value {
            ExpressionValue::Call(callee, args) => Some((
                "call",
                std::iter::once(("callee".into(), callee.start, callee.end))
                    .chain(
                        args.iter()
                            .enumerate()
                            .map(|(i, a)| (format!("argument:{i}"), a.start, a.end)),
                    )
                    .collect(),
            )),
            ExpressionValue::Member(object, name) => {
                Some(("member", vec![(name.clone(), object.start, object.end)]))
            }
            ExpressionValue::Spread(child) => {
                Some(("spread", vec![(String::new(), child.start, child.end)]))
            }
            ExpressionValue::Array(children) => Some((
                "array",
                children
                    .iter()
                    .map(|child| (String::new(), child.start, child.end))
                    .collect(),
            )),
            ExpressionValue::Object(fields) => Some((
                "object",
                fields
                    .iter()
                    .map(|(name, child)| (name.clone(), child.start, child.end))
                    .collect(),
            )),
            _ => None,
        };
        if let Some((kind, children)) = structure {
            self.occurrence(
                node,
                file,
                source,
                DemandedValue::Structure {
                    kind: kind.into(),
                    children,
                },
            );
        }
        ExpressionFacet {
            start: node.start_byte(),
            end: node.end_byte(),
            value,
        }
    }
}

fn exact<'a>(node: tree_sitter::Node<'a>, id: &DeclarationId) -> Option<tree_sitter::Node<'a>> {
    if node.start_byte() == id.start && node.end_byte() == id.end && node.kind() == id.kind {
        return Some(node);
    }
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| child.start_byte() <= id.start && child.end_byte() >= id.end)
        .find_map(|child| exact(child, id))
}
