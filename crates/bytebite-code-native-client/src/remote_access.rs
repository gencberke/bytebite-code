//! Local Settings operations on the same Remote owner used by the workspace.
//! Queue permission decisions before spawning so Disable can invalidate
//! pending work. Never expose a host handle or a raw transport operation.
use crate::remote::Remote;
use bytebite_code_contracts::{
    RemoteClientAction as Client, RemoteClientResult as Reply, RemoteClientStatus,
    RemoteHostAction as Host, RemotePairRequest,
};
pub use bytebite_code_remote::origin;

pub const UNSAVED_ACCESS: &str = bytebite_code_remote::RemoteHost::UNSAVED_ACCESS;

pub fn same_computer(client: &RemoteClientStatus, endpoint: &str, server: &str) -> bool {
    client.client_id.as_deref() == Some(endpoint) && client.origin.as_deref() == Some(server)
}

pub enum Request {
    Incoming(Host),
    Decision(RemotePairRequest, Host),
    RetryAccessSave,
    Outgoing(Client),
    ForgetDevice {
        endpoint_id: String,
        client_ids: Vec<String>,
    },
    Setup {
        endpoint: String,
        origin: String,
        rename: Option<String>,
        access: Option<Host>,
    },
    SignOut,
}

impl Request {
    pub fn submit(self, remote: Remote) -> tokio::task::JoinHandle<Result<Reply, String>> {
        match self {
            // Pairing decisions require the exact displayed prompt. Likewise,
            // sign-out must revoke both roles and clear the local directory.
            Self::Incoming(
                action @ (Host::Allow
                | Host::Resume
                | Host::Disable
                | Host::Revoke { .. }
                | Host::SetSessionControls { .. }
                | Host::StopActivity { .. }),
            ) => {
                let action = remote.host(action);
                tokio::spawn(async move { action.await.map(|_| Reply::Ok) })
            }
            Self::Decision(request, action) => {
                let decide = remote.decide(request, action);
                tokio::spawn(async move { decide.await.map(|_| Reply::Ok) })
            }
            Self::RetryAccessSave => {
                tokio::spawn(async move { remote.retry_access_save().map(|_| Reply::Ok) })
            }
            // Forget must cut incoming access first. Generic exchange and
            // status reads bypass the peer and ordered status paths.
            Self::Outgoing(
                action @ (Client::Enable { .. }
                | Client::GoogleStatus { .. }
                | Client::GoogleBegin { .. }
                | Client::GoogleEnable { .. }
                | Client::Join
                | Client::Request { .. }
                | Client::Rename { .. }
                | Client::Connect { .. }),
            ) => tokio::spawn(async move { remote.client(action).await }),
            Self::ForgetDevice {
                endpoint_id,
                client_ids,
            } => {
                let forget = remote.forget_device(endpoint_id, client_ids);
                tokio::spawn(forget)
            }
            Self::Setup {
                endpoint,
                origin,
                rename,
                access: access @ (None | Some(Host::Allow | Host::Resume | Host::Disable)),
            } => {
                // Capture the generation at submission, including when rename
                // or the directory check delays a permission increase.
                let disable = matches!(access, Some(Host::Disable));
                let enable = access
                    .filter(|_| !disable)
                    .map(|action| remote.host(action));
                tokio::spawn(async move {
                    if disable {
                        remote.host(Host::Disable).await?;
                    }
                    if let Some(label) = rename {
                        let Reply::Ok = remote
                            .client(Client::Rename {
                                endpoint_id: endpoint.clone(),
                                label,
                            })
                            .await?
                        else {
                            return Err("Could not rename this computer.".into());
                        };
                    }
                    if let Some(enable) = enable {
                        let status = remote.status().await?;
                        if !same_computer(&status.client, &endpoint, &origin) {
                            return Err("The signed-in computer changed. Check your settings before continuing.".into());
                        }
                        enable.await?;
                    }
                    Ok(Reply::Ok)
                })
            }
            Self::SignOut => {
                tokio::spawn(async move { remote.sign_out().await.map(|_| Reply::Ok) })
            }
            Self::Incoming(_) | Self::Outgoing(_) | Self::Setup { .. } => {
                tokio::spawn(async { Err("This action is unavailable in Remote access.".into()) })
            }
        }
    }
}
