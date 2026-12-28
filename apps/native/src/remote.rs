//! Local account and consent controls. A remote computer only supplies the
//! restricted history projection, never a local command or a provider path.
mod devices;
mod drafts;
mod forks;
pub(crate) use forks::Ticket as ForkTicket;
mod grants;
pub use grants::Directory;
mod launch;
mod reader;
pub(crate) use drafts::{Draft, DraftKey};
pub(crate) use launch::Choice;
pub(crate) use reader::{AccessChange, SessionView};

use crate::host::Host;
use bytebite_code_contracts::{
    RemoteClientAction as ClientAction, RemoteClientResult as ClientResult, RemoteClientStatus,
    RemoteHostAction as HostAction, RemoteHostResult as HostResult, RemoteHostStatus,
};
use bytebite_code_remote::{RemoteClient, RemoteHost};
pub use devices::{Device, Peer};

const UNAVAILABLE: &str = "Local data is unavailable. Reopen ByteBite Code to reconnect.";

#[derive(Clone)]
pub struct Remote {
    host: RemoteHost,
    status_order: std::sync::Arc<tokio::sync::Mutex<()>>,
    client: Option<RemoteClient>,
    pub(crate) drafts: drafts::Drafts,
}

#[derive(Clone)]
pub struct Status {
    pub host: RemoteHostStatus,
    pub client: RemoteClientStatus,
}

impl Status {
    pub fn signed_in(&self) -> bool {
        self.host.host_id.is_some() || self.client.client_id.is_some()
    }

    pub fn access(&self, enable: bool) -> HostAction {
        if !enable {
            HostAction::Disable
        } else if self.host.host_id.is_some() {
            HostAction::Resume
        } else {
            HostAction::Allow
        }
    }
}

impl Remote {
    /// Create once on the startup worker. Clones share one set of routes,
    /// credentials, and in-progress enrollment with the Settings view.
    pub fn new(host: &Host) -> Self {
        Self {
            host: host.remote.clone(),
            status_order: Default::default(),
            drafts: drafts::Drafts::open(&host.directory),
            client: host
                .engine
                .read_settings()
                .is_ok()
                .then(|| RemoteClient::new(&host.directory)),
        }
    }

    fn client_owner(&self) -> Result<&RemoteClient, String> {
        self.client.as_ref().ok_or_else(|| UNAVAILABLE.to_owned())
    }

    /// A client status read renews leases and starts due dials. Read the
    /// local host last so a slow refresh cannot hide an intervening Disable.
    pub async fn status(&self) -> Result<Status, String> {
        // Settings must still expose local revocation when the client fails.
        let client = self
            .client_status()
            .await
            .unwrap_or_else(|message| RemoteClientStatus {
                message: Some(message),
                ..Default::default()
            });
        self.status_with_client(client).await
    }

    pub fn grant_changes(&self) -> tokio::sync::watch::Receiver<Option<Directory>> {
        self.drafts.directory.subscribe()
    }

    async fn client_status(&self) -> Result<RemoteClientStatus, String> {
        // Order the read and its publication together across windows and
        // reader tasks. Sign-out and host revocation never wait on this gate.
        let _order = self.status_order.lock().await;
        match self.client(ClientAction::Status).await? {
            ClientResult::Status { status } => {
                self.drafts.reconcile(&status);
                Ok(status)
            }
            _ => Err("Could not read the account on this computer.".into()),
        }
    }

    async fn status_with_client(&self, client: RemoteClientStatus) -> Result<Status, String> {
        let HostResult::Status { status } = self.host.action(HostAction::Status).await? else {
            return Err("Could not read remote access on this computer.".into());
        };
        Ok(Status {
            host: *status,
            client,
        })
    }

    /// Never serialize local revocation behind enrollment or a directory call.
    pub async fn host(&self, action: HostAction) -> Result<(), String> {
        match action {
            HostAction::Allow => self.host.allow(self.client_owner()?).await?,
            action => self.host.action(action).await?,
        };
        Ok(())
    }

    /// Passwords, sign-in codes and recovery codes travel only with the
    /// initiating request and reply. They never belong in a status snapshot.
    pub async fn client(&self, action: ClientAction) -> Result<ClientResult, String> {
        let client = self.client_owner()?;
        match action {
            ClientAction::Join => client.join(&self.host).await,
            ClientAction::Exchange { .. } => {
                Err("Open a connected computer to read its sessions.".into())
            }
            action => client.action(action).await,
        }
    }

    pub async fn sign_out(&self) -> Result<(), String> {
        let clear = self.drafts.clear();
        // Either local key must be retired even if the other cannot be removed.
        let (incoming, outgoing) = tokio::join!(
            self.host(HostAction::SignOut),
            self.client(ClientAction::SignOut)
        );
        incoming.and(outgoing.map(|_| ())).and(clear)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_codex::CodexProvider;
    use bytebite_code_engine::Engine;
    use std::{fs, sync::Arc};

    #[tokio::test]
    async fn no_account_means_no_implicit_access_or_unvalidated_gateway() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&root).unwrap();
        let engine = Engine::new(
            root.clone(),
            Arc::new(CodexProvider::new(root.join("unused"))),
        );
        let remote = Remote {
            host: RemoteHost::new(engine.clone(), Some(&root)),
            status_order: Default::default(),
            drafts: drafts::Drafts::open(&root),
            client: Some(RemoteClient::new(&root)),
        };
        let peer = devices::test_peer();
        let mut unavailable = remote.clone();
        unavailable.client = None;
        // A failed read blocks access without masquerading as a signed-out
        // client. A successfully read empty account really does end access.
        assert_eq!(unavailable.reader_cursor(&peer).await, Ok(None));
        assert!(unavailable.cursor(&peer).await.is_err());
        assert!(unavailable.status().await.is_ok());
        drop(unavailable);
        assert_eq!(remote.reader_cursor(&peer).await, Err(AccessChange::Grant));
        assert!(remote.host(HostAction::Allow).await.is_err());
        assert!(remote.client(ClientAction::Join).await.is_err());
        let result = remote
            .client(ClientAction::Enable {
                origin: "invalid address".into(),
                label: "Desktop".into(),
                username: "test".into(),
                password: "private test value".into(),
                register: false,
            })
            .await;
        assert!(matches!(result, Err(message) if !message.contains("private test value")));
        assert!(!root.join("remote-host.json").exists());
        assert!(!root.join("remote-client.json").exists());
        remote.host(HostAction::Disable).await.unwrap();
        remote.sign_out().await.unwrap();
        remote.host.shutdown();
        drop(remote);
        engine.shutdown().await;
        fs::remove_dir_all(root).unwrap();
    }
}
