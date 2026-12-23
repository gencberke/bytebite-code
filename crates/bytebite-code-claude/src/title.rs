use super::*;
use bytebite_code_provider::title::{OUTPUT_LIMIT, SCHEMA, TitleRequest, prompt};

impl ClaudeProvider {
    pub(crate) async fn title(&self, request: TitleRequest) -> Result<String, String> {
        let input = prompt(&request.first_message);
        let result = self.structured_response(request, SCHEMA, &input).await?;
        result["title"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "Missing title".into())
    }

    pub(crate) async fn dashboard_reply(
        &self,
        request: TitleRequest,
    ) -> Result<bytebite_code_contracts::DashboardReply, String> {
        let input = request.first_message.clone();
        let result = self
            .structured_response(
                request,
                bytebite_code_provider::title::DASHBOARD_SCHEMA,
                &input,
            )
            .await?;
        serde_json::from_value(result).map_err(|_| "Invalid Dashboard response".into())
    }

    async fn structured_response(
        &self,
        request: TitleRequest,
        schema_text: &str,
        input: &str,
    ) -> Result<Value, String> {
        let mut executable = self.resolve_executable().await?;
        let detected = version(
            &executable,
            &request.workspace,
            Some(request.runtime_registry.clone()),
            self.home_environment(),
        )
        .await?;
        if let Some(message) = compatibility::classify(&detected).refusal() {
            return Err(message.into());
        }
        if executable != Path::new(&request.expected_executable)
            || detected != request.expected_version
        {
            // Revalidate the current install and its model catalog before using
            // a title configuration selected against the previous install.
            let availability = self
                .inspect(
                    request.workspace.clone(),
                    Some(request.runtime_registry.clone()),
                )
                .await?;
            if let Some(message) = availability.compatibility.refusal() {
                return Err(message.into());
            }
            if !availability.models.iter().any(|model| {
                model.id == request.selection.model
                    && request
                        .selection
                        .effort
                        .as_ref()
                        .is_some_and(|effort| model.efforts.contains(effort))
            }) {
                return Err("The selected model or reasoning effort is unavailable".into());
            }
            executable = availability.executable.into();
        }
        let effort = request
            .selection
            .effort
            .as_deref()
            .ok_or("Choose Claude reasoning effort")?;
        if let Some(activity) = &request.activity {
            activity.record(bytebite_code_provider::diagnostics::Phase::Attempted);
        }
        let output = bytebite_code_runtime::request(
            &executable,
            &request.workspace,
            &[
                "-p",
                "--output-format",
                "json",
                "--json-schema",
                schema_text,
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
            crate::process_policy::POLICY,
            input,
            OUTPUT_LIMIT,
        )
        .await?;
        let result: Value =
            serde_json::from_slice(&output).map_err(|_| "Invalid Claude structured response")?;
        if result["type"] != "result"
            || result["subtype"] != "success"
            || result["is_error"] != false
        {
            return Err("Claude did not confirm generation".into());
        }
        Ok(result["structured_output"].clone())
    }
}
