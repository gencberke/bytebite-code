use super::*;
use sphyrna_provider::title::{OUTPUT_LIMIT, SCHEMA, TitleRequest, prompt};

impl ClaudeProvider {
    pub(crate) async fn title(&self, request: TitleRequest) -> Result<String, String> {
        let executable = self.executable()?;
        if executable != Path::new(&request.expected_executable)
            || !tested(&request.expected_version)
            || version(
                &executable,
                &request.workspace,
                Some(request.runtime_registry.clone()),
                self.home_environment(),
            )
            .await?
                != request.expected_version
        {
            return Err("The checked Claude title provider is no longer available".into());
        }
        let effort = request
            .selection
            .effort
            .as_deref()
            .ok_or("Choose Claude reasoning effort")?;
        let output = sphyrna_runtime::request(
            &executable,
            &request.workspace,
            &[
                "-p",
                "--output-format",
                "json",
                "--json-schema",
                SCHEMA,
                "--model",
                &request.selection.model,
                "--effort",
                effort,
                "--settings",
                r#"{"disableAllHooks":true}"#,
                "--setting-sources",
                "",
                "--tools",
                "",
                "--disable-slash-commands",
                "--strict-mcp-config",
                "--mcp-config",
                r#"{"mcpServers":{}}"#,
                "--permission-mode",
                "dontAsk",
                "--no-session-persistence",
            ],
            request.runtime_registry,
            self.home_environment(),
            &prompt(&request.first_message),
            OUTPUT_LIMIT,
        )
        .await?;
        let result: Value =
            serde_json::from_slice(&output).map_err(|_| "Invalid Claude title response")?;
        if result["type"] != "result"
            || result["subtype"] != "success"
            || result["is_error"] != false
        {
            return Err("Claude did not confirm title generation".into());
        }
        result["structured_output"]["title"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "Claude returned no structured title".into())
    }
}
