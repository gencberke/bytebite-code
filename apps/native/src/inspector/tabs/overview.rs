use super::*;
use bytebite_code_contracts::{HistoryWindow, SubagentOrigin};

#[derive(Default)]
pub(super) struct Overview {
    pub agents: String,
    pub additions: u64,
    pub deletions: u64,
}

/// The task and subagent sections share a single bounded read. One provider
/// task can be the carrier of a child and must not be offered as a second job.
#[derive(Default)]
pub struct AgentSummary {
    pub label: String,
    pub active: bool,
    pub items: std::collections::HashSet<String>,
}

async fn agents(engine: LocalWorkspace, id: String, all: bool) -> Result<AgentSummary, String> {
    // Own pagination in the panel task. Closing it can leave at most the
    // current page on the blocking pool, never a scan of the remaining pages.
    let page = |window| {
        let engine = engine.clone();
        let id = id.clone();
        worker(move || {
            engine
                .read_session_subagent_list(&id, window)
                .map_err(|e| e.message)
        })
    };
    let mut items = page(HistoryWindow::Latest).await?;
    let mut seen = std::collections::HashSet::new();
    let mut summary = AgentSummary::default();
    let (mut active, mut done) = (0, 0);
    loop {
        for item in items.entries.into_iter().rev() {
            let Some(child) = item.subagent else { continue };
            if all {
                summary.items.insert(item.id);
            }
            if child.origin == Some(SubagentOrigin::Delegated)
                && let Some(session) = child.child_session_id
                && !seen.insert(session)
            {
                continue;
            }
            if child.state.is_terminal() {
                done += 1
            } else {
                active += 1
            }
        }
        // The engine bounds the priority list to 500 children. An older page
        // can still contain a running child that blocks a CLI handoff.
        if !all || !items.has_older {
            break;
        }
        let cursor = items.before_cursor.ok_or("Subagents unavailable")?;
        items = page(HistoryWindow::Before { cursor }).await?;
    }
    let counts = match (active, done) {
        (0, 0) => return Ok(summary),
        (0, done) => format!("{done} done"),
        (active, 0) => format!("{active} active"),
        _ => format!("{active} active · {done} done"),
    };
    summary.label = if items.has_older {
        format!("Recent: {counts}")
    } else {
        counts
    };
    summary.active = active > 0;
    Ok(summary)
}

impl Inspector {
    pub async fn agent_summary(
        engine: LocalWorkspace,
        session: String,
    ) -> Result<AgentSummary, String> {
        agents(engine, session, true).await
    }

    pub async fn workspace_summary(
        engine: LocalWorkspace,
        id: String,
        workspace: String,
    ) -> Result<String, String> {
        let deadline = Instant::now() + LocalWorkspace::WORKSPACE_CHANGES_LIMIT;
        let page = changes::load(engine, id, workspace, deadline, changes::Read::Summary).await?;
        Ok(if page.subtitle.is_empty() {
            page.title
        } else {
            format!("{}   {}", page.title, page.subtitle)
        })
    }

    pub fn changes_summary(&self, session: &SessionSummary) -> Option<&str> {
        let current = self.session.as_ref()?;
        if !self.visible
            || current.id != session.id
            || current.workspace != session.workspace
            || !matches!(self.tabs.deck.current, Key::Tool(Tab::Changes | Tab::New))
        {
            return None;
        }
        Some(self.overview_label())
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

    pub(in crate::inspector) fn read_overview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = &self.session else { return };
        let id = session.id.clone();
        let workspace = session.workspace.clone();
        let engine = self.engine.clone();
        let deadline = Instant::now() + LocalWorkspace::WORKSPACE_CHANGES_LIMIT;
        self.tabs.overview = Default::default();
        self.run(
            window,
            cx,
            async move {
                // The launcher needs names and counts only. Never retain patch bodies or
                // expand the user's parked folder tree just to seed its search field.
                let counts = changes::load(
                    engine.clone(),
                    id.clone(),
                    workspace,
                    deadline,
                    changes::Read::Summary,
                );
                let files = files::root(engine.clone(), id.clone(), Default::default());
                let (counts, files, children) = tokio::join!(counts, files, async move {
                    agents(engine, id, false).await.map(|summary| summary.label)
                });
                Ok((counts, files, children))
            },
            |this, (counts, files, children)| {
                if let Ok(root) = files {
                    let names = files::TreeAnchor::capture(&root).files;
                    if this.tabs.deck.binding.is_some() && this.tabs.deck.binding != root.binding {
                        this.tabs.deck.forget_files();
                    }
                    this.tabs.deck.binding = root.binding;
                    let paths = &mut this.tabs.deck.tree.files;
                    paths.retain(|path| path.contains('/'));
                    paths.extend(names);
                }
                let changes = counts.unwrap_or_else(|_| Page::new("Changes unavailable"));
                this.remember_page(&changes);
                let overview = &mut this.tabs.overview;
                overview.agents = children.unwrap_or_default();
                if !changes.subtitle.is_empty() {
                    for row in changes.rows {
                        if let Style::Change {
                            additions,
                            deletions,
                        } = row.style
                        {
                            overview.additions += u64::from(additions);
                            overview.deletions += u64::from(deletions);
                        }
                    }
                }
            },
        );
    }
}
