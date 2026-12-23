use super::AntigravityProvider;
use bytebite_code_contracts::DashboardReply;
use bytebite_code_provider::title::{DASHBOARD_SCHEMA, TitleRequest};
use serde_json::{Value, json};
use std::path::Path;

// Session-only overrides. Headless generation must not inherit an automatic
// approval mode or use a project, an app endpoint, or the user's MCP tools.
const SETTINGS: &str = r#"{"toolPermission":"strict","permissions":{"deny":["read_file(*)","write_file(*)","command(*)","read_url(*)","execute_url(*)","download_url(*)","mcp(*)"]}}"#;

fn valid_conversation_id(id: &str) -> bool {
    id.len() <= 128
        && id.bytes().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

impl AntigravityProvider {
    pub(super) async fn dashboard_reply(
        &self,
        request: TitleRequest,
        conversation: Option<&str>,
    ) -> Result<(DashboardReply, Option<String>), String> {
        if conversation.is_some_and(|id| !valid_conversation_id(id)) {
            return Err("Invalid Antigravity Dashboard conversation ID.".into());
        }
        let executable = self.resolve_executable().await?;
        let version = super::version(
            &executable,
            &request.workspace,
            Some(request.runtime_registry.clone()),
        )
        .await?;
        if executable != Path::new(&request.expected_executable)
            || version != request.expected_version
        {
            return Err("Antigravity changed. Recheck the provider before using Dashboard.".into());
        }
        let effort = request
            .selection
            .effort
            .as_deref()
            .ok_or("Choose Antigravity reasoning effort")?;
        let mut args = vec![
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--no-server",
            "--disable-slash-commands",
            "--settings",
            SETTINGS,
            "--json-schema",
            DASHBOARD_SCHEMA,
            "--model",
            &request.selection.model,
            "--effort",
            effort,
        ];
        if let Some(id) = conversation {
            args.extend(["--conversation", id]);
        }
        // Exactly one user event. Closing stdin lets agy finish the current
        // turn without waiting for another prompt or exposing data in argv.
        let input =
            json!({"event":"user","message":{"content":request.first_message}}).to_string() + "\n";
        let output = bytebite_code_runtime::request(
            &executable,
            &request.workspace,
            &args,
            request.runtime_registry,
            None,
            Default::default(),
            &input,
            bytebite_code_runtime::FRAME_LIMIT as u64,
        )
        .await?;
        let terminal = output
            .split(|b| *b == b'\n')
            .rfind(|line| !line.is_empty())
            .ok_or("Empty Antigravity response")?;
        let event: Value =
            serde_json::from_slice(terminal).map_err(|_| "Invalid Antigravity response")?;
        let result = &event["result"];
        if event["event"] != "result" || result["status"] != "SUCCESS" {
            return Err("Antigravity did not confirm Dashboard generation.".into());
        }
        let id = result["conversation_id"]
            .as_str()
            .filter(|id| valid_conversation_id(id));
        if conversation.is_some() && id != conversation {
            return Err("Antigravity did not resume the Dashboard conversation.".into());
        }
        let reply = serde_json::from_value(result["structured_output"].clone())
            .map_err(|_| "Invalid Antigravity Dashboard response")?;
        Ok((reply, id.map(str::to_owned)))
    }
}

#[cfg(test)]
mod tests {
    use super::valid_conversation_id;

    #[test]
    fn conversation_ids_cannot_be_options() {
        assert!(valid_conversation_id("1a-B2"));
        for id in ["", "-v", "--help", "a b", "a/b", &"a".repeat(129)] {
            assert!(!valid_conversation_id(id), "{id}");
        }
    }
}
