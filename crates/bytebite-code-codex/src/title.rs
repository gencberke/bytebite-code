use super::*;
use bytebite_code_provider::title::{OUTPUT_LIMIT, SCHEMA, TitleRequest, prompt};

impl CodexProvider {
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
        // The title runs in a disposable directory. Re-read the provider
        // configuration there so a change since Settings cannot enable tools.
        let availability = self
            .inspect(
                request.workspace.clone(),
                Some(request.runtime_registry.clone()),
            )
            .await?;
        if let Some(message) = availability.compatibility.refusal() {
            return Err(message.into());
        }
        if let Some(reason) = availability.title_unavailable_reason {
            return Err(reason);
        }
        let effort = request
            .selection
            .effort
            .as_deref()
            .ok_or("Choose Codex reasoning effort")?;
        if !availability.models.iter().any(|model| {
            model.id == request.selection.model && model.efforts.iter().any(|entry| entry == effort)
        }) {
            return Err("The selected model or reasoning effort is unavailable".into());
        }
        let executable = PathBuf::from(availability.executable);
        // JSON quoting also escapes the admitted TOML string value.
        let effort = format!(
            "model_reasoning_effort={}",
            serde_json::to_string(effort).map_err(|e| e.to_string())?
        );
        let schema = request.workspace.join("title-schema.json");
        std::fs::write(&schema, schema_text).map_err(|e| e.to_string())?;
        if let Some(activity) = &request.activity {
            activity.record(bytebite_code_provider::diagnostics::Phase::Attempted);
        }
        let output = runtime_job::request(
            &executable,
            &request.workspace,
            &[
                "exec",
                "--ephemeral",
                "--strict-config",
                "--ignore-user-config",
                "--ignore-rules",
                "--skip-git-repo-check",
                "--sandbox",
                "read-only",
                "--config",
                "approval_policy=\"never\"",
                "--config",
                "approvals_reviewer=\"user\"",
                "--config",
                "features.hooks=false",
                "--config",
                "features.plugins=false",
                "--config",
                "features.apps=false",
                "--config",
                "features.shell_tool=false",
                "--config",
                "features.shell_snapshot=false",
                "--config",
                "features.code_mode=false",
                "--config",
                "features.multi_agent=false",
                "--config",
                "features.multi_agent_v2=false",
                "--config",
                "features.in_app_browser=false",
                "--config",
                "features.browser_use=false",
                "--config",
                "features.browser_use_external=false",
                "--config",
                "features.computer_use=false",
                "--config",
                "features.view_image=false",
                "--config",
                "features.image_generation=false",
                "--config",
                "features.memories=false",
                "--config",
                "features.standalone_web_search=false",
                "--config",
                "project_doc_max_bytes=0",
                "--config",
                "web_search=\"disabled\"",
                "--model",
                &request.selection.model,
                "--config",
                &effort,
                "--output-schema",
                schema.to_str().ok_or("Invalid title schema path")?,
                "-",
            ],
            request.runtime_registry,
            self.home_environment(),
            runtime_job::ProcessPolicy::default(),
            input,
            OUTPUT_LIMIT,
        )
        .await?;
        let value: Value =
            serde_json::from_slice(&output).map_err(|_| "Invalid Codex structured response")?;
        Ok(value)
    }
}
