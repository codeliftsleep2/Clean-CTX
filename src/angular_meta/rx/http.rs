//! Written HttpClient calls attached to observable initializer markers.
use super::http_profile::request_recipe;
use crate::ir::invocation_evidence::SourceSpan;
use crate::ir::typescript_this_property_binding::parameter_properties;
use crate::ir::typescript_type_import_binding::bind_type_reference_in_tree;
use crate::ir::typescript_value_import_binding::bind_value_callee_in_tree;
use crate::layers::meta::http::{MethodSource, RequestRecipe};
#[cfg(feature = "angular")]
use crate::{
    ir::typescript_resolution::{
        Resolution, TypeScriptAuthority, constructor_parameters::ConstructorParameter,
    },
    layers::meta::canonical_endpoint::{CanonicalDeclaration, InvocationOccurrence},
    layers::meta::http::{Method, Path},
    semantic_intelligence::{
        reconcile_equivalent,
        typescript::{Operation, written_string},
    },
};
#[cfg(feature = "angular")]
use std::collections::HashMap;
use tree_sitter::Node;

#[cfg(feature = "angular")]
#[derive(Clone, Debug)]
pub(crate) struct RequestFact {
    pub(crate) invocation: InvocationOccurrence,
    pub(crate) client_type: CanonicalDeclaration,
    pub(crate) member: String,
    pub(crate) receiver_span: SourceSpan,
    pub(crate) injector_span: Option<SourceSpan>,
    pub(crate) framework_version: String,
    pub(crate) package_manifest: std::path::PathBuf,
    pub(crate) package_manifest_hash: String,
    pub(crate) method: Option<Method>,
    pub(crate) path: Option<Path>,
    pub(crate) path_span: Option<SourceSpan>,
    pub(crate) conditional: bool,
}

#[cfg(feature = "angular")]
pub(super) struct HttpOperation<'a> {
    authority: &'a TypeScriptAuthority,
    parameters: HashMap<(usize, usize), Option<&'a ConstructorParameter>>,
    receivers: HashMap<(usize, usize), HashMap<String, Option<ClientProof>>>,
}

#[cfg(feature = "angular")]
struct ClientProof {
    declaration: CanonicalDeclaration,
    version: String,
    package_manifest: std::path::PathBuf,
    package_manifest_hash: String,
    receiver_span: SourceSpan,
    injector_span: Option<SourceSpan>,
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
            receivers: HashMap::new(),
        })
    }

    pub(super) fn request(&mut self, source: &str, call: Node<'_>) -> Option<RequestFact> {
        if call.kind() != "call_expression" || call.has_error() {
            return None;
        }
        let written = written_http_call(source, call)?;
        let class = crate::ir::typescript_this_property_binding::lexical_instance_class(
            call,
            source.as_bytes(),
        )?;
        let receivers = self
            .receivers
            .entry((class.start_byte(), class.end_byte()))
            .or_default();
        if !receivers.contains_key(written.client) {
            let proof = prove_client(
                self.authority,
                &self.parameters,
                class,
                written.client,
                source,
            );
            receivers.insert(written.client.to_owned(), proof);
        }
        let proof = receivers.get(written.client)?.as_ref()?;
        request_fact(self.authority, proof, source, call, &written)
    }
}

pub(super) fn origin(
    file: &str,
    source: &str,
    root: Node<'_>,
    field: Node<'_>,
    call: Node<'_>,
) -> Option<String> {
    if field.kind() != "public_field_definition"
        || field
            .children(&mut field.walk())
            .any(|child| child.kind() == "static")
    {
        return None;
    }
    let written = written_http_call(source, call)?;
    if written.conditional
        || written
            .arguments
            .iter()
            .any(|argument| argument.kind() == "spread_element")
    {
        return None;
    }
    let bytes = source.as_bytes();
    let client = written.client;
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
    let recipe = written.recipe?;
    let path = written
        .arguments
        .get(recipe.path_argument)?
        .utf8_text(bytes)
        .ok()?;
    let (method, url) = match recipe.method {
        MethodSource::Fixed(method) => (method.as_str().to_ascii_lowercase(), path.to_owned()),
        MethodSource::Argument(index) => {
            let method = written.arguments.get(index)?.utf8_text(bytes).ok()?;
            (written.api.to_owned(), format!("{method}, {path}"))
        }
    };
    Some(format!("http.{method}({url})"))
}

struct WrittenCall<'a, 'tree> {
    api: &'a str,
    recipe: Option<&'static RequestRecipe>,
    client: &'a str,
    arguments: Vec<Node<'tree>>,
    conditional: bool,
}

fn written_http_call<'a, 'tree>(
    source: &'a str,
    call: Node<'tree>,
) -> Option<WrittenCall<'a, 'tree>> {
    let bytes = source.as_bytes();
    let callee = call
        .child_by_field_name("function")
        .filter(|node| node.kind() == "member_expression")?;
    let receiver = callee
        .child_by_field_name("object")
        .filter(|node| node.kind() == "member_expression")?;
    if receiver.child_by_field_name("object")?.kind() != "this" {
        return None;
    }
    let api = callee
        .child_by_field_name("property")?
        .utf8_text(bytes)
        .ok()?;
    let recipe = request_recipe(api);
    let client = receiver
        .child_by_field_name("property")?
        .utf8_text(bytes)
        .ok()?;
    let arguments = call
        .child_by_field_name("arguments")
        .filter(|node| node.kind() == "arguments")?;
    Some(WrittenCall {
        api,
        recipe,
        client,
        arguments: arguments
            .named_children(&mut arguments.walk())
            .filter(|node| node.kind() != "comment")
            .collect(),
        conditional: optional(call) || optional(callee) || optional(receiver),
    })
}

#[cfg(feature = "angular")]
fn prove_client(
    authority: &TypeScriptAuthority,
    parameters: &HashMap<(usize, usize), Option<&ConstructorParameter>>,
    class: Node<'_>,
    property: &str,
    source: &str,
) -> Option<ClientProof> {
    use crate::angular_meta::class_role_authority::{public_api, public_entry_receipts};
    use crate::ir::typescript_resolution::Namespace;

    let parameters_written = parameter_properties(class, property, source.as_bytes());
    let body = class.child_by_field_name("body")?;
    let mut cursor = body.walk();
    let mut members = body.named_children(&mut cursor).filter(|node| {
        node.child_by_field_name("name")
            .and_then(|name| name.utf8_text(source.as_bytes()).ok())
            == Some(property)
    });
    let first = members.next();
    if members.next().is_some() {
        return None;
    }
    let (client, namespace, receiver_span, injector_span) =
        match (parameters_written.as_slice(), first) {
            ([(_, Some(annotation))], None) => {
                let span = (annotation.start_byte(), annotation.end_byte());
                let parameter = parameters.get(&span)?.as_ref()?;
                let Some(Resolution::Resolved(client)) = &parameter.type_resolution else {
                    return None;
                };
                (client, Namespace::Type, *annotation, None)
            }
            ([], Some(field)) => {
                // Without a separate assignment proof, a writable field cannot
                // carry its initializer's identity into another occurrence.
                if !field
                    .children(&mut field.walk())
                    .any(|child| child.kind() == "readonly")
                {
                    return None;
                }
                let (inject, token) = injection_operands(field)?;
                let callee = SourceSpan::new(inject.start_byte(), inject.end_byte()).ok()?;
                let receiver_span = SourceSpan::new(token.start_byte(), token.end_byte()).ok()?;
                let api = authority.value_reference_at(callee)?;
                if !public_api(authority, api, "@angular/core", "inject") {
                    return None;
                }
                (
                    authority.value_reference_at(receiver_span)?,
                    Namespace::Value,
                    receiver_span,
                    Some(callee),
                )
            }
            _ => return None,
        };
    let (version, manifest, manifest_hash) = reconcile_equivalent(public_entry_receipts(
        authority,
        client,
        "@angular/common",
        "@angular/common/http",
        "HttpClient",
        namespace,
    ))
    .ok()?;
    Some(ClientProof {
        declaration: client.into(),
        version: version.into(),
        package_manifest: manifest.into(),
        package_manifest_hash: manifest_hash.into(),
        receiver_span,
        injector_span,
    })
}

#[cfg(feature = "angular")]
fn request_fact(
    authority: &TypeScriptAuthority,
    proof: &ClientProof,
    source: &str,
    call: Node<'_>,
    written: &WrittenCall<'_, '_>,
) -> Option<RequestFact> {
    let literal = |node: &Node<'_>| {
        (node.kind() == "string" && !node.has_error()).then_some(())?;
        written_string(
            source,
            SourceSpan::new(node.start_byte(), node.end_byte()).ok()?,
        )
    };
    let (method, path_argument) = written.recipe.map_or((None, None), |recipe| {
        recipe.project(
            &written.arguments,
            |node| node.kind() == "spread_element",
            |node| literal(node).and_then(|token| Method::from_token(&token)),
        )
    });
    let path = path_argument.and_then(literal).map(Path::from_written);
    let path_span =
        path_argument.and_then(|node| SourceSpan::new(node.start_byte(), node.end_byte()).ok());
    Some(RequestFact {
        invocation: InvocationOccurrence {
            source: authority.source.clone(),
            source_hash: authority.source_hash.clone(),
            start: call.start_byte(),
            end: call.end_byte(),
        },
        client_type: proof.declaration.clone(),
        member: written.api.into(),
        receiver_span: proof.receiver_span,
        injector_span: proof.injector_span,
        framework_version: proof.version.clone(),
        package_manifest: proof.package_manifest.clone(),
        package_manifest_hash: proof.package_manifest_hash.clone(),
        method,
        path,
        path_span,
        conditional: written.conditional,
    })
}

fn injected_client(file: &str, source: &str, root: Node<'_>, field: Node<'_>) -> bool {
    let Some((inject, client)) = injection_operands(field) else {
        return false;
    };
    binding(file, source, root, inject)
        .is_some_and(|(package, api)| package == "@angular/core" && api == "inject")
        && binding(file, source, root, client)
            .is_some_and(|(package, api)| package == "@angular/common/http" && api == "HttpClient")
}

fn injection_operands(field: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    if field.kind() != "public_field_definition"
        || field
            .children(&mut field.walk())
            .any(|child| child.kind() == "static")
    {
        return None;
    }
    let initializer = field.child_by_field_name("value")?;
    if initializer.kind() != "call_expression" || initializer.has_error() || optional(initializer) {
        return None;
    }
    let inject = initializer.child_by_field_name("function")?;
    if optional(inject) {
        return None;
    }
    let arguments = initializer
        .child_by_field_name("arguments")
        .filter(|node| node.kind() == "arguments")?;
    let mut cursor = arguments.walk();
    let mut args = arguments
        .named_children(&mut cursor)
        .filter(|arg| arg.kind() != "comment");
    let client = args.next()?;
    args.next().is_none().then_some((inject, client))
}

fn binding(file: &str, source: &str, root: Node<'_>, node: Node<'_>) -> Option<(String, String)> {
    let span = SourceSpan::new(node.start_byte(), node.end_byte()).ok()?;
    bind_value_callee_in_tree(file, source, root, span, node.kind() == "member_expression")
}

fn optional(node: Node<'_>) -> bool {
    node.children(&mut node.walk())
        .any(|child| matches!(child.kind(), "optional_chain" | "?."))
}

#[cfg(test)]
#[path = "../../tests/angular_meta/http_initializer.rs"]
pub(super) mod tests;
