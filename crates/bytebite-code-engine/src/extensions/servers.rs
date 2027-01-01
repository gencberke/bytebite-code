//! Server changes and sign-ins a harness makes with its own command.
use super::*;
use bytebite_code_contracts::{ExtensionEdit, ServerSignIn};
use bytebite_code_provider::extensions::command_name;
use bytebite_code_provider::sign_in::SignInRequest;
use tokio::sync::oneshot;

impl Source {
    /// The reviewed address of a server that holds nothing else to carry over.
    pub(super) fn copyable_address(&self, revision: &str, name: &str) -> Result<String, String> {
        let Format::Config(read, _) = self.format else {
            return Err(STALE.into());
        };
        if self.ambiguous {
            return Err(STALE.into());
        }
        let root = OpenWorkspace::open(&self.root).map_err(|_| STALE)?;
        let text = self.read_text(&root, &mut { LIMIT }).map_err(|_| STALE)?;
        if self.revision(&root, Some(&text)).map_err(|_| STALE)? != revision {
            return Err(STALE.into());
        }
        read(&text)
            .ok_or(STALE)?
            .into_iter()
            .find(|row| row.kind == ExtensionKind::McpServer && row.name == name && row.plain)
            .and_then(|row| row.address)
            .ok_or_else(|| "Add this server in the harness. It has settings of its own.".into())
    }

    pub(super) fn command(
        &self,
        change: &ExtensionChange,
    ) -> Result<(String, ServerChange), String> {
        let instance = self.readers.first().ok_or(STALE)?.clone();
        let root = OpenWorkspace::open(&self.root).map_err(|_| STALE)?;
        let text = self.current(&root, change)?.unwrap_or_default();
        let Format::Config(read, _) = self.format else {
            return Err(STALE.into());
        };
        let declared = |name: &str| {
            read(&text)
                .is_some_and(|rows| rows.iter().any(|row| row.name.eq_ignore_ascii_case(name)))
        };
        let change = match &change.edit {
            ExtensionEdit::AddServer { name, url, .. }
                if bytebite_code_provider::extensions::valid_server(name, url)
                    && command_name(name)
                    && !declared(name) =>
            {
                ServerChange::Add {
                    name: name.clone(),
                    url: url.clone(),
                }
            }
            ExtensionEdit::RemoveServer { name } if command_name(name) && declared(name) => {
                ServerChange::Remove { name: name.clone() }
            }
            _ => return Err("Change this server in the harness.".into()),
        };
        Ok((instance, change))
    }
}

impl Engine {
    /// Apply one reviewed change, with the harness's command where it owns the file.
    pub async fn apply_extension(&self, change: ExtensionChange) -> Result<(), String> {
        let _writer = WRITING.try_lock().map_err(|_| BUSY)?;
        // The agent can replace its proposal while this is being written.
        let proposal = change.proposal.clone();
        let agent = proposal.and_then(|id| self.proposing_agent(&id));
        let removed = match &change.edit {
            ExtensionEdit::RemoveServer { name } => Some(name.clone()),
            _ => None,
        };
        let engine = self.clone();
        let written = tokio::task::spawn_blocking(move || engine.write_extension(change))
            .await
            .map_err(|_| STALE)??;
        if let Some((instance, change)) = written.command {
            let provider = self
                .extension_context()?
                .providers
                .get(&instance)
                .ok_or(STALE)?;
            let registry = self.cli_registry(&instance, &provider)?;
            let directory = self.cli_directory(&instance, &provider).await?;
            let result = provider
                .change_server(directory.path(), &change, registry)
                .await;
            let mut state = self.0.lock_state()?;
            self.forget_command_catalogs(&mut state, &instance);
            result?;
        }
        self.remember_agent(agent, written.added, removed)
    }

    /// Wait for the user to finish in the browser. Dropping this stops the harness.
    /// Other extension changes stay available meanwhile.
    pub async fn sign_in_to_server(&self, request: ServerSignIn) -> Result<(), String> {
        self.start_server_sign_in(request, None).await
    }

    /// Bind a local confirmation to the exact profile declaration the user reviewed.
    pub async fn sign_in_to_reviewed_server(
        &self,
        request: ServerSignIn,
        revision: String,
    ) -> Result<(), String> {
        self.start_server_sign_in(request, Some(revision)).await
    }

    async fn start_server_sign_in(
        &self,
        request: ServerSignIn,
        revision: Option<String>,
    ) -> Result<(), String> {
        let context = self.extension_context()?;
        let provider = context
            .providers
            .get(&request.instance)
            .filter(|p| p.signs_in_to_servers())
            .ok_or("Sign in to this server from the harness.")?;
        let workspace = self.cli_directory(&request.instance, &provider).await?;
        // Finish asynchronous setup before checking the declaration for this launch.
        let wanted = request.clone();
        tokio::task::spawn_blocking(move || context.declared_server(&wanted, revision.as_deref()))
            .await
            .map_err(|_| STALE)??;
        let registry = self.cli_registry(&request.instance, &provider)?;
        let (cancel, cancelled) = oneshot::channel();
        let (finish, finished) = oneshot::channel();
        let id = uuid::Uuid::new_v4();
        // The engine owns the harness, so Quit can stop it while this call still waits.
        {
            let mut state = self.0.lock_state()?;
            if state.closing {
                return Err("The app is closing.".into());
            }
            let engine = self.clone();
            let job = tokio::spawn(async move {
                let result = provider
                    .sign_in_to_server(
                        workspace.path(),
                        &request.name,
                        SignInRequest {
                            email: None,
                            registry: Some(registry),
                            on_url: Box::new(|_| {}),
                            cancel: cancelled,
                        },
                    )
                    .await;
                if let Ok(mut state) = engine.0.lock_state() {
                    state.server_sign_ins.remove(&id);
                    engine.forget_command_catalogs(&mut state, &request.instance);
                }
                let _ = finish.send(result);
            });
            state.server_sign_ins.insert(
                id,
                ServerSignInRun {
                    cancel: Some(cancel),
                    job,
                },
            );
        }
        let _abandoned = Abandoned(self, id);
        finished
            .await
            .unwrap_or_else(|_| Err("Sign-in cancelled.".into()))
    }
}

/// A harness waiting for the user's browser.
pub(crate) struct ServerSignInRun {
    cancel: Option<oneshot::Sender<()>>,
    job: tokio::task::JoinHandle<()>,
}

impl ServerSignInRun {
    pub(crate) fn cancel(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(());
        }
    }

    pub(crate) fn stop(mut self) -> tokio::task::JoinHandle<()> {
        self.cancel();
        self.job
    }
}

/// Stops the harness when the page no longer waits. A finished run is already gone.
struct Abandoned<'a>(&'a Engine, uuid::Uuid);
impl Drop for Abandoned<'_> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.0.0.lock_state()
            && let Some(run) = state.server_sign_ins.get_mut(&self.1)
        {
            run.cancel();
        }
    }
}

impl Inventory {
    /// Only a profile's own remote server. A project's would run the harness in that project.
    fn declared_server(
        &self,
        request: &ServerSignIn,
        revision: Option<&str>,
    ) -> Result<(), String> {
        let mut list = Sources::default();
        let complete = self.collect(
            &mut list,
            Instant::now() + Duration::from_secs(4),
            Scope::Configs,
        );
        if revision.is_some() && !complete {
            return Err(STALE.into());
        }
        let source = list
            .files
            .remove(&request.id)
            .filter(|s| {
                !s.ambiguous && s.project.is_none() && s.readers.contains(&request.instance)
            })
            .ok_or(STALE)?;
        let Format::Config(read, writer) = source.format else {
            return Err(STALE.into());
        };
        // Conflicting alternatives (e.g. JSON and JSONC) lose their writer
        // during collection. A name-only CLI cannot select one of those files.
        if revision.is_some() && writer.is_none() && !source.alternatives.is_empty() {
            return Err(STALE.into());
        }
        let root = OpenWorkspace::open(&source.root).map_err(|_| STALE)?;
        let text = source.read_text(&root, &mut { LIMIT }).map_err(|_| STALE)?;
        if let Some(expected) = revision
            && source.revision(&root, Some(&text)).map_err(|_| STALE)? != expected
        {
            return Err(STALE.into());
        }
        let remote = read(&text).ok_or(STALE)?.into_iter().any(|row| {
            row.kind == ExtensionKind::McpServer
                && row.name == request.name
                && row.endpoint.is_some()
        });
        if !remote || !command_name(&request.name) {
            return Err("Sign in to this server from the harness.".into());
        }
        Ok(())
    }
}
