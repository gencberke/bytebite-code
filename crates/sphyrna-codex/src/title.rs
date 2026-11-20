use super::*;
use sphyrna_provider::title::{OUTPUT_LIMIT, SCHEMA, TitleRequest, prompt};

impl CodexProvider {
    pub(crate) async fn title(&self, request: TitleRequest) -> Result<String, String> {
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
                return Err("The selected title model or reasoning effort is unavailable".into());
            }
            executable = availability.executable.into();
        }
        if !self.executable.lock().unwrap().title_uses_builtin_endpoint {
            return Err("The checked Codex title provider is no longer available".into());
        }
        let effort = request
            .selection
            .effort
            .as_deref()
            .ok_or("Choose Codex reasoning effort")?;
        // JSON quoting also escapes the admitted TOML string value.
        let effort = format!(
            "model_reasoning_effort={}",
            serde_json::to_string(effort).map_err(|e| e.to_string())?
        );
        let schema = request.workspace.join("title-schema.json");
        std::fs::write(&schema, SCHEMA).map_err(|e| e.to_string())?;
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
                "mcp_servers={}",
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
            &prompt(&request.first_message),
            OUTPUT_LIMIT,
        )
        .await?;
        let value: Value =
            serde_json::from_slice(&output).map_err(|_| "Invalid Codex title response")?;
        str_field(&value, "title").map(str::to_owned)
    }
}
