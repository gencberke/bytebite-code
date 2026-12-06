use crate::connection::{CallFailure, Connection, Incoming, RpcError};
use serde_json::{Value, json};
use sphyrna_provider::execution::{PromptGuard, PromptReadiness};
use std::{path::Path, time::Duration};
use tokio::time::{self, Instant};

/// The protocol version this client speaks.
const PROTOCOL_VERSION: u64 = 1;
const HANDSHAKE_LIMIT: Duration = Duration::from_secs(15);
/// Opening a session can replay a long history or reach the agent's servers.
const SESSION_LIMIT: Duration = Duration::from_secs(60);
/// How long after a stale reply a setting may still be reported by the
/// `config_option_update` that follows it. OpenCode sent it straight after the
/// reply (GEN-288).
const UPDATE_LIMIT: Duration = Duration::from_secs(2);

/// What the agent reported in `initialize`.
pub struct Agent {
    pub capabilities: Value,
    pub info: Value,
}
impl Agent {
    /// Whether the agent can reopen a saved session in a new process.
    pub fn loads_sessions(&self) -> bool {
        self.capabilities["loadSession"] == true
    }
}

/// A session opened by `session/new`.
pub struct Session {
    pub id: String,
    pub config_options: Vec<ConfigOption>,
}

/// One single-choice session setting, such as the model or the mode.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigOption {
    pub id: String,
    pub category: Option<String>,
    pub current: String,
    pub values: Vec<ConfigValue>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConfigValue {
    pub value: String,
    pub name: String,
}

/// What became of a prompt at the point of writing.
pub enum PromptWrite {
    /// Written. Its result arrives as the `Response` with this id.
    Sent(u64),
    /// The guard held it back; nothing was written.
    Held(PromptReadiness),
}

impl Connection {
    /// Open the protocol. The client offers no file system and no terminal.
    /// With `answers_forms` it tells the agent it may ask the user through form
    /// elicitation; the caller then answers every `elicitation/create` request.
    pub async fn initialize(
        &mut self,
        name: &str,
        title: &str,
        version: &str,
        answers_forms: bool,
    ) -> Result<Agent, CallFailure> {
        let mut capabilities = json!({
            "fs": {"readTextFile": false, "writeTextFile": false},
            "terminal": false
        });
        if answers_forms {
            capabilities["elicitation"] = json!({"form": {}});
        }
        let mut reply = self
            .call(
                "initialize",
                json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "clientCapabilities": capabilities,
                    "clientInfo": {"name": name, "title": title, "version": version}
                }),
                HANDSHAKE_LIMIT,
            )
            .await?;
        if reply["protocolVersion"].as_u64() != Some(PROTOCOL_VERSION) {
            return Err(CallFailure::Broken(format!(
                "{} speaks protocol version {}, and this app speaks version {PROTOCOL_VERSION}",
                self.agent(),
                reply["protocolVersion"]
            )));
        }
        Ok(Agent {
            capabilities: reply["agentCapabilities"].take(),
            info: reply["agentInfo"].take(),
        })
    }

    pub async fn new_session(&mut self, cwd: &Path) -> Result<Session, CallFailure> {
        let reply = self
            .call(
                "session/new",
                json!({"cwd": cwd.to_string_lossy(), "mcpServers": []}),
                SESSION_LIMIT,
            )
            .await?;
        let id = reply["sessionId"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                CallFailure::Broken(format!("{} opened a session without an id", self.agent()))
            })?;
        Ok(Session {
            id: id.into(),
            config_options: config_options(&reply),
        })
    }

    /// Reopen a saved session. The agent replays its history as updates before
    /// it replies; they are dropped here and never become new history.
    pub async fn load_session(
        &mut self,
        session: &str,
        cwd: &Path,
    ) -> Result<Vec<ConfigOption>, CallFailure> {
        let reply = self
            .call(
                "session/load",
                json!({"sessionId": session, "cwd": cwd.to_string_lossy(), "mcpServers": []}),
                SESSION_LIMIT,
            )
            .await?;
        Ok(config_options(&reply))
    }

    /// Change one setting and confirm the reply reports the requested value.
    pub async fn set_config_option(
        &mut self,
        session: &str,
        config_id: &str,
        value: &str,
    ) -> Result<Vec<ConfigOption>, CallFailure> {
        let reply = self
            .call(
                "session/set_config_option",
                json!({"sessionId": session, "configId": config_id, "value": value}),
                HANDSHAKE_LIMIT,
            )
            .await?;
        let options = config_options(&reply);
        let reported = options
            .iter()
            .find(|option| option.id == config_id)
            .map(|option| option.current.as_str());
        if reported != Some(value) {
            return Err(CallFailure::Refused(format!(
                "{} did not apply {config_id}: requested {value}, reported {}",
                self.agent(),
                reported.unwrap_or("nothing")
            )));
        }
        Ok(options)
    }

    /// Change one setting and confirm the agent reports the requested value,
    /// either in the reply or in a `config_option_update` for this session
    /// that arrives before the reply or within a short bound after it. OpenCode
    /// sometimes reports a new effort only in that update (GEN-288). As in
    /// `call`, other notifications are dropped and agent requests refused.
    pub async fn set_config_option_with_update(
        &mut self,
        session: &str,
        config_id: &str,
        value: &str,
    ) -> Result<Vec<ConfigOption>, CallFailure> {
        let id = self
            .request(
                "session/set_config_option",
                json!({"sessionId": session, "configId": config_id, "value": value}),
            )
            .await
            .map_err(CallFailure::Broken)?;
        let mut wait = SettingWait::new(id, session, config_id, value);
        let mut deadline = Instant::now() + HANDSHAKE_LIMIT;
        loop {
            let frame = match time::timeout_at(deadline, self.read()).await {
                Ok(frame) => frame.map_err(CallFailure::Broken)?,
                Err(_) => {
                    return Err(match wait.reported() {
                        Some(reported) => {
                            CallFailure::Refused(self.unapplied(config_id, value, reported))
                        }
                        None => CallFailure::Broken(format!(
                            "{} did not answer session/set_config_option in time",
                            self.agent()
                        )),
                    });
                }
            };
            if let Incoming::Request { id, .. } = &frame {
                self.refuse(id).await.map_err(CallFailure::Broken)?;
                continue;
            }
            match wait.observe(frame) {
                Step::Waiting => {}
                Step::Stale => deadline = Instant::now() + UPDATE_LIMIT,
                Step::Applied(options) => return Ok(options),
                Step::Refused(error) => {
                    return Err(CallFailure::Refused(
                        self.refusal("session/set_config_option", error),
                    ));
                }
            }
        }
    }

    fn unapplied(&self, config_id: &str, value: &str, reported: Option<&str>) -> String {
        format!(
            "{} did not apply {config_id}: requested {value}, reported {}",
            self.agent(),
            reported.unwrap_or("nothing")
        )
    }

    /// Write a prompt of content blocks unless `guard` holds it back.
    pub async fn prompt(
        &mut self,
        session: &str,
        blocks: Vec<Value>,
        guard: Option<&PromptGuard>,
    ) -> Result<PromptWrite, String> {
        let (id, readiness) = self
            .request_guarded(
                "session/prompt",
                json!({"sessionId": session, "prompt": blocks}),
                guard,
            )
            .await?;
        Ok(match readiness {
            PromptReadiness::Ready => PromptWrite::Sent(id),
            held => PromptWrite::Held(held),
        })
    }

    /// Ask the agent to stop the running prompt. Its result follows with the
    /// stop reason `cancelled`.
    pub async fn cancel(&mut self, session: &str) -> Result<(), String> {
        self.notify("session/cancel", json!({"sessionId": session}))
            .await
    }
}

/// Where `set_config_option_with_update` stands after each frame.
#[derive(Debug, PartialEq)]
enum Step {
    Waiting,
    /// The reply came without the requested value; an update may still bring
    /// it. Reported once, so the bound after the reply starts once.
    Stale,
    Applied(Vec<ConfigOption>),
    Refused(RpcError),
}

/// One setting change waiting to be reported by its reply or by the
/// `config_option_update` around it.
struct SettingWait<'a> {
    request: u64,
    session: &'a str,
    config_id: &'a str,
    value: &'a str,
    /// The reply, once it came, as the value it reported.
    replied: Option<Option<String>>,
    /// The latest update's settings when they hold the requested value.
    updated: Option<Vec<ConfigOption>>,
}

impl<'a> SettingWait<'a> {
    fn new(request: u64, session: &'a str, config_id: &'a str, value: &'a str) -> Self {
        Self {
            request,
            session,
            config_id,
            value,
            replied: None,
            updated: None,
        }
    }

    /// What the reply reported, once there was one: `Some(None)` for a reply
    /// without the setting.
    fn reported(&self) -> Option<Option<&str>> {
        self.replied.as_ref().map(Option::as_deref)
    }

    fn current<'o>(&self, options: &'o [ConfigOption]) -> Option<&'o str> {
        options
            .iter()
            .find(|option| option.id == self.config_id)
            .map(|option| option.current.as_str())
    }

    fn observe(&mut self, frame: Incoming) -> Step {
        match frame {
            Incoming::Response { id, result } if id == self.request => {
                let reply = match result {
                    Ok(reply) => reply,
                    Err(error) => return Step::Refused(error),
                };
                let options = config_options(&reply);
                if self.current(&options) == Some(self.value) {
                    return Step::Applied(options);
                }
                self.replied = Some(self.current(&options).map(str::to_owned));
                match self.updated.take() {
                    Some(updated) => Step::Applied(updated),
                    None => Step::Stale,
                }
            }
            Incoming::Notification { method, params }
                if method == "session/update"
                    && params["sessionId"] == self.session
                    && params["update"]["sessionUpdate"] == "config_option_update" =>
            {
                let options = config_options(&params["update"]);
                let applied = self.current(&options) == Some(self.value);
                match (applied, self.replied.is_some()) {
                    (true, true) => Step::Applied(options),
                    (true, false) => {
                        self.updated = Some(options);
                        Step::Waiting
                    }
                    // A later update reporting another value supersedes an earlier one.
                    (false, _) => {
                        self.updated = None;
                        Step::Waiting
                    }
                }
            }
            _ => Step::Waiting,
        }
    }
}

/// The single-choice settings in a reply. Grouped choices are flattened and
/// other setting types are left out.
fn config_options(reply: &Value) -> Vec<ConfigOption> {
    let Some(options) = reply["configOptions"].as_array() else {
        return vec![];
    };
    options
        .iter()
        .filter_map(|option| {
            let id = option["id"].as_str()?;
            let current = option["currentValue"].as_str()?;
            let mut values = vec![];
            for entry in option["options"].as_array()? {
                let choices = match entry["options"].as_array() {
                    Some(group) => group.as_slice(),
                    None => std::slice::from_ref(entry),
                };
                for choice in choices {
                    if let Some(value) = choice["value"].as_str() {
                        values.push(ConfigValue {
                            value: value.into(),
                            name: choice["name"].as_str().unwrap_or(value).into(),
                        });
                    }
                }
            }
            Some(ConfigOption {
                id: id.into(),
                category: option["category"].as_str().map(str::to_owned),
                current: current.into(),
                values,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_and_grouped_choices_read_the_same() {
        let reply = json!({"configOptions": [
            {"id": "model", "name": "Model", "category": "model", "type": "select",
             "currentValue": "b", "options": [
                {"group": "g1", "name": "Group", "options": [
                    {"value": "a", "name": "A"}, {"value": "b", "name": "B"}]},
                {"value": "c", "name": "C"}]},
            {"id": "mode", "type": "select", "currentValue": "default",
             "options": [{"value": "default", "name": "Default"}]},
            {"id": "verbose", "type": "boolean", "currentValue": true}
        ]});
        let options = config_options(&reply);
        assert_eq!(options.len(), 2);
        assert_eq!(options[0].current, "b");
        assert_eq!(options[0].category.as_deref(), Some("model"));
        assert_eq!(
            options[0]
                .values
                .iter()
                .map(|value| value.value.as_str())
                .collect::<Vec<_>>(),
            ["a", "b", "c"]
        );
        assert_eq!(options[1].id, "mode");
        assert!(config_options(&json!(null)).is_empty());
    }

    fn effort(current: &str) -> Value {
        json!({"configOptions": [
            {"id": "effort", "category": "thought_level", "type": "select",
             "currentValue": current,
             "options": [{"value": "low", "name": "Low"}, {"value": "default", "name": "Default"}]}
        ]})
    }

    fn reply(id: u64, current: &str) -> Incoming {
        Incoming::Response {
            id,
            result: Ok(effort(current)),
        }
    }

    fn update(session: &str, current: &str) -> Incoming {
        let mut update = effort(current);
        update["sessionUpdate"] = json!("config_option_update");
        Incoming::Notification {
            method: "session/update".into(),
            params: json!({"sessionId": session, "update": update}),
        }
    }

    fn applied(step: Step) -> Option<String> {
        match step {
            Step::Applied(options) => Some(options[0].current.clone()),
            _ => None,
        }
    }

    #[test]
    fn a_reply_reporting_the_value_applies_it() {
        let mut wait = SettingWait::new(4, "s1", "effort", "low");
        assert_eq!(
            applied(wait.observe(reply(4, "low"))).as_deref(),
            Some("low")
        );
    }

    #[test]
    fn a_stale_reply_is_applied_by_the_update_after_it() {
        // Observed with OpenCode 2.4.2: the reply still said `default` and the
        // `config_option_update` that followed said `low` (GEN-288).
        let mut wait = SettingWait::new(4, "s1", "effort", "low");
        assert_eq!(wait.observe(reply(4, "default")), Step::Stale);
        assert_eq!(wait.reported(), Some(Some("default")));
        assert_eq!(wait.observe(update("s2", "low")), Step::Waiting);
        assert_eq!(wait.observe(reply(3, "low")), Step::Waiting);
        assert_eq!(
            applied(wait.observe(update("s1", "low"))).as_deref(),
            Some("low")
        );
    }

    #[test]
    fn an_update_before_the_reply_applies_when_the_reply_comes() {
        let mut wait = SettingWait::new(4, "s1", "effort", "low");
        assert_eq!(wait.observe(update("s1", "low")), Step::Waiting);
        assert_eq!(
            applied(wait.observe(reply(4, "default"))).as_deref(),
            Some("low")
        );

        // A later update with another value replaces the earlier one.
        let mut wait = SettingWait::new(4, "s1", "effort", "low");
        wait.observe(update("s1", "low"));
        wait.observe(update("s1", "default"));
        assert_eq!(wait.observe(reply(4, "default")), Step::Stale);
    }

    #[test]
    fn a_refused_change_and_an_unchanged_setting_are_not_applied() {
        let mut wait = SettingWait::new(4, "s1", "effort", "max");
        let error = RpcError {
            code: -32602,
            message: "Invalid params".into(),
            data: Value::Null,
        };
        assert_eq!(
            wait.observe(Incoming::Response {
                id: 4,
                result: Err(error.clone()),
            }),
            Step::Refused(error)
        );

        let mut wait = SettingWait::new(4, "s1", "effort", "low");
        assert_eq!(wait.observe(reply(4, "default")), Step::Stale);
        assert_eq!(wait.observe(update("s1", "default")), Step::Waiting);
        assert_eq!(wait.reported(), Some(Some("default")));
    }
}
