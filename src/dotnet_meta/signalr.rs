// src/dotnet_meta/signalr.rs
//
// SignalR extraction — Hubs, methods, clients, groups, streaming.
//
// Detects:
// - `Hub<T>` classes (with optional client interface)
// - Hub methods with `[HubMethodName]` attribute
// - Strongly-typed client interfaces (`IClientProxy`)
// - Group management (`Groups.AddToGroupAsync`, `Groups.RemoveFromGroupAsync`)
// - User targeting (`Clients.User(userId)`)
// - Streaming endpoints (`ChannelReader<T>`, `IAsyncEnumerable<T>`)
// - Connection lifecycle (`OnConnectedAsync`, `OnDisconnectedAsync`)

use super::markers::{
    build_connection_line, build_group_line, build_hub_line, build_hub_method_line,
    build_stream_line, build_user_line,
};
use crate::compression::Fidelity;
use crate::dotnet_meta::MetaBlock;

/// Extract SignalR markers from a single class capture.
///
/// Returns `None` when the class is not a SignalR Hub.
pub fn extract_signalr(class_source: &str, fidelity: Fidelity) -> Option<MetaBlock> {
    let mut lines = Vec::new();

    // Detect Hub class
    if !class_source.contains(super::detect::written_hub_base()) {
        return None;
    }

    // Extract class name
    let class_name = super::written_operands::class_name(class_source)?;

    // Extract client interface (if Hub<T> where T is the client interface)
    let client_interface = extract_client_interface(class_source);

    // Emit Hub marker
    lines.push(build_hub_line(class_name, client_interface));

    // Extract hub methods
    if fidelity != Fidelity::Low {
        lines.extend(extract_hub_methods(class_source, fidelity));
    }

    // Extract connection lifecycle events
    if fidelity == Fidelity::High {
        lines.extend(extract_connection_events(class_source));
    }

    if lines.is_empty() {
        None
    } else {
        Some(MetaBlock { lines })
    }
}

/// Extract client interface from `Hub<T>` generic parameter.
fn extract_client_interface(source: &str) -> Option<&str> {
    let base = super::detect::written_hub_base();
    let arguments = source
        .match_indices(base)
        .find_map(|(start, _)| source[start + base.len()..].strip_prefix('<'))?;
    let (interface, _) = super::written_operands::type_list_tail(arguments)?;
    let untyped = base.rsplit_once(' ')?.1;
    (!interface.is_empty() && interface != untyped).then_some(interface)
}

// Written compatibility signatures. Marker and edge consumers retain their own
// lifecycle exclusions and qualification rules.
fn written_public_signatures(
    source: &str,
) -> impl Iterator<Item = (&str, &str, &str, &str)> {
    source
        .match_indices("public ")
        .filter_map(move |(start, prefix)| {
            let rest = &source[start + prefix.len()..];
            let (signature, parameters) = rest.split_once('(')?;
            let name = signature.split_whitespace().last().unwrap_or("");
            Some((name, signature, parameters, rest))
        })
}

#[cfg(feature = "csharp")]
pub(super) fn written_edge_methods(source: &str) -> impl Iterator<Item = &str> {
    let exclusions = &reference().edge_excluded_method_prefixes;
    written_public_signatures(source).filter_map(move |(name, _, _, _)| {
        (!name.is_empty() && !exclusions.iter().any(|prefix| name.starts_with(*prefix)))
            .then_some(name)
    })
}

/// Extract hub methods with client invocations.
fn extract_hub_methods(class_source: &str, _fidelity: Fidelity) -> Vec<String> {
    let mut methods = Vec::new();
    let profile = reference();
    for (name, signature, parameters, rest) in written_public_signatures(class_source) {
        let Some((parameters, _)) = parameters.split_once(')') else {
            continue;
        };
        if profile.connection_events.contains(&name) {
            continue;
        }
        let return_type = signature
            .trim()
            .rsplit_once(' ')
            .map(|(kind, _)| kind.trim());
        if let Some(stream_type) = return_type.filter(|kind| {
            profile.stream_return_types.iter().any(|token| kind.contains(*token))
        })
        {
            methods.push(build_stream_line(name, stream_type));
        } else if let Some(target) = detect_client_target(class_source) {
            methods.push(build_hub_method_line(name, parameters, &target));
        }
        methods.extend(extract_group_operations(rest));
        methods.extend(extract_user_operations(rest));
    }
    methods
}

/// Detect client invocation target (e.g., `Clients.All`, `Clients.Caller`, `Clients.User(id)`).
fn detect_client_target(method_body: &str) -> Option<String> {
    // Look for `Clients.` patterns
    if let Some((_, rest)) = method_body.split_once(reference().clients) {

        // Extract until ';' or newline
        let end = rest
            .find(|c: char| [';', '\n', '\r'].contains(&c))
            .unwrap_or(rest.len());
        let target = rest[..end].trim().to_string();

        if !target.is_empty() {
            return Some(target);
        }
    }

    None
}

/// Extract group management operations within a method.
fn extract_group_operations(method_body: &str) -> Vec<String> {
    let mut groups = Vec::new();

    // Look for `Groups.AddToGroupAsync` or `Groups.RemoveFromGroupAsync`
    let reference = reference();
    if reference.group_operations.iter().any(|pattern| method_body.contains(*pattern))
    {
        // Extract group name (simplified)
        if let Some((_, rest)) = method_body.split_once(reference.groups) {
            if let Some(semicolon) = rest.find(';') {
                let operation = rest[..semicolon].trim().to_string();
                if let Some(group_name) = extract_group_name(&operation) {
                    groups.push(build_group_line(&group_name));
                }
            }
        }
    }

    groups
}

/// Extract group name from a Groups operation.
fn extract_group_name(operation: &str) -> Option<String> {
    // Pattern: AddToGroupAsync(connectionId, "groupName")
    if let Some(pos) = operation.find("\"") {
        let rest = &operation[pos + 1..];
        if let Some(quote_end) = rest.find('"') {
            return Some(rest[..quote_end].to_string());
        }
    }

    None
}

/// Extract user targeting operations within a method.
fn extract_user_operations(method_body: &str) -> Vec<String> {
    let mut users = Vec::new();

    // Look for `Clients.User(userId)`
    if let Some((_, rest)) = method_body.split_once(reference().user)
        && let Some((user_id, _)) = rest.split_once(')')
    {
        users.push(build_user_line(user_id.trim()));
    }

    users
}

/// Extract connection lifecycle events.
fn extract_connection_events(class_source: &str) -> Vec<String> {
    reference()
        .connection_events
        .iter()
        .copied()
        .filter(|name| class_source.contains(*name))
        .map(build_connection_line)
        .collect()
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenReference<'a> {
    clients: &'a str,
    groups: &'a str,
    #[serde(borrow)]
    group_operations: Vec<&'a str>,
    user: &'a str,
    #[serde(borrow)]
    connection_events: Vec<&'a str>,
    #[serde(borrow)]
    stream_return_types: Vec<&'a str>,
    #[serde(borrow)]
    edge_excluded_method_prefixes: Vec<&'a str>,
}

fn reference() -> &'static WrittenReference<'static> {
    static REFERENCE: std::sync::OnceLock<WrittenReference<'static>> = std::sync::OnceLock::new();
    REFERENCE.get_or_init(|| {
        let profile: WrittenReference<'_> =
            serde_json::from_str(include_str!("signalr-reference.json"))
                .expect("valid SignalR written reference");
        assert!(
            profile.stream_return_types.iter()
                .chain(&profile.edge_excluded_method_prefixes)
                .all(|pattern| !pattern.is_empty()),
            "SignalR written method patterns must be nonempty"
        );
        profile
    })
}

#[cfg(test)]
#[path = "../tests/dotnet_meta/signalr.rs"]
mod tests;
