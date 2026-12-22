use crate::connection::{CallFailure, Connection, Incoming};
use bytebite_code_provider::execution::{PromptGuard, PromptReadiness};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};
use tokio::time;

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
    /// The reply's own `_meta`, where an agent advertises its extensions,
    /// such as OpenCode's `steering`.
    pub meta: Value,
}
impl Agent {
    /// Whether the agent can reopen a saved session in a new process.
    pub fn loads_sessions(&self) -> bool {
        self.capabilities["loadSession"] == true
    }
}

/// An MCP server the agent reaches over Streamable HTTP, sending `headers`
/// on every request. A header value may be a credential, so `Debug` names
/// the headers without their values.
#[derive(Clone)]
pub struct HttpMcpServer {
    pub name: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
}

impl HttpMcpServer {
    fn wire(&self) -> Value {
        let headers: Vec<Value> = self
            .headers
            .iter()
            .map(|(name, value)| json!({"name": name, "value": value}))
            .collect();
        json!({"type": "http", "name": self.name, "url": self.url, "headers": headers})
    }
}

impl std::fmt::Debug for HttpMcpServer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let headers: Vec<&str> = self.headers.iter().map(|(name, _)| name.as_str()).collect();
        formatter
            .debug_struct("HttpMcpServer")
            .field("name", &self.name)
            .field("url", &self.url)
            .field("headers", &headers)
            .finish()
    }
}

fn wire_servers(servers: &[HttpMcpServer]) -> Value {
    servers.iter().map(HttpMcpServer::wire).collect()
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
        self.initialize_with_meta(name, title, version, answers_forms, None)
            .await
    }

    /// `initialize` with the agent-specific client capabilities in `meta`,
    /// sent as `clientCapabilities._meta`, such as OpenCode's opt-in to its
    /// child sessions' updates.
    pub async fn initialize_with_meta(
        &mut self,
        name: &str,
        title: &str,
        version: &str,
        answers_forms: bool,
        meta: Option<Value>,
    ) -> Result<Agent, CallFailure> {
        let mut capabilities = json!({
            "fs": {"readTextFile": false, "writeTextFile": false},
            "terminal": false
        });
        if answers_forms {
            capabilities["elicitation"] = json!({"form": {}});
        }
        if let Some(meta) = meta {
            capabilities["_meta"] = meta;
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
            meta: reply["_meta"].take(),
        })
    }

    /// Open a new session with `servers` as its MCP servers and `meta`, an
    /// agent's own extension of the request, as its `_meta`.
    pub async fn new_session(
        &mut self,
        cwd: &Path,
        servers: &[HttpMcpServer],
        meta: Option<&Value>,
    ) -> Result<Session, CallFailure> {
        self.open_session(None, cwd, servers, meta).await
    }

    pub async fn fork_session(
        &mut self,
        source: &str,
        cwd: &Path,
        servers: &[HttpMcpServer],
        meta: Option<&Value>,
    ) -> Result<Session, CallFailure> {
        self.open_session(Some(source), cwd, servers, meta).await
    }

    async fn open_session(
        &mut self,
        source: Option<&str>,
        cwd: &Path,
        servers: &[HttpMcpServer],
        meta: Option<&Value>,
    ) -> Result<Session, CallFailure> {
        let mut params = json!({"cwd": cwd.to_string_lossy(), "mcpServers": wire_servers(servers)});
        let method = if let Some(source) = source {
            params["sessionId"] = json!(source);
            "session/fork"
        } else {
            "session/new"
        };
        if let Some(meta) = meta {
            params["_meta"] = meta.clone();
        }
        let reply = self.call(method, params, SESSION_LIMIT).await?;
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

    /// Reopen a saved session with `servers` as its MCP servers. The agent
    /// replays its history as updates before it replies; they are dropped here
    /// and never become new history.
    pub async fn load_session(
        &mut self,
        session: &str,
        cwd: &Path,
        servers: &[HttpMcpServer],
        meta: Option<&Value>,
    ) -> Result<Vec<ConfigOption>, CallFailure> {
        let mut params = json!({"sessionId": session, "cwd": cwd.to_string_lossy(), "mcpServers": wire_servers(servers)});
        if let Some(meta) = meta {
            params["_meta"] = meta.clone();
        }
        let reply = self.call("session/load", params, SESSION_LIMIT).await?;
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
        let reported = current_value(&options, config_id);
        if reported != Some(value) {
            return Err(CallFailure::Refused(
                self.unapplied(config_id, value, reported),
            ));
        }
        Ok(options)
    }

    /// Change one setting and confirm the agent reports the requested value,
    /// either in the reply or in a `config_option_update` for this session
    /// within `UPDATE_LIMIT` after the reply. OpenCode sometimes reports a new
    /// effort only in that update (GEN-288). An update before the reply may be
    /// left over from an earlier change, so it confirms nothing. As in `call`,
    /// other frames are dropped and agent requests refused while waiting.
    pub async fn set_config_option_with_update(
        &mut self,
        session: &str,
        config_id: &str,
        value: &str,
    ) -> Result<Vec<ConfigOption>, CallFailure> {
        self.set_config_option_with_update_observing(session, config_id, value, |_, _| {})
            .await
    }

    /// `set_config_option_with_update`, handing every other notification
    /// that arrives while it waits to `notified` with its method and params
    /// (OpenCode's background children report meanwhile, GEN-302).
    pub async fn set_config_option_with_update_observing(
        &mut self,
        session: &str,
        config_id: &str,
        value: &str,
        mut notified: impl FnMut(&str, &Value),
    ) -> Result<Vec<ConfigOption>, CallFailure> {
        let reply = self
            .call_observing(
                "session/set_config_option",
                json!({"sessionId": session, "configId": config_id, "value": value}),
                HANDSHAKE_LIMIT,
                &mut notified,
            )
            .await?;
        let options = config_options(&reply);
        let reported = current_value(&options, config_id).map(str::to_owned);
        if reported.as_deref() == Some(value) {
            return Ok(options);
        }
        // One bound from the reply: nothing that follows, a repeated reply
        // included, extends it. A refusal names the latest value reported.
        let mut reported = reported;
        let update = time::timeout(UPDATE_LIMIT, async {
            loop {
                match self.read().await? {
                    Incoming::Notification { method, params }
                        if method == "session/update"
                            && params["sessionId"] == session
                            && params["update"]["sessionUpdate"] == "config_option_update" =>
                    {
                        let options = config_options(&params["update"]);
                        match current_value(&options, config_id) {
                            Some(current) if current == value => {
                                return Ok::<_, String>(options);
                            }
                            Some(current) => reported = Some(current.to_owned()),
                            None => {}
                        }
                    }
                    Incoming::Notification { method, params } => notified(&method, &params),
                    Incoming::Request { id, .. } => self.refuse(&id).await?,
                    Incoming::Response { .. } => {}
                }
            }
        })
        .await;
        match update {
            Ok(Ok(options)) => Ok(options),
            Ok(Err(error)) => Err(CallFailure::Broken(error)),
            Err(_) => Err(CallFailure::Refused(self.unapplied(
                config_id,
                value,
                reported.as_deref(),
            ))),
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

/// The current value of setting `id`, if the settings hold it.
fn current_value<'o>(options: &'o [ConfigOption], id: &str) -> Option<&'o str> {
    options
        .iter()
        .find(|option| option.id == id)
        .map(|option| option.current.as_str())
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
}
