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
    extract_signalr_with_signatures(class_source, fidelity, &mut WrittenSignatures::default())
}

pub(super) fn extract_signalr_with_signatures<'a>(
    class_source: &'a str,
    fidelity: Fidelity,
    signatures: &mut WrittenSignatures<'a>,
) -> Option<MetaBlock> {
    let mut lines = Vec::new();

    // Detect Hub class
    if !super::detect::written_hub_bases().iter().any(|base| class_source.contains(base.as_str())) {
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
        lines.extend(extract_hub_methods(class_source, signatures.select(class_source)));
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
    let bases = super::detect::written_hub_bases();
    let (base, arguments) = source.match_indices(':').find_map(|(start, _)| {
        bases.iter().find_map(|base| {
            let arguments = source[start..].strip_prefix(base.as_str())?.strip_prefix('<')?;
            Some((base, arguments))
        })
    })?;
    let (interface, _) = super::written_operands::type_list_tail(arguments)?;
    let untyped = base.strip_prefix(": ")?;
    (!interface.is_empty() && interface != untyped).then_some(interface)
}

// Written compatibility signatures. Marker and edge consumers retain their own
// lifecycle exclusions and qualification rules.
#[derive(Clone, Copy)]
struct WrittenSignature<'a> {
    name: &'a str,
    head: &'a str,
    parameters: &'a str,
    rest: &'a str,
}

#[derive(Default)]
pub(super) struct WrittenSignatures<'a>(std::collections::HashMap<&'a str, Vec<WrittenSignature<'a>>>);

impl<'a> WrittenSignatures<'a> {
    fn select(&mut self, source: &'a str) -> &[WrittenSignature<'a>] {
        self.0.entry(source).or_insert_with(|| {
            #[cfg(test)]
            crate::work_observations_af_perf_002::update(|work| work.clr_written_hub_signature_scans += 1);
            source
                .match_indices("public ")
                .filter_map(|(start, prefix)| {
                    let rest = &source[start + prefix.len()..];
                    let (head, parameters) = rest.split_once('(')?;
                    let name = head.split_whitespace().last().unwrap_or("");
                    Some(WrittenSignature { name, head, parameters, rest })
                })
                .collect()
        })
    }

    #[cfg(feature = "csharp")]
    pub(super) fn edge_methods(&mut self, source: &'a str) -> impl Iterator<Item = &'a str> + '_ {
        let exclusions = &reference().edge_excluded_method_prefixes;
        self.select(source).iter().filter_map(move |signature| {
            let name = signature.name;
            (!name.is_empty() && !exclusions.iter().any(|prefix| name.starts_with(*prefix)))
                .then_some(name)
        })
    }
}

/// Extract hub methods with client invocations.
fn extract_hub_methods(class_source: &str, signatures: &[WrittenSignature<'_>]) -> Vec<String> {
    let mut methods = Vec::new();
    let profile = reference();
    let client_target = std::cell::OnceCell::new();
    let last_group_operation = std::cell::OnceCell::new();
    let mut groups = WrittenSuffixOperand::new(class_source, profile.groups);
    let mut users = WrittenSuffixOperand::new(class_source, profile.user);
    for &WrittenSignature { name, head: signature, parameters, rest } in signatures {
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
        } else if let Some(target) = *client_target.get_or_init(|| detect_client_target(class_source)) {
            methods.push(build_hub_method_line(name, parameters, target));
        }
        let offset = class_source.len() - rest.len();
        if last_group_operation.get_or_init(|| {
            profile.group_operations.iter().filter_map(|pattern| class_source.rfind(*pattern)).max()
        }).is_some_and(|last| last >= offset) {
            methods.extend(groups.select(offset, |tail| {
                let (operation, _) = tail.split_once(';')?;
                extract_group_name(operation.trim())
            }).map(build_group_line));
        }
        methods.extend(users.select(offset, |tail| tail.split_once(')').map(|(user, _)| user.trim()))
            .map(build_user_line));
    }
    methods
}

/// Detect client invocation target (e.g., `Clients.All`, `Clients.Caller`, `Clients.User(id)`).
fn detect_client_target(method_body: &str) -> Option<&str> {
    // Look for `Clients.` patterns
    if let Some((_, rest)) = method_body.split_once(reference().clients) {

        // Extract until ';' or newline
        let end = rest
            .find(|c: char| [';', '\n', '\r'].contains(&c))
            .unwrap_or(rest.len());
        let target = rest[..end].trim();

        if !target.is_empty() {
            return Some(target);
        }
    }

    None
}

/// Written compatibility selects the first carrier in a signature's suffix.
/// Signature offsets advance monotonically, so competing consumers of one
/// suffix occurrence can reuse its operand without changing presentation.
struct WrittenSuffixOperand<'a> {
    source: &'a str,
    matches: std::str::MatchIndices<'a, &'a str>,
    current: Option<(usize, Option<&'a str>)>,
}

impl<'a> WrittenSuffixOperand<'a> {
    fn new(source: &'a str, carrier: &'a str) -> Self {
        Self { source, matches: source.match_indices(carrier), current: None }
    }

    fn select(&mut self, offset: usize, decode: impl FnOnce(&'a str) -> Option<&'a str>) -> Option<&'a str> {
        if let Some((start, value)) = self.current && start >= offset {
            return value;
        }
        let (start, matched) = self.matches.find(|(start, _)| *start >= offset)?;
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|work| work.clr_hub_suffix_operand_decodes += 1);
        let value = decode(&self.source[start + matched.len()..]);
        self.current = Some((start, value));
        value
    }
}

/// Extract group name from a Groups operation.
fn extract_group_name(operation: &str) -> Option<&str> {
    // Pattern: AddToGroupAsync(connectionId, "groupName")
    if let Some(pos) = operation.find("\"") {
        let rest = &operation[pos + 1..];
        if let Some(quote_end) = rest.find('"') {
            return Some(&rest[..quote_end]);
        }
    }

    None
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
