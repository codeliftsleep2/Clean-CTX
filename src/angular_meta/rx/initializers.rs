//! Written RxJS creation and constructor initializers for context presentation.
use super::{ObservableDecl, RxShape, SubjectDecl, SubjectKind};
use crate::ir::invocation_evidence::SourceSpan;
use tree_sitter::Node;

pub(super) fn extract(
    file: &str,
    source: &str,
    root: Node<'_>,
    shape: &mut RxShape,
    #[cfg(feature = "angular")] mut native: Option<&mut super::http::HttpOperation<'_>>,
    #[cfg(feature = "angular")] mut observe: impl FnMut(super::http::RequestFact),
) {
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        let children: Vec<_> = node.named_children(&mut node.walk()).collect();
        pending.extend(children.into_iter().rev());
        let Some(name) = declaration_name(node, source.as_bytes()) else {
            continue;
        };
        let annotated = observable_type(file, source, root, node).map(|type_param| {
            let index = shape.observables.len();
            shape.observables.push(ObservableDecl {
                name: name.to_owned(),
                source: None,
                type_param,
            });
            index
        });
        let Some(initializer) = node
            .child_by_field_name("value")
            .and_then(|value| initializer_origin(value, source.as_bytes()))
        else {
            continue;
        };
        let constructor = initializer.kind() == "new_expression";
        if !constructor
            && let Some(origin) = super::http::origin(
                file,
                source,
                root,
                node,
                initializer,
                #[cfg(feature = "angular")]
                native.as_deref_mut(),
                #[cfg(feature = "angular")]
                &mut observe,
            )
        {
            add_observable(shape, name, annotated, origin, None);
            continue;
        }
        let callee_field = if constructor {
            "constructor"
        } else {
            "function"
        };
        let Some(callee) = initializer.child_by_field_name(callee_field) else {
            continue;
        };
        let Ok(span) = SourceSpan::new(callee.start_byte(), callee.end_byte()) else {
            continue;
        };
        let Some((module, imported)) =
            crate::ir::typescript_value_import_binding::bind_value_callee_in_tree(
                file,
                source,
                root,
                span,
                callee.kind() == "member_expression",
            )
        else {
            continue;
        };
        if module != "rxjs" && !(module == "rxjs/ajax" && !constructor && imported == "ajax") {
            continue;
        }
        let type_param = initializer
            .named_children(&mut initializer.walk())
            .find(|node| node.kind() == "type_arguments")
            .and_then(|node| node.utf8_text(source.as_bytes()).ok())
            .and_then(|text| text.strip_prefix('<')?.strip_suffix('>'))
            .map(|text| text.trim().to_owned());
        if constructor {
            let kind = match imported.as_str() {
                "Subject" => SubjectKind::Subject,
                "BehaviorSubject" => SubjectKind::BehaviorSubject,
                "ReplaySubject" => SubjectKind::ReplaySubject,
                "AsyncSubject" => SubjectKind::AsyncSubject,
                _ => continue,
            };
            let initial_value = initializer
                .child_by_field_name("arguments")
                .and_then(|args| {
                    args.named_children(&mut args.walk())
                        .find(|arg| arg.kind() != "comment")
                })
                .and_then(|arg| arg.utf8_text(source.as_bytes()).ok())
                .map(str::to_owned);
            shape.subjects.push(SubjectDecl {
                name: name.to_owned(),
                kind,
                initial_value,
                type_param,
            });
        } else if matches!(
            imported.as_str(),
            "of" | "from"
                | "interval"
                | "timer"
                | "fromEvent"
                | "defer"
                | "empty"
                | "never"
                | "throwError"
                | "iif"
                | "merge"
                | "concat"
                | "race"
                | "zip"
                | "ajax"
        ) {
            add_observable(shape, name, annotated, imported, type_param);
        }
    }
}

fn add_observable(
    shape: &mut RxShape,
    name: &str,
    annotated: Option<usize>,
    source: String,
    type_param: Option<String>,
) {
    if let Some(index) = annotated {
        let observable = &mut shape.observables[index];
        observable.source = Some(source);
        if observable.type_param.is_none() {
            observable.type_param = type_param;
        }
    } else {
        shape.observables.push(ObservableDecl {
            name: name.to_owned(),
            source: Some(source),
            type_param,
        });
    }
}

fn declaration_name<'source>(node: Node<'_>, source: &'source [u8]) -> Option<&'source str> {
    if !matches!(
        node.kind(),
        "public_field_definition" | "variable_declarator"
    ) {
        return None;
    }
    let name = node.child_by_field_name("name")?;
    if !matches!(name.kind(), "identifier" | "property_identifier") {
        return None;
    }
    name.utf8_text(source).ok()
}

fn observable_type(
    file: &str,
    source: &str,
    root: Node<'_>,
    declaration: Node<'_>,
) -> Option<Option<String>> {
    use crate::ir::typescript_type_import_binding::bind_written_type_import_in_tree;
    let ty = declaration.child_by_field_name("type")?.named_child(0)?;
    let span = SourceSpan::new(ty.start_byte(), ty.end_byte()).ok()?;
    let binding = bind_written_type_import_in_tree(file, source, span, root)?;
    if binding.module_specifier() != "rxjs" || binding.imported_symbol_name() != "Observable" {
        return None;
    }
    Some(
        ty.named_children(&mut ty.walk())
            .find(|node| node.kind() == "type_arguments")
            .and_then(|node| node.utf8_text(source.as_bytes()).ok())
            .and_then(|text| text.strip_prefix('<')?.strip_suffix('>'))
            .map(|text| text.trim().to_owned()),
    )
}

fn initializer_origin<'tree>(mut value: Node<'tree>, source: &[u8]) -> Option<Node<'tree>> {
    loop {
        if !matches!(value.kind(), "call_expression" | "new_expression") || optional(value) {
            return None;
        }
        let Some(callee) = value.child_by_field_name("function") else {
            return Some(value);
        };
        let is_pipe = callee.kind() == "member_expression"
            && !optional(callee)
            && callee
                .child_by_field_name("property")
                .and_then(|property| property.utf8_text(source).ok())
                == Some("pipe");
        if !is_pipe {
            return Some(value);
        }
        value = callee.child_by_field_name("object")?;
        if value.kind() == "new_expression" {
            return None;
        }
    }
}

fn optional(node: Node<'_>) -> bool {
    node.children(&mut node.walk())
        .any(|child| matches!(child.kind(), "optional_chain" | "?."))
}
