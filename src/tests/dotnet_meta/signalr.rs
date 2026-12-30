// src/tests/dotnet_meta/signalr.rs
//
// Tests for SignalR extraction.

#[cfg(test)]
#[allow(clippy::module_inception)]
mod tests {
    use crate::compression::Fidelity;
    use crate::dotnet_meta::signalr::extract_signalr;

    #[test]
    fn test_extracts_hub() {
        let source = r#"
            public class ChatHub : Hub< IChatClient > {
                public async Task SendMessage(string message) {
                    await Clients.All.ReceiveMessage(message);
                }
            }
        "#;
        let result = extract_signalr(source, Fidelity::Medium);
        assert!(result.is_some());
        let block = result.unwrap();
        assert!(block.lines.iter().any(|l| l.contains("Φhub:ChatHub")));
        assert!(block.lines.iter().any(|l| l.contains("IChatClient")));
    }

    #[test]
    fn test_extracts_hub_methods() {
        let source = r#"
            public class NotificationHub : Hub {
                public async Task SendToUser(string userId, string message) {
                    await Clients.User(userId).ReceiveNotification(message);
                }
            }
        "#;
        let result = extract_signalr(source, Fidelity::Medium);
        assert!(result.is_some());
        let block = result.unwrap();
        assert!(block.lines.iter().any(|l| l.contains("Φmethod:SendToUser")));
    }

    #[test]
    fn written_signalr_profile_preserves_stream_and_connection_markers() {
        let source = r#"
            public class Events : Hub {
                public IAsyncEnumerable<string> Watch() { return null; }
                public Task OnConnectedAsync() { return null; }
            }
        "#;
        let block = extract_signalr(source, Fidelity::High).unwrap();
        assert!(block.lines.iter().any(|line| line.starts_with("Φstream:Watch")));
        assert!(block.lines.iter().any(|line| line == "Φconn:OnConnectedAsync"));
    }

    #[test]
    fn written_signalr_operation_markers_preserve_suffix_scope_and_order() {
        let source = r#"
            public class ChatHub : Hub {
                public void Before() {}
                public void Send() {
                    Groups.AddToGroupAsync(connection, "room");
                    Clients.User(userId).Notify();
                }
                public void After() {}
            }
        "#;
        crate::work_observations_af_perf_002::reset();
        let block = extract_signalr(source, Fidelity::Medium).unwrap();
        let operations: Vec<_> = block.lines.iter().map(String::as_str)
            .filter(|line| line.starts_with("Φgroup:") || line.starts_with("Φuser:"))
            .collect();
        assert_eq!(operations, ["Φgroup:room", "Φuser:userId", "Φgroup:room", "Φuser:userId"]);
        assert_eq!(crate::work_observations_af_perf_002::snapshot().clr_hub_suffix_operand_decodes, 2);
    }

    #[test]
    fn test_returns_none_for_non_hub() {
        let source = r#"
            public class Service {
                public void DoWork() { }
            }
        "#;
        let result = extract_signalr(source, Fidelity::Medium);
        assert!(result.is_none());
    }
}
