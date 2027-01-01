use super::*;
use bytebite_code_provider::extensions::{endpoint, valid_server};
use std::path::PathBuf;

#[derive(Clone)]
pub(super) struct Review {
    pub title: String,
    pub note: String,
    pub operation: Operation,
}

#[derive(Clone)]
pub(super) enum Operation {
    Edit(Vec<ExtensionChange>, Option<ExtensionProposal>),
    SharedSkill {
        changes: Vec<ExtensionChange>,
        guards: Vec<(String, String)>,
    },
    Decline(ExtensionProposal),
    Plugin(MarketplaceRequest),
    Folder(PathBuf),
    Download {
        repository: String,
        commit: String,
        path: String,
    },
    SignIn {
        request: ServerSignIn,
        revision: String,
    },
}

impl Operation {
    pub fn proposal(&self) -> Option<&ExtensionProposal> {
        match self {
            Self::Edit(_, proposal) => proposal.as_ref(),
            Self::Decline(proposal) => Some(proposal),
            _ => None,
        }
    }

    /// The configuration files this change was reviewed against.
    pub fn files(&self) -> impl Iterator<Item = &String> {
        let changes = match self {
            Self::Edit(changes, _) | Self::SharedSkill { changes, .. } => changes.as_slice(),
            _ => &[],
        };
        changes.iter().map(|change| &change.id)
    }

    async fn run(
        self,
        engine: LocalWorkspace,
        targets: Vec<String>,
        mut report: Option<&mut setup::Report>,
    ) -> Result<String, String> {
        match self {
            Self::SharedSkill { changes, guards } => {
                let notice = tokio::task::spawn_blocking(move || {
                    engine.change_skill_access(changes, guards)
                })
                .await
                .map_err(
                    |_| "The result is unknown. Check the Skill and its OpenCode permission.",
                )??;
                Ok(notice.unwrap_or_else(|| {
                    "Skill access updated. Running Sessions may keep their current access.".into()
                }))
            }
            Self::Edit(changes, proposal) => {
                let count = changes.len();
                // Skill permissions and links form an ordered sequence. A failed
                // prerequisite must never be followed by the link itself.
                let independent = changes.iter().all(|c| {
                    matches!(
                        &c.edit,
                        ExtensionEdit::AddServer { .. }
                            | ExtensionEdit::RemoveServer { .. }
                            | ExtensionEdit::SetEnabled {
                                extension: ExtensionKind::McpServer,
                                ..
                            }
                    )
                });
                let mut failures = Vec::new();
                let mut destination_failed = false;
                for (index, change) in changes.into_iter().enumerate() {
                    if let Some(proposal) = &proposal {
                        let check = engine.clone();
                        let id = proposal.session_id.clone();
                        let current =
                            tokio::task::spawn_blocking(move || check.read_session_control(&id))
                                .await
                                .map_err(|_| "Could not check the proposal.")?
                                .map_err(|_| "The Session is unavailable.")?
                                .extension_proposal;
                        if current.as_ref() != Some(proposal) {
                            return Err(format!(
                                "The proposal changed after {index} of {count} attempts. Check the local configuration before continuing."
                            ));
                        }
                    }
                    if let Some(report) = report.as_deref_mut() {
                        let result = report.pending(&change.id)?;
                        let outcome = engine.apply_extension(change).await;
                        destination_failed |= outcome.is_err();
                        *result = Some(outcome);
                    } else if let Err(error) = engine.apply_extension(change).await {
                        let target = targets.get(index).map_or("Configuration", String::as_str);
                        failures.push(format!("{target} · {error}"));
                        if !independent {
                            break;
                        }
                    }
                }
                // Retrying one destination must not resolve the entire proposal
                // while another destination still needs attention.
                if report.is_some_and(|r| !r.complete()) {
                    return if destination_failed {
                        Err("Check the results for each destination before retrying.".into())
                    } else {
                        Ok(
                            "Added to this destination. Review the remaining destinations below."
                                .into(),
                        )
                    };
                }
                if !failures.is_empty() {
                    return Err(format!(
                        "{}\nOther changes may already have taken effect. Check the current configuration before retrying.",
                        failures.join("\n")
                    ));
                }
                if let Some(proposal) = proposal {
                    resolve(engine, proposal, true).await?;
                }
                if count == 0 {
                    return Ok("Request closed. The configuration was already in place.".into());
                }
                Ok("Configuration updated. Running Sessions may keep their current access.".into())
            }
            Self::Decline(proposal) => {
                resolve(engine, proposal, false).await?;
                Ok("Proposal declined. No configuration changed.".into())
            }
            Self::Plugin(request) => {
                engine.plugin_marketplace(request).await.map_err(|e| format!("{e} The command may have made changes. Open the catalog again before retrying."))?;
                Ok("The harness finished. Open its catalog again to check the result.".into())
            }
            Self::Folder(path) => {
                let _ = tokio::task::spawn_blocking(move || engine.add_skill_folder(&path))
                    .await
                    .map_err(|_| "Could not link the Skill.")??;
                Ok("Skill linked in the ByteBite library. Choose access in Installed.".into())
            }
            Self::Download {
                repository,
                commit,
                path,
            } => {
                let (name, files) = sources::download(&repository, &commit, &path).await?;
                let _ = tokio::task::spawn_blocking(move || engine.add_skill_files(&name, &files))
                    .await
                    .map_err(|_| "Could not save the Skill.")??;
                Ok("Skill saved in the ByteBite library. Choose access in Installed.".into())
            }
            Self::SignIn { request, revision } => {
                engine.sign_in_to_server(request, revision).await?;
                Ok("The sign-in command finished. Check the account in your harness.".into())
            }
        }
    }
}

async fn resolve(
    engine: LocalWorkspace,
    proposal: ExtensionProposal,
    accepted: bool,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        engine.resolve_extension_proposal(&proposal.session_id, &proposal.id, accepted)
    })
    .await
    .map_err(|_| "Could not close the proposal.")?
}

pub fn accepts_servers(file: &ExtensionFile) -> bool {
    matches!(
        file.writer,
        Some(
            ExtensionWriter::Codex
                | ExtensionWriter::Servers
                | ExtensionWriter::ProjectServers
                | ExtensionWriter::UserServers
        )
    )
}

pub(super) fn change(file: &ExtensionFile, edit: ExtensionEdit) -> ExtensionChange {
    ExtensionChange {
        id: file.id.clone(),
        revision: file.revision.clone(),
        edit,
        proposal: None,
    }
}

impl Extensions {
    pub(super) fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = self.review.take() else {
            return;
        };
        self.run(review, false, window, cx);
    }

    /// A switch is the whole decision, so it needs no dialog and no notice.
    pub(super) fn apply(&mut self, review: Review, window: &mut Window, cx: &mut Context<Self>) {
        self.run(review, true, window, cx);
    }

    fn run(&mut self, review: Review, direct: bool, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        if self.writing || !self.visible || self.waiting.is_some() {
            return;
        }
        let operation = review.operation.clone();
        if let Some(proposal) = operation.proposal()
            && self.proposal.as_ref() != Some(proposal)
        {
            self.error = Some("This request has changed. Review the new proposal.".into());
            cx.notify();
            return;
        }
        let adds_skill = matches!(operation, Operation::Folder(_) | Operation::Download { .. });
        let engine = self.engine.clone();
        if matches!(operation, Operation::SignIn { .. }) {
            self.request(
                "Waiting for sign-in…",
                operation.run(engine, Vec::new(), None),
                |view, message| {
                    view.notice = Some(message);
                },
                window,
                cx,
            );
            return;
        }

        // A confirmed write must outlive the view. Do not abort a CLI change
        // halfway through, and do not resubmit after an uncertain response.
        self.writing = true;
        self.applying = (!direct).then_some(review);
        self.marketplace = false;
        self.adding = false;
        self.notice = None;
        self.error = None;
        let generation = self.generation;
        let mut report = match self.results.take() {
            Some(Results::Servers(report)) => Some(report),
            _ => self.setup.take().map(|setup| {
                Box::new(setup::Report::new(&self.inventory, setup, |file| {
                    self.target(file)
                }))
            }),
        };
        let targets = match &operation {
            Operation::Edit(changes, _) if report.is_none() => changes
                .iter()
                .map(|change| {
                    self.inventory
                        .files
                        .iter()
                        .find(|f| f.id == change.id)
                        .map_or_else(|| "Configuration".into(), |file| self.target(file))
                })
                .collect(),
            _ => Vec::new(),
        };
        let task = tokio::spawn(async move {
            let result = operation.run(engine, targets, report.as_deref_mut()).await;
            (result, report)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (result, report) = task.await.unwrap_or_else(|_| {
                (
                    Err("The result is unknown. Check local settings before retrying.".to_owned()),
                    None,
                )
            });
            let _ = this.update_in(cx, |view, window, cx| {
                view.writing = false;
                view.applying = None;
                if !view.visible {
                    view.missed = result.err();
                    return;
                }
                let same_page = generation == view.generation;
                view.refresh(window, cx);
                // The report belongs to the page it started on. The outcome
                // does not: nothing else tells whether the write worked.
                if same_page {
                    view.results = report.map(Results::Servers);
                }
                if adds_skill && result.is_ok() {
                    view.tab = Tab::Installed;
                    view.collection = None;
                    view.detail = None;
                    view.page = 0;
                }
                match result {
                    Ok(message) => view.notice = (!direct).then_some(message),
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn prepare(&mut self, review: Review, cx: &mut Context<Self>) {
        if self.writing || self.waiting.is_some() {
            return;
        }
        self.notice = None;
        self.error = None;
        self.review = Some(review);
        cx.notify();
    }

    pub(super) fn setup_server(
        &mut self,
        name: String,
        url: String,
        proposal: Option<ExtensionProposal>,
        cx: &mut Context<Self>,
    ) {
        if name.len() > 40
            || name.contains("--bb-")
            || !url.is_ascii()
            || !valid_server(&name, &url)
        {
            self.error = Some("Enter an ID of 1–40 letters, digits, underscores or hyphens and an HTTPS address without credentials, query parameters or fragments.".into());
            cx.notify();
            return;
        }
        let mut selected = BTreeSet::new();
        if let Some(ExtensionProposal {
            change: ProposedChange::AddServer { instances, .. },
            ..
        }) = proposal.as_ref()
        {
            let key = endpoint(&url);
            let mut found = false;
            for file in &self.inventory.files {
                if file.project_id.is_none()
                    && accepts_servers(file)
                    && file.instances.iter().any(|p| instances.contains(p))
                {
                    found = true;
                    if !file.entries.iter().any(|entry| entry.endpoint == key) {
                        selected.insert(file.id.clone());
                    }
                }
            }
            if found && selected.is_empty() {
                self.prepare(
                    Review {
                        title: format!("{name} is already added. Close the request?"),
                        note: url,
                        operation: Operation::Edit(Vec::new(), proposal),
                    },
                    cx,
                );
                return;
            }
        }
        let mut setup = Setup {
            name,
            url,
            proposal,
            project: None,
            selected,
        };
        if setup.proposal.is_none() {
            setup.selected = self.free(&setup);
        }
        self.setup = Some(setup);
        self.error = None;
        self.notice = None;
        cx.notify();
    }

    pub(super) fn review_setup(&mut self, cx: &mut Context<Self>) {
        let Some(setup) = self.setup.as_ref() else {
            return;
        };
        let files = self
            .inventory
            .files
            .iter()
            .filter(|file| setup.selected.contains(&file.id) && accepts_servers(file));
        if let Some(review) = setup.review(files) {
            self.prepare(review, cx);
        }
    }

    pub(super) fn review_proposal(&mut self, cx: &mut Context<Self>) {
        let Some(proposal) = self.proposal.clone() else {
            return;
        };
        match &proposal.change {
            ProposedChange::AddServer { name, url, .. } => {
                self.setup_server(name.clone(), url.clone(), Some(proposal), cx);
            }
            ProposedChange::ChangeServer {
                name,
                action,
                entries,
            } => {
                let mut changes = Vec::new();
                for requested in entries {
                    let Some(file) = self.inventory.files.iter().find(|file| {
                        file.id == requested.file
                            && file.project_id.is_none()
                            && accepts_servers(file)
                    }) else {
                        self.error = Some("The requested profile is unavailable. Refresh and review the proposal.".into());
                        cx.notify();
                        return;
                    };
                    let Some(entry) = file.entries.iter().find(|entry| {
                        entry.kind == ExtensionKind::McpServer && entry.name == requested.name
                    }) else {
                        if *action == ServerAction::Remove {
                            continue;
                        }
                        self.error = Some("The requested server is no longer configured.".into());
                        cx.notify();
                        return;
                    };
                    let edit = match action {
                        ServerAction::Remove => ExtensionEdit::RemoveServer {
                            name: entry.name.clone(),
                        },
                        ServerAction::TurnOff | ServerAction::TurnOn => {
                            let enabled = *action == ServerAction::TurnOn;
                            if entry.enabled == Some(enabled) {
                                continue;
                            }
                            if entry.enabled.is_none() {
                                self.error =
                                    Some("The harness no longer supports this change.".into());
                                cx.notify();
                                return;
                            }
                            ExtensionEdit::SetEnabled {
                                name: entry.name.clone(),
                                extension: ExtensionKind::McpServer,
                                enabled,
                            }
                        }
                    };
                    changes.push(change(file, edit));
                }
                let verb = match action {
                    ServerAction::Remove => "Remove",
                    ServerAction::TurnOff => "Turn off",
                    ServerAction::TurnOn => "Turn on",
                };
                self.prepare(
                    Review {
                        title: if changes.is_empty() {
                            "Already configured. Close this request?".into()
                        } else {
                            format!("{verb} {name}?")
                        },
                        note: proposal.reason.clone().unwrap_or_default(),
                        operation: Operation::Edit(changes, Some(proposal)),
                    },
                    cx,
                );
            }
        }
    }
}
