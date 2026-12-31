use super::*;
use bytebite_code_provider::title::{OUTPUT_LIMIT, SCHEMA, TitleRequest, prompt};

impl CodexProvider {
    pub(crate) async fn title(&self, request: TitleRequest) -> Result<String, String> {
        let input = prompt(&request.first_message);
        // The title runs in a disposable directory. Re-read the provider
        // configuration there so a change since Settings cannot enable tools.
        let availability = self
            .inspect_with_known_version(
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
        std::fs::write(&schema, SCHEMA).map_err(|e| e.to_string())?;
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
            &input,
            OUTPUT_LIMIT,
        )
        .await?;
        let result: Value =
            serde_json::from_slice(&output).map_err(|_| "Invalid Codex structured response")?;
        result["title"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "Missing title".into())
    }
}
