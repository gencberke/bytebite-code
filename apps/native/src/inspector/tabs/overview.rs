use super::super::session::agents::{self, AgentSummary};
use super::*;

#[derive(Default)]
pub(super) struct Overview {
    pub agents: String,
    changes: AgentChanges,
    reading: Option<Task<()>>,
    pending: bool,
    counted: Option<Instant>,
    pub additions: u64,
    pub deletions: u64,
}

/// What Session details shows of a workspace's changes.
#[derive(Clone, Default)]
pub struct ChangeSummary {
    pub label: String,
    pub changed: bool,
    pub lines: Option<(u64, u64)>,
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
        let page = changes::load(engine, id, workspace, deadline, changes::Read::Summary).await?;
        Ok(ChangeSummary {
            changed: page.changes.count() > 0 || page.changes.truncated,
            lines: page.changes.totals(),
            label: page.title,
        })
    }

    pub fn changes_summary(&self, session: &SessionSummary) -> Option<ChangeSummary> {
        let current = self.session.as_ref()?;
        if !self.visible
            || current.id != session.id
            || current.workspace != session.workspace
            || !matches!(self.tabs.deck.current, Key::Tool(Tab::Changes | Tab::New))
        {
            return None;
        }
        let deck = &self.tabs.deck;
        let known = deck.changed.filter(|_| self.error.is_none());
        Some(ChangeSummary {
            // A refresh keeps the counts it replaces.
            label: match (&deck.summary, known) {
                (Some(summary), Some(_)) => summary.clone(),
                _ => self.overview_label().to_owned(),
            },
            changed: known.is_some_and(|(count, cut)| count > 0 || cut),
            lines: deck.lines,
        })
    }

    pub(super) fn overview_label(&self) -> &str {
        if self.loading {
            "Loading changes…"
        } else if self.error.is_some() {
            "Changes unavailable"
        } else {
            self.tabs
                .deck
                .summary
                .as_deref()
                .unwrap_or("Changes unavailable")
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
        let last = std::mem::take(&mut self.tabs.overview);
        // Returning to the window keeps a recent Git answer, as Changes does.
        let keep = focus
            && last
                .counted
                .is_some_and(|at| at.elapsed() < Self::CHANGES_FRESH_FOR);
        if keep {
            self.tabs.overview.counted = last.counted;
            self.tabs.overview.additions = last.additions;
            self.tabs.overview.deletions = last.deletions;
        }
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
                    let read = changes::Read::Summary;
                    Some(changes::load(git, session, workspace, deadline, read).await)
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
                let Some(counts) = counts else {
                    // The folder was replaced, so its kept counts are gone too.
                    this.tabs.refresh |= this.tabs.deck.summary.is_none();
                    return;
                };
                this.tabs.overview.counted = counts.is_ok().then(Instant::now);
                let changes = counts.unwrap_or_else(|_| Page::new("Changes unavailable"));
                this.remember_page(&changes);
                let overview = &mut this.tabs.overview;
                if let Some((additions, deletions)) = changes.changes.totals() {
                    (overview.additions, overview.deletions) = (additions, deletions);
                }
            },
        );
    }
}
