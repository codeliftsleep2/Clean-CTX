//! Written HttpClient calls attached to observable initializer markers.
use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_this_property_binding::parameter_properties;
use crate::ir::typescript_type_import_binding::bind_type_reference_in_tree;
use crate::ir::typescript_value_import_binding::bind_value_callee_in_tree;
#[cfg(feature = "angular")]
use crate::{
    ir::typescript_resolution::{
        Resolution, TypeScriptAuthority, constructor_parameters::ConstructorParameter,
    },
    layers::meta::canonical_endpoint::{CanonicalDeclaration, InvocationOccurrence},
    semantic_intelligence::{
        reconcile_equivalent,
        typescript::{Operation, written_string},
    },
};
#[cfg(feature = "angular")]
use std::collections::HashMap;
use tree_sitter::Node;

#[cfg(feature = "angular")]
#[derive(Debug)]
pub(crate) struct RequestFact {
    pub(crate) invocation: InvocationOccurrence,
    pub(crate) client_type: CanonicalDeclaration,
    pub(crate) framework_version: String,
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) path_span: SourceSpan,
}

#[cfg(feature = "angular")]
pub(super) struct HttpOperation<'a> {
    authority: &'a TypeScriptAuthority,
    parameters: HashMap<(usize, usize), Option<&'a ConstructorParameter>>,
    clients: HashMap<(usize, usize), Option<(CanonicalDeclaration, String)>>,
}

#[cfg(feature = "angular")]
impl<'a> HttpOperation<'a> {
    pub(super) fn open(authority: &'a TypeScriptAuthority, source: &str) -> Option<Self> {
        let authority = Operation::open(
            authority,
            source,
            crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION,
            None,
        )
        .ok()?
        .authority();
        let mut parameters = HashMap::new();
        for parameter in &authority.constructor_parameters {
            if parameter.owner.source == authority.source
                && parameter.owner.source_hash == authority.source_hash
                && let Some(annotation) = parameter.annotation
            {
                parameters
                    .entry(annotation)
                    .and_modify(|slot| *slot = None)
                    .or_insert(Some(parameter));
            }
        }
        Some(Self {
            authority,
            parameters,
            clients: HashMap::new(),
        })
    }
}

pub(super) fn origin(
    file: &str,
    source: &str,
    root: Node<'_>,
    field: Node<'_>,
    call: Node<'_>,
    #[cfg(feature = "angular")] native: Option<&mut HttpOperation<'_>>,
    #[cfg(feature = "angular")] observe: &mut impl FnMut(RequestFact),
) -> Option<String> {
    if field.kind() != "public_field_definition"
        || optional(call)
        || field
            .children(&mut field.walk())
            .any(|child| child.kind() == "static")
    {
        return None;
    }
    let bytes = source.as_bytes();
    let callee = member(call.child_by_field_name("function")?)?;
    let receiver = member(callee.child_by_field_name("object")?)?;
    if receiver.child_by_field_name("object")?.kind() != "this" {
        return None;
    }
    let method = callee
        .child_by_field_name("property")?
        .utf8_text(bytes)
        .ok()?;
    if !matches!(
        method,
        "get" | "post" | "put" | "patch" | "delete" | "head" | "options" | "request"
    ) {
        return None;
    }
    let client = receiver
        .child_by_field_name("property")?
        .utf8_text(bytes)
        .ok()?;
    let body = field.parent().filter(|node| node.kind() == "class_body")?;
    let class = body.parent()?;
    let parameters = parameter_properties(class, client, bytes);
    let mut fields = body
        .named_children(&mut body.walk())
        .filter(|candidate| {
            candidate
                .child_by_field_name("name")
                .and_then(|name| name.utf8_text(bytes).ok())
                == Some(client)
        })
        .collect::<Vec<_>>();
    let proved = match (parameters.as_slice(), fields.pop(), fields.is_empty()) {
        ([(_, Some(ty))], None, true) => bind_type_reference_in_tree(file, source, *ty, root, true)
            .is_some_and(|binding| {
                binding.module_specifier() == "@angular/common/http"
                    && binding.imported_symbol_name() == "HttpClient"
            }),
        ([], Some(field), true) => injected_client(file, source, root, field),
        _ => false,
    };
    if !proved {
        return None;
    }
    let args = call
        .child_by_field_name("arguments")
        .filter(|node| node.kind() == "arguments")?;
    let arguments = args
        .named_children(&mut args.walk())
        .filter(|arg| arg.kind() != "comment")
        .collect::<Vec<_>>();
    if arguments
        .iter()
        .any(|argument| argument.kind() == "spread_element")
    {
        return None;
    }
    #[cfg(feature = "angular")]
    if let (Some(operation), [(_, Some(annotation))]) = (native, parameters.as_slice())
        && let Some(fact) = request_fact(operation, source, call, method, &arguments, *annotation)
    {
        observe(fact);
    }
    let url = if method == "request" {
        let method = arguments.first()?.utf8_text(bytes).ok()?;
        let url = arguments.get(1)?.utf8_text(bytes).ok()?;
        format!("{method}, {url}")
    } else {
        arguments.first()?.utf8_text(bytes).ok()?.to_owned()
    };
    Some(format!("http.{method}({url})"))
}

#[cfg(feature = "angular")]
fn request_fact(
    operation: &mut HttpOperation<'_>,
    source: &str,
    call: Node<'_>,
    api: &str,
    arguments: &[Node<'_>],
    annotation: SourceSpan,
) -> Option<RequestFact> {
    let authority = operation.authority;
    let literal = |node: &Node<'_>| {
        (node.kind() == "string" && !node.has_error()).then_some(())?;
        written_string(
            source,
            SourceSpan::new(node.start_byte(), node.end_byte()).ok()?,
        )
    };
    let (method, path_node) = if api == "request" {
        let [method, path, ..] = arguments else {
            return None;
        };
        (literal(method)?, path)
    } else {
        (api.to_ascii_uppercase(), arguments.first()?)
    };
    let path = literal(path_node)?;
    if !matches!(
        method.as_str(),
        "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS"
    ) || !path.starts_with('/')
        || path.starts_with("//")
        || path.contains(['?', '#', '\\'])
    {
        return None;
    }
    let key = (annotation.start_byte(), annotation.end_byte());
    let (client, version) = operation
        .clients
        .entry(key)
        .or_insert_with(|| {
            let parameter = operation.parameters.get(&key)?.as_ref()?;
            let Some(Resolution::Resolved(client)) = &parameter.type_resolution else {
                return None;
            };
            let (version, _, _) = reconcile_equivalent(
                crate::angular_meta::class_role_authority::public_entry_receipts(
                    authority,
                    client,
                    "@angular/common",
                    "@angular/common/http",
                    "HttpClient",
                    crate::ir::typescript_resolution::Namespace::Type,
                ),
            )
            .ok()?;
            Some((client.into(), version.into()))
        })
        .as_ref()?;
    Some(RequestFact {
        invocation: InvocationOccurrence {
            source: authority.source.clone(),
            source_hash: authority.source_hash.clone(),
            start: call.start_byte(),
            end: call.end_byte(),
        },
        client_type: client.clone(),
        framework_version: version.clone(),
        method,
        path,
        path_span: SourceSpan::new(path_node.start_byte(), path_node.end_byte()).ok()?,
    })
}

fn injected_client(file: &str, source: &str, root: Node<'_>, field: Node<'_>) -> bool {
    let result = || {
        if field.kind() != "public_field_definition"
            || field
                .children(&mut field.walk())
                .any(|child| child.kind() == "static")
        {
            return None;
        }
        let initializer = field.child_by_field_name("value")?;
        if initializer.kind() != "call_expression" || optional(initializer) {
            return None;
        }
        let inject = initializer.child_by_field_name("function")?;
        let arguments = initializer.child_by_field_name("arguments")?;
        let mut cursor = arguments.walk();
        let mut args = arguments
            .named_children(&mut cursor)
            .filter(|arg| arg.kind() != "comment");
        let client = args.next()?;
        if args.next().is_some() {
            return None;
        }
        Some(
            binding(file, source, root, inject)? == ("@angular/core".into(), "inject".into())
                && binding(file, source, root, client)?
                    == ("@angular/common/http".into(), "HttpClient".into()),
        )
    };
    result().unwrap_or(false)
}

fn binding(file: &str, source: &str, root: Node<'_>, node: Node<'_>) -> Option<(String, String)> {
    let span = SourceSpan::new(node.start_byte(), node.end_byte()).ok()?;
    bind_value_callee_in_tree(file, source, root, span, node.kind() == "member_expression")
}

fn optional(node: Node<'_>) -> bool {
    node.children(&mut node.walk())
        .any(|child| matches!(child.kind(), "optional_chain" | "?."))
}

fn member(node: Node<'_>) -> Option<Node<'_>> {
    (node.kind() == "member_expression" && !optional(node)).then_some(node)
}

#[cfg(test)]
#[path = "../../tests/angular_meta/http_initializer.rs"]
mod tests;
