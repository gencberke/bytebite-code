//! Private two-window acceptance setup. Only phase names enter the step log.
//! The reader and host each compare the complete, independently issued prompt.
use super::remote::wait_status;
use anyhow::{Context, Result, bail, ensure};
use bytebite_code_contracts::{
    RemoteClientAction as Client, RemoteClientResult as Reply, RemoteHostAction as Host,
    RemoteHostMode, RemotePairRequest as Pair, RemoteScope as Scope,
};
use bytebite_code_native::remote::{Peer, Remote};
use bytebite_code_native_client::remote_access::Request;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

pub(super) const HOST: &str = "Archive host";
pub(super) const OTHER: &str = "Second host";
const READER: &str = "Archive reader";

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Phase {
    Host,
    HostA,
    HostB,
    HostSibling,
    BindA,
    BindB,
    BindSibling,
    RevokeSibling,
    HostArchive,
    HostRestore,
    Offered,
    Read,
    Restored,
    Manage,
    Finish,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Account {
    port: u16,
    username: String,
    password: String,
}

// The coordinator waits for a response before each write. No buffered line
// may cross from one UI step to another.
async fn receive<T: DeserializeOwned>() -> Result<T> {
    let mut bytes = Vec::new();
    BufReader::new(tokio::io::stdin())
        .take(4097)
        .read_until(b'\n', &mut bytes)
        .await?;
    ensure!(
        bytes.len() <= 4096 && bytes.last() == Some(&b'\n'),
        "invalid driver input"
    );
    serde_json::from_slice(&bytes).map_err(|_| anyhow::anyhow!("invalid desktop handshake"))
}

async fn send(message: impl Serialize) -> Result<()> {
    let mut line = serde_json::to_vec(&message)?;
    ensure!(line.len() < 4096);
    line.push(b'\n');
    let mut output = tokio::io::stdout();
    output.write_all(&line).await?;
    output.flush().await?;
    Ok(())
}

async fn submit(remote: &Remote, action: Request) -> Result<Reply> {
    match action.submit(remote.clone()).await {
        Ok(Ok(reply)) => Ok(reply),
        _ => bail!("desktop access request failed"),
    }
}

async fn enroll(remote: &Remote, register: bool, label: &str) -> Result<()> {
    let Account {
        port,
        username,
        password,
    } = receive().await?;
    ensure!(
        port > 0
            && username.starts_with("native-")
            && username.len() == 23
            && password.len() == 48
            && password.bytes().all(|b| b.is_ascii_hexdigit()),
        "expected a synthetic loopback account"
    );
    let enable = Client::Enable {
        origin: format!("http://127.0.0.1:{port}"),
        label: label.into(),
        username,
        password,
        register,
    };
    ensure!(
        matches!(
            submit(remote, Request::Outgoing(enable)).await?,
            Reply::Enabled { .. }
        ),
        "desktop enrollment failed"
    );
    Ok(())
}

fn scopes(manage: bool) -> Vec<Scope> {
    if manage {
        vec![Scope::Read, Scope::Operate]
    } else {
        vec![Scope::Read]
    }
}

async fn host(remote: &Remote, phase: Phase) -> Result<()> {
    let second = matches!(phase, Phase::HostB);
    let archive = matches!(phase, Phase::Host);
    enroll(remote, !second, if second { OTHER } else { HOST }).await?;
    ensure!(matches!(
        submit(remote, Request::Incoming(Host::Allow)).await?,
        Reply::Ok
    ));
    let online = wait_status(remote, |s| matches!(s.mode, RemoteHostMode::Online)).await?;
    ensure!(online.grants.is_empty() && online.pending.is_empty() && online.host_id.is_some());
    send("online").await?;
    let mut first: Option<Pair> = None;
    // The archive journey exercises scope replacement. Each additional
    // retention host instead receives its own two-sided management grant.
    for manage in [false, true].into_iter().filter(|m| archive || *m) {
        let reader: Pair = receive().await?;
        let status = wait_status(remote, |s| !s.pending.is_empty()).await?;
        let [pair] = status.pending.as_slice() else {
            bail!("ambiguous desktop pairing")
        };
        ensure!(
            pair == &reader
                && pair.label == READER
                && pair.scopes == scopes(manage)
                && Some(&pair.host_id) == online.host_id.as_ref()
                && pair.digits.len() == 8
                && pair.digits.bytes().all(|b| b.is_ascii_digit()),
            "desktop pairing mismatch"
        );
        if let Some(old) = &first {
            ensure!(
                old.client_id == pair.client_id
                    && old.request_id != pair.request_id
                    && matches!(status.grants.as_slice(), [g] if g.request_id == old.request_id),
                "expected the same reader and a fresh request"
            );
        }
        send(pair).await?;
        ensure!(
            receive::<Pair>().await? == *pair,
            "reader did not confirm the same prompt"
        );
        let decide = Host::Decide {
            request_id: pair.request_id.clone(),
            client_id: pair.client_id.clone(),
            digits: pair.digits.clone(),
            approve: true,
            scopes: scopes(manage),
            session_controls: Some(manage),
        };
        ensure!(matches!(
            submit(remote, Request::Decision(pair.clone(), decide)).await?,
            Reply::Ok
        ));
        wait_status(remote, |s| {
            s.pending.is_empty()
                && matches!(s.grants.as_slice(), [g] if g.request_id == pair.request_id
                    && g.client_id == pair.client_id && g.scopes == pair.scopes
                    && (g.session_controls == Some(true)) == manage)
        })
        .await?;
        if !manage {
            first = Some(reader);
        }
        send("granted").await?;
        if matches!(phase, Phase::HostSibling) {
            let origin = online.origin.as_deref().context("missing test origin")?;
            revoke_sibling(remote, pair, origin).await?;
        }
    }
    ensure!(
        receive::<String>().await? == if archive { "restored" } else { "finish" },
        "unexpected coordinator command"
    );
    Ok(())
}

async fn revoke_sibling(remote: &Remote, pair: &Pair, origin: &str) -> Result<()> {
    // Revoke takes only a client ID. Refuse any drift from the sole prompt
    // just approved in this fresh loopback profile.
    ensure!(
        !pair.request_id.is_empty() && receive::<String>().await? == pair.request_id,
        "expected the confirmed sibling grant"
    );
    let current = remote
        .status()
        .await
        .map_err(|_| anyhow::anyhow!("host status failed"))?
        .host;
    ensure!(
        matches!(current.mode, RemoteHostMode::Online)
            && current.origin.as_deref() == Some(origin)
            && current.host_id.as_ref() == Some(&pair.host_id)
            && current.pending.is_empty()
            && current.pending_revocations == 0
            && matches!(current.grants.as_slice(), [g] if g.request_id == pair.request_id
                && g.client_id == pair.client_id && g.label == pair.label
                && g.scopes == pair.scopes && g.session_controls == Some(true)),
        "expected exactly the freshly approved sibling reader"
    );
    let revoke = Host::Revoke {
        client_id: pair.client_id.clone(),
    };
    ensure!(matches!(
        submit(remote, Request::Incoming(revoke)).await?,
        Reply::Ok
    ));
    wait_status(remote, |s| {
        matches!(s.mode, RemoteHostMode::Online)
            && s.origin.as_deref() == Some(origin)
            && s.host_id.as_ref() == Some(&pair.host_id)
            && s.pending.is_empty()
            && s.grants.is_empty()
            && s.pending_revocations == 0
    })
    .await?;
    send("revoked").await
}

async fn observe_revoke(remote: &Remote, peer: Peer) -> Result<()> {
    // Subscribe before releasing the host. Never refresh or sign out to
    // provoke cleanup. Losing the transport alone must not pass this check.
    let mut changes = remote.grant_changes();
    ensure!(
        peer.manage()
            && changes
                .borrow_and_update()
                .as_ref()
                .is_some_and(|d| { d.lists(&peer) && d.read_access().len() == 1 }),
        "expected the original live sibling grant"
    );
    send(peer.activity_id()).await?;
    ensure!(receive::<String>().await? == "revoked");
    while changes.changed().await.is_ok() {
        if changes
            .borrow_and_update()
            .as_ref()
            .is_some_and(|d| d.revoked(&peer) && !d.has_read_grant())
        {
            return Ok(());
        }
    }
    bail!("reader grant watch closed before revocation")
}

async fn reader(remote: &Remote, phase: Phase) -> Result<()> {
    let dual = matches!(phase, Phase::BindA | Phase::BindB);
    let manage = !matches!(phase, Phase::Read);
    let target = if matches!(phase, Phase::BindB) {
        OTHER
    } else {
        HOST
    };
    if matches!(phase, Phase::Read | Phase::BindA | Phase::BindSibling) {
        enroll(remote, false, READER).await?;
    }
    let count = if dual { 2 } else { 1 };
    let (host_id, client_id) = loop {
        let status = remote
            .status()
            .await
            .map_err(|_| anyhow::anyhow!("reader status failed"))?;
        let devices = status.devices();
        ensure!(devices.len() <= count, "unexpected computers");
        if !dual
            && let [device] = devices.as_slice()
            && device.accepting
        {
            ensure!(device.label == HOST && !device.signed_out);
        }
        if devices.len() == count
            && let Some(device) = devices.iter().find(|d| d.label == target && d.accepting)
        {
            ensure!(
                !device.signed_out && devices.iter().filter(|d| d.label == target).count() == 1
            );
            if matches!(phase, Phase::Manage) {
                let Some(peer) = &device.peer else {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                };
                ensure!(remote.readable(peer) && !peer.manage() && !peer.permits(Scope::Operate));
            } else {
                ensure!(device.binding.is_none());
            }
            break (
                device.host_id.clone().context("missing host")?,
                status.client.client_id.context("missing reader")?,
            );
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    let action = Client::Request {
        host_id: host_id.clone(),
        scopes: scopes(manage),
    };
    let Reply::Pending { request } = submit(remote, Request::Outgoing(action)).await? else {
        bail!("missing reader prompt")
    };
    ensure!(
        request.host_id == host_id
            && request.client_id == client_id
            && request.label == READER
            && request.scopes == scopes(manage),
        "unexpected reader request"
    );
    send(&request).await?;
    ensure!(
        receive::<Pair>().await? == request,
        "host did not verify the same prompt"
    );
    send(&request).await?;
    loop {
        let status = remote
            .status()
            .await
            .map_err(|_| anyhow::anyhow!("reader status failed"))?;
        let devices = status.devices();
        if devices.len() == count
            && let Some(device) = devices
                .iter()
                .find(|d| d.host_id.as_ref() == Some(&host_id))
            && let (Some(binding), Some(peer)) = (&device.binding, &device.peer)
            && binding.request_id == request.request_id
            && remote.readable(peer)
        {
            ensure!(
                binding.active
                    && binding.client_id == client_id
                    && binding.host_id == host_id
                    && binding.scopes == request.scopes
                    && peer.activity_id() == request.request_id
                    && peer.manage() == manage,
                "unexpected live archive permissions"
            );
            return send("connected").await;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

pub(super) async fn run(phase: Phase, remote: Remote, mounted: Option<Peer>) -> Result<()> {
    send(phase).await?;
    match phase {
        Phase::Host => return host(&remote, phase).await,
        Phase::HostA | Phase::HostB | Phase::HostSibling => host(&remote, phase).await?,
        Phase::RevokeSibling => {
            return observe_revoke(&remote, mounted.context("expected two sibling editors")?).await;
        }
        Phase::Restored => return Ok(()),
        Phase::HostArchive | Phase::Offered => {
            let expected = if matches!(phase, Phase::HostArchive) {
                "offered"
            } else {
                "host_restore"
            };
            ensure!(
                receive::<String>().await? == expected,
                "unexpected archive event"
            );
            return Ok(());
        }
        Phase::HostRestore => ensure!(
            receive::<String>().await? == "finish",
            "unexpected host event"
        ),
        Phase::Read | Phase::Manage | Phase::BindA | Phase::BindB | Phase::BindSibling => {
            return reader(&remote, phase).await;
        }
        Phase::Finish => {}
    }
    ensure!(remote.sign_out().await.is_ok(), "desktop sign-out failed");
    Ok(())
}
