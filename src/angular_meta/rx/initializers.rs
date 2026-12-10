//! Written RxJS creation and constructor initializers for context presentation.
use super::{ObservableDecl, RxShape, SubjectDecl, SubjectKind};
use crate::ir::invocation_evidence::SourceSpan;
use tree_sitter::Node;

pub(super) fn extract(file: &str, source: &str, root: Node<'_>, shape: &mut RxShape) {
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        let children: Vec<_> = node.named_children(&mut node.walk()).collect();
        pending.extend(children.into_iter().rev());
        let Some((name, initializer)) = declaration(node, source.as_bytes()) else {
            continue;
        };
        let constructor = initializer.kind() == "new_expression";
        if !constructor
            && let Some(origin) = super::http::origin(file, source, root, node, initializer)
        {
            add_observable(shape, name, origin, None);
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
            add_observable(shape, name, imported, type_param);
        }
    }
}

fn add_observable(shape: &mut RxShape, name: &str, source: String, type_param: Option<String>) {
    if let Some(observable) = shape
        .observables
        .iter_mut()
        .find(|observable| observable.name == name && observable.source.is_none())
    {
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

fn declaration<'tree, 'source>(
    node: Node<'tree>,
    source: &'source [u8],
) -> Option<(&'source str, Node<'tree>)> {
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
    let value = node.child_by_field_name("value")?;
    if !matches!(value.kind(), "new_expression" | "call_expression")
        || value
            .children(&mut value.walk())
            .any(|child| matches!(child.kind(), "optional_chain" | "?."))
    {
        return None;
    }
    Some((name.utf8_text(source).ok()?, value))
}
