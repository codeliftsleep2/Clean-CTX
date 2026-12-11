use super::{Identity, Initializer, Receipt, Span, Value, Written};
use crate::{
    angular_meta::{class_role_authority as roles, decorators::ClassKind, member_semantics},
    ir::{
        invocation_evidence::{SourceSpan, collect_typescript_source},
        typescript_resolution::{
            DeclarationId, Resolution, TypeScriptAuthority, Witness,
            declaration_facets::ExpressionValue, string_value::decode,
        },
    },
    layers::meta::{canonical_endpoint::CanonicalEndpoint, semantic::EntityRef},
    mcp::tool_handlers::query::{angular_host_exposure, angular_member_queries},
};
use serde_json::{Value as Json, json};
use tree_sitter::{Node, Tree};

pub(super) fn parse(source: &str) -> Tree {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&crate::compression::language::safe_typescript_language().unwrap()).unwrap();
    let tree = parser.parse(source, None).unwrap();
    assert!(!tree.root_node().has_error());
    tree
}

fn span(node: Node<'_>) -> Span { (node.start_byte(), node.end_byte()) }

fn location(site: Span) -> Json { json!({"start_byte": site.0, "end_byte": site.1}) }

fn identity(id: &DeclarationId) -> Identity {
    Identity {
        source: id.source.to_string_lossy().into_owned(), revision: id.source_hash.clone(),
        name: id.name.clone(), kind: id.kind.clone(), span: (id.start, id.end),
    }
}

fn selector(authority: &TypeScriptAuthority, endpoint: &DeclarationId) -> Option<String> {
    let mut packages = authority.package_exports.iter().filter(|package| {
        package.declaration == *endpoint && package.public_export == Resolution::Resolved(endpoint.clone())
            && package.version.as_ref().is_some_and(|version| !version.is_empty())
            && authority.witnesses.iter().any(|witness| matches!(
                witness, Witness::Content { path, hash }
                    if path == &package.manifest && hash == &package.manifest_hash
            ))
    });
    let first = packages.next()?;
    packages.all(|proof| proof.name == first.name && proof.version == first.version
        && proof.manifest == first.manifest && proof.manifest_hash == first.manifest_hash)
        .then(|| format!("{}#{}", first.name, endpoint.name))
}

pub(super) fn packages(authority: &TypeScriptAuthority) -> std::collections::BTreeSet<String> {
    authority.package_exports.iter().filter_map(|proof| {
        let exact = selector(authority, &proof.declaration)?;
        let (package, _) = exact.rsplit_once('#')?;
        Some(package.to_owned())
    }).collect()
}

fn reference<'a>(authority: &'a TypeScriptAuthority, node: Node<'_>) -> Option<&'a DeclarationId> {
    authority.value_reference_at(SourceSpan::new(node.start_byte(), node.end_byte()).ok()?)
}

fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).filter(|child| child.kind() != "comment").collect()
}

fn written(authority: &TypeScriptAuthority, source: &str, node: Node<'_>, object: bool) -> Written {
    let value = match node.kind() {
        "string" => node.utf8_text(source.as_bytes()).ok().and_then(decode).map(Value::Text),
        "true" => Some(Value::Bool(true)),
        "false" => Some(Value::Bool(false)),
        "identifier" | "member_expression" if node.child_by_field_name("optional_chain").is_none() =>
            reference(authority, node).map(|id| Value::Reference(identity(id))),
        "object" if object => children(node).into_iter().map(|pair| {
            if pair.kind() != "pair" { return None; }
            let key = pair.child_by_field_name("key")?;
            let text = key.utf8_text(source.as_bytes()).ok()?;
            let key = match key.kind() {
                "property_identifier" if !text.contains('\\') => text.to_owned(),
                "string" => decode(text)?,
                _ => return None,
            };
            Some((key, written(authority, source, pair.child_by_field_name("value")?, false)))
        }).collect::<Option<Vec<_>>>().map(Value::Object),
        _ => None,
    };
    Written { span: span(node), value: value.unwrap_or(Value::Unresolved) }
}

pub(super) fn adapt(authority: &TypeScriptAuthority, source: &str, root: Node<'_>) -> Vec<Initializer> {
    assert!(authority.capture_current && authority.disposition.is_none());
    assert_eq!(authority.source_hash, crate::cache::content_hash(source.as_bytes()));
    assert!(authority.witnesses.iter().all(Witness::current));
    authority.member_declarations.iter().filter_map(|evidence| {
        let field = root.named_descendant_for_byte_range(evidence.member.start, evidence.member.end)?;
        let call = field.child_by_field_name("value")?;
        if field.kind() != "public_field_definition" || call.kind() != "call_expression"
            || field.children(&mut field.walk()).any(|child| matches!(child.kind(), "static" | "decorator"))
            || call.child_by_field_name("optional_chain").is_some()
        {
            return None;
        }
        let admitted = authority.member_at(
            SourceSpan::new(field.start_byte(), field.end_byte()).ok()?,
            SourceSpan::new(call.start_byte(), call.end_byte()).ok()?,
        )?;
        if admitted.owner != evidence.owner || admitted.member != evidence.member { return None; }
        let owner = authority.declaration_facets.iter().find(|facet| facet.declaration == admitted.owner)?;
        let [decorator] = owner.decorators.as_slice() else { return None };
        let ExpressionValue::Reference(Resolution::Resolved(owner_endpoint)) = &decorator.callee.value else {
            return None;
        };
        let owner_selector = selector(authority, owner_endpoint)?;
        let callee = call.child_by_field_name("function")?;
        if callee.child_by_field_name("optional_chain").is_some() { return None; }
        let (target, form) = if let Some(target) = reference(authority, callee).and_then(|endpoint| selector(authority, endpoint)) {
            (target, "direct")
        } else {
            let property = callee.child_by_field_name("property")?;
            (selector(authority, reference(authority, callee.child_by_field_name("object")?)?)?,
                property.utf8_text(source.as_bytes()).ok()?)
        };
        let arguments = children(call.child_by_field_name("arguments")?);
        if arguments.iter().any(|arg| arg.kind() == "spread_element") { return None; }
        Some(Initializer {
            owner: identity(&admitted.owner), member: identity(&admitted.member),
            span: span(call), owner_selector, target, form: form.to_owned(),
            args: arguments.into_iter().map(|arg| written(authority, source, arg, true)).collect(),
        })
    }).collect()
}

fn locator(written: &Written) -> Json {
    match &written.value {
        Value::Text(text) => json!({"kind":"template_reference_name","name":text,"span": location(written.span)}),
        Value::Reference(id) => json!({
            "kind":"declaration","name":id.name,"file":id.source,"source_hash":id.revision,
            "declaration_span":location(id.span),"span":location(written.span)
        }),
        _ => json!({"kind":"unresolved","state":"unresolved","span":location(written.span)}),
    }
}

fn strip_reason(value: &mut Json) {
    if let Some(object) = value.as_object_mut() { object.remove("reason"); }
}

pub(super) fn candidate(rows: &[Receipt]) -> Vec<Json> {
    sorted(rows.iter().map(|receipt| {
        let row = &receipt.row;
        if matches!(row.relation.as_str(), "HasInput" | "HasOutput") {
            return json!([row.relation, row.owner, row.member, row.initializer, row.name]);
        }
        let mut evidence = json!({
            "claim":"written_signal_query", "source_hash":row.owner.revision,
            "owner_span": location(row.owner.span), "member_span":location(row.member.span),
            "initializer_span":location(row.initializer), "required": row.form == "required", "query_form":"singular",
        });
        for (key, field) in &row.fields {
            evidence[key] = match (key.as_str(), &field.value) {
                ("locator", _) => locator(field),
                (_, Value::Bool(value)) => json!({"state":"established","value":value,"span":location(field.span)}),
                (_, Value::Reference(_)) => {
                    let mut value = locator(field);
                    value["state"] = json!("established");
                    value
                }
                _ => json!({"state":"unresolved","span":location(field.span)}),
            };
        }
        json!([row.relation, row.owner.name, row.member.name, evidence])
    }).collect())
}

fn sorted(mut rows: Vec<Json>) -> Vec<Json> {
    rows.sort_by_cached_key(Json::to_string);
    rows
}

pub(super) fn oracle(authority: &TypeScriptAuthority, source: &str, root: Node<'_>) -> Vec<Json> {
    let calls = collect_typescript_source(source).unwrap();
    let evidence = calls.view(calls.source_id(), source).unwrap();
    let mut rows = Vec::new();
    for edge in member_semantics::project_with_authority(calls.source_id(), source, &evidence, Some(authority)) {
        let input = matches!(edge.relation, crate::layers::meta::semantic::SemanticRelation::HasInput);
        let Some(CanonicalEndpoint::Declaration { declaration: owner, .. }) = edge.subject.canonical else { continue };
        let Some(CanonicalEndpoint::Declaration { declaration: member, site: Some(site) }) = edge.object.canonical else { continue };
        let name = angular_host_exposure::signal_alias(authority, root, source, (site, &member.name), input)
            .map(|value| value.unwrap_or_else(|| member.name.clone()));
        let encode = |id: crate::layers::meta::canonical_endpoint::CanonicalDeclaration| Identity {
            source: id.source.to_string_lossy().into_owned(), revision: id.source_hash,
            name: id.name, kind: id.kind, span: (id.start, id.end),
        };
        rows.push(json!([edge.relation, encode(owner), encode(member), site, name]));
    }
    for owner in &authority.declaration_facets {
        if roles::declaration_role(authority, &owner.declaration) != Some(ClassKind::Component) { continue; }
        let entity = EntityRef::new("angular", "Component", &owner.declaration.name)
            .with_file(owner.declaration.source.to_string_lossy().into_owned());
        let mut edges = Vec::new();
        angular_member_queries::append_signals(authority, source, root, &entity,
            (ClassKind::Component, Some(&owner.declaration)), &mut edges);
        for edge in edges {
            let mut evidence = edge["evidence"].clone();
            for key in ["locator", "read_token", "descendants"] {
                if let Some(value) = evidence.get_mut(key) { strip_reason(value); }
            }
            rows.push(json!([edge["relation"], edge["subject"]["name"], edge["object"]["name"], evidence]));
        }
    }
    sorted(rows)
}
