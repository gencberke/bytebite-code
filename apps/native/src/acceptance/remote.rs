//! Loopback companion to tests/remote/connected.mjs. Drive the same Remote
//! instance as Settings. Credentials stay out of steps, captures and events.
#[path = "credentials.rs"]
mod credentials;

use anyhow::{Context, Result, bail, ensure};
use bytebite_code_contracts::{
    ItemKind, RemoteClientAction, RemoteClientResult, RemoteHostAction as Action, RemoteHostMode,
    RemoteHostStatus, RemotePairRequest, RemoteScope as Scope, Session, TurnStatus,
};
use bytebite_code_native::{host::Host, remote::Remote};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{io::IsTerminal, sync::Arc, time::Duration};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

pub(super) fn isolate() -> Result<()> {
    ensure!(
        !std::io::stdin().is_terminal() && !std::io::stdout().is_terminal(),
        "expected private driver pipes"
    );
    keyring::set_default_credential_builder(Box::<credentials::ProcessKeys>::default());
    Ok(())
}

#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Request {
    Start {
        port: u16,
        username: String,
        password: String,
    },
    Pending {
        label: String,
    },
    Approve {
        label: String,
        digits: String,
        scopes: Vec<Scope>,
        session_controls: bool,
    },
    Revoke {
        label: String,
    },
    ExpectPrompt {
        text: String,
    },
    ExpectNewSession {
        session: String,
        text: String,
    },
    Activity,
    Close,
}

async fn wait_status(
    remote: &Remote,
    ready: impl Fn(&RemoteHostStatus) -> bool,
) -> Result<RemoteHostStatus> {
    for _ in 0..100 {
        let status = remote
            .status()
            .await
            .map_err(|_| anyhow::anyhow!("Remote status failed"))?
            .host;
        if ready(&status) {
            return Ok(status);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    bail!("Remote status did not converge")
}

fn receipt(session: &Session, text: &str) -> Result<Value> {
    let mut messages = session
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::UserMessage && i.text == text);
    let item = messages.next().context("missing message in host history")?;
    ensure!(messages.next().is_none(), "duplicate message");
    ensure!(
        session
            .turns
            .iter()
            .any(|t| t.id == item.turn_id && t.status == TurnStatus::Completed),
        "incomplete turn"
    );
    Ok(json!({"session":session.id,"turn":item.turn_id}))
}

fn allowed(label: &str, scopes: &[Scope]) -> bool {
    let expected = match label {
        "Reader" => &[Scope::Read][..],
        "Phone" => &[
            Scope::Read,
            Scope::Operate,
            Scope::Respond,
            Scope::Import,
            Scope::FileRead,
            Scope::FileWrite,
            Scope::Terminal,
        ],
        _ => return false,
    };
    scopes.len() == expected.len() && expected.iter().all(|scope| scopes.contains(scope))
}

async fn serve(host: &Host, remote: &Remote) -> Result<()> {
    let snapshot = host.engine.snapshot();
    let [seed] = snapshot.sessions.as_slice() else {
        bail!("expected one seed session")
    };
    let prompt = "Read fixture.txt and summarize this project.";
    receipt(seed, prompt)?;
    ensure!(seed.project_id.is_some() && seed.workspace.ends_with("remote-workbench"));
    let mut pending: Option<RemotePairRequest> = None;
    let mut input = BufReader::new(tokio::io::stdin());
    let mut output = tokio::io::stdout();
    for index in 0..24 {
        let mut line = vec![];
        (&mut input).take(4097).read_until(b'\n', &mut line).await?;
        ensure!(
            line.len() <= 4096 && line.last() == Some(&b'\n'),
            "invalid driver input"
        );
        let request: Request =
            serde_json::from_slice(&line).map_err(|_| anyhow::anyhow!("invalid Remote request"))?;
        ensure!((index == 0) == matches!(request, Request::Start { .. }));
        let mut reply = match request {
            Request::Start {
                port,
                username,
                password,
            } => {
                ensure!(port > 0 && username.starts_with("native-") && password.len() == 48);
                let label = "Native host";
                let enrolled = remote
                    .client(RemoteClientAction::Enable {
                        origin: format!("http://127.0.0.1:{port}"),
                        label: label.into(),
                        username,
                        password,
                        register: true,
                    })
                    .await;
                ensure!(
                    matches!(enrolled, Ok(RemoteClientResult::Enabled { .. })),
                    "loopback registration failed"
                );
                ensure!(
                    remote.host(Action::Allow).await.is_ok(),
                    "loopback hosting failed"
                );
                wait_status(remote, |s| matches!(s.mode, RemoteHostMode::Online)).await?;
                json!({"label":label,"session":seed.id,"title":seed.title,"prompt":prompt})
            }
            Request::Pending { label } => {
                ensure!(pending.is_none());
                let status = wait_status(remote, |s| !s.pending.is_empty()).await?;
                let [pair] = status.pending.as_slice() else {
                    bail!("ambiguous pairing")
                };
                ensure!(pair.label == label && allowed(&label, &pair.scopes));
                pending = Some(pair.clone());
                json!({"digits":pair.digits,"scopes":pair.scopes})
            }
            Request::Approve {
                label,
                digits,
                scopes,
                session_controls,
            } => {
                let pair = pending.take().context("missing pending device")?;
                ensure!(
                    !session_controls
                        && label == pair.label
                        && digits == pair.digits
                        && allowed(&label, &scopes)
                );
                let action = Action::Decide {
                    request_id: pair.request_id.clone(),
                    client_id: pair.client_id.clone(),
                    digits,
                    approve: true,
                    scopes,
                    session_controls: Some(false),
                };
                ensure!(remote.host(action).await.is_ok(), "pairing failed");
                let status = wait_status(remote, |s| {
                    s.grants.iter().any(|g| g.request_id == pair.request_id)
                })
                .await?;
                let grant = status
                    .grants
                    .iter()
                    .find(|g| g.request_id == pair.request_id)
                    .context("missing grant")?;
                ensure!(
                    grant.client_id == pair.client_id
                        && allowed(&label, &grant.scopes)
                        && grant.session_controls != Some(true)
                );
                json!({"scopes":grant.scopes})
            }
            Request::Revoke { label } => {
                let status =
                    wait_status(remote, |s| s.grants.iter().any(|g| g.label == label)).await?;
                let mut grants = status.grants.iter().filter(|g| g.label == label);
                let grant = grants.next().context("missing device")?;
                ensure!(grants.next().is_none());
                ensure!(
                    remote
                        .host(Action::Revoke {
                            client_id: grant.client_id.clone()
                        })
                        .await
                        .is_ok(),
                    "revoke failed"
                );
                wait_status(remote, |s| {
                    s.grants.iter().all(|g| g.client_id != grant.client_id)
                })
                .await?;
                json!({})
            }
            Request::ExpectPrompt { text } => {
                let mut result = None;
                for _ in 0..100 {
                    let data = host.engine.snapshot();
                    let session = data
                        .sessions
                        .iter()
                        .find(|s| s.id == seed.id)
                        .context("missing seed session")?;
                    if let Ok(value) = receipt(session, &text) {
                        result = Some(value);
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
                result.context("missing completed follow-up")?
            }
            Request::ExpectNewSession { session: id, text } => {
                let data = host.engine.snapshot();
                ensure!(id != seed.id && data.sessions.len() == 2);
                let session = data
                    .sessions
                    .iter()
                    .find(|s| s.id == id)
                    .context("missing session")?;
                ensure!(
                    session.project_id == seed.project_id && session.workspace == seed.workspace
                );
                receipt(session, &text)?
            }
            Request::Activity => {
                let status = wait_status(remote, |s| s.activity.is_empty()).await?;
                ensure!(status.grants.is_empty() && !host.remote.has_live_work());
                json!({"activity":status.activity})
            }
            Request::Close => {
                ensure!(remote.sign_out().await.is_ok(), "loopback sign out failed");
                output.write_all(b"{\"ok\":true}\n").await?;
                output.flush().await?;
                return Ok(());
            }
        };
        reply["ok"] = json!(true);
        output.write_all(format!("{reply}\n").as_bytes()).await?;
        output.flush().await?;
    }
    bail!("unexpected number of Remote requests")
}

pub(super) async fn run(host: Arc<Host>, remote: Remote) -> Result<()> {
    let result = serve(&host, &remote).await;
    if result.is_err() {
        let _ = remote.sign_out().await;
    }
    result
}
