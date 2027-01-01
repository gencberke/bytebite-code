use super::super::session::agents::{self, AgentSummary};
use super::*;

#[derive(Default)]
pub(super) struct Overview {
    pub agents: String,
    changes: AgentChanges,
    reading: Option<Task<()>>,
    pending: bool,
}

/// What Session details shows of a workspace's changes.
#[derive(Clone, Default)]
pub struct ChangeSummary {
    pub label: String,
    pub changed: bool,
    pub lines: Option<(u64, u64)>,
}

impl ChangeSummary {
    fn of(listing: &changes::Listing) -> Self {
        Self {
            label: listing.label(),
            changed: !listing.files.is_empty() || listing.truncated,
            lines: listing.totals(),
        }
    }
}

impl Inspector {
    pub async fn agent_summary(
        engine: LocalWorkspace,
        session: String,
    ) -> Result<AgentSummary, String> {
        agents::read(engine, session, |_, _| {}).await
    }

    pub async fn workspace_summary(
        engine: LocalWorkspace,
        id: String,
        workspace: String,
    ) -> Result<ChangeSummary, String> {
        let deadline = Instant::now() + LocalWorkspace::WORKSPACE_CHANGES_LIMIT;
        let listing = changes::load(engine, id, workspace, deadline).await?;
        Ok(ChangeSummary::of(&listing))
    }

    pub fn changes_summary(&self, session: &SessionSummary) -> Option<ChangeSummary> {
        let current = self.session.as_ref()?;
        if !self.visible
            || current.id != session.id
            || current.workspace != session.workspace
            || !matches!(self.tabs.deck.current, Key::Tool(Tab::Files | Tab::New))
        {
            return None;
        }
        // A refresh keeps the counts it replaces.
        if let Some(listing) = self.listing().filter(|_| self.changes_error.is_none()) {
            return Some(ChangeSummary::of(listing));
        }
        Some(ChangeSummary {
            label: self.overview_label(),
            ..Default::default()
        })
    }

    pub(super) fn overview_label(&self) -> String {
        match self.listing() {
            Some(listing) if self.changes_error.is_none() => listing.label(),
            _ if self.changes_error.is_some() => "Changes unavailable".into(),
            _ => "Loading changes…".into(),
        }
    }

    pub(in crate::inspector) fn update_overview_agents(
        &mut self,
        events: &[bytebite_code_contracts::EngineEvent],
        cx: &mut Context<Self>,
    ) {
        if let Some(parent) = &self.session
            && self.tabs.overview.changes.changed(&parent.id, events)
        {
            self.read_overview_agents(cx);
        }
    }

    // Changes to the child count never require another Git or directory read.
    fn read_overview_agents(&mut self, cx: &mut Context<Self>) {
        let Some(session) = &self.session else { return };
        let overview = &mut self.tabs.overview;
        if overview.reading.is_some() {
            overview.pending = true;
            return;
        }
        let id = session.id.clone();
        let engine = self.engine.clone();
        overview.reading = Some(cx.spawn(async move |this, cx| {
            let summary = tokio::time::timeout(
                std::time::Duration::from_secs(5),
                Inspector::agent_summary(engine, id),
            )
            .await;
            let _ = this.update(cx, |this, cx| {
                let overview = &mut this.tabs.overview;
                overview.reading = None;
                if std::mem::take(&mut overview.pending) {
                    this.read_overview_agents(cx);
                    return;
                }
                if let Ok(Ok(summary)) = summary {
                    overview.agents = summary.label;
                    overview.changes = summary.changes;
                } else {
                    overview.agents = "Subagents unavailable".into();
                }
                cx.notify();
            });
        }));
    }

    pub(in crate::inspector) fn read_overview(
        &mut self,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = &self.session else { return };
        let id = session.id.clone();
        let workspace = session.workspace.clone();
        let engine = self.engine.clone();
        let deadline = Instant::now() + LocalWorkspace::WORKSPACE_CHANGES_LIMIT;
        self.tabs.overview = Default::default();
        // Returning to the window keeps a recent Git answer, as Files does.
        let keep = focus
            && self.changes_error.is_none()
            && self.listing().is_some_and(changes::Listing::recent);
        self.read_overview_agents(cx);
        self.run(
            window,
            cx,
            async move {
                // The launcher needs names and counts only. Never retain patch bodies or
                // expand the user's parked folder tree just to seed its search field.
                let git = engine.clone();
                let session = id.clone();
                let counts = async move {
                    if keep {
                        return None;
                    }
                    Some(changes::load(git, session, workspace, deadline).await)
                };
                let files = files::root(engine.clone(), id.clone(), Default::default());
                Ok(tokio::join!(counts, files))
            },
            |this, (counts, files)| {
                if let Ok(root) = files {
                    let names = files::TreeAnchor::capture(&root).files;
                    if this.tabs.deck.binding.is_some() && this.tabs.deck.binding != root.binding {
                        this.tabs.deck.forget_files();
                    }
                    this.tabs.deck.binding = root.binding;
                    let paths = &mut this.tabs.deck.tree.files;
                    paths.retain(|(path, _)| path.contains('/'));
                    paths.extend(names);
                }
                match counts {
                    Some(counts) => this.install_listing(counts),
                    // The folder was replaced, so its kept counts are gone too.
                    None => this.tabs.refresh |= this.listing().is_none(),
                }
            },
        );
    }
}
