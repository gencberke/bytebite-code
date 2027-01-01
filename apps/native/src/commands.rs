//! The composer owns its text, caret and selected Skills. This menu emits
//! compare-before-replace edits, never a Turn or a draft write.
mod edit;
mod options;
mod render;
#[cfg(test)]
mod tests;

use crate::{connection::Model, theme::Palette};
use bytebite_code_contracts::{
    CommandCatalog, CommandCatalogState, ProviderCommand, SessionSummary, SkillSelection,
};
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use gpui::{Context, EventEmitter, Pixels, ScrollStrategy, Size, Task, Window, prelude::*};
use gpui_component::VirtualListScrollHandle;
use std::{rc::Rc, sync::Arc};

use edit::Token;
pub use edit::{split_session_references, with_session_reference};
pub(crate) use options::Files;

pub enum CommandsEvent {
    Replace {
        expected: String,
        range: std::ops::Range<usize>,
        text: String,
        cursor_byte: usize,
        skill: Option<SkillSelection>,
    },
    Close,
    Manage {
        instance: String,
        workspace: String,
        query: String,
        no_match: bool,
    },
}

impl EventEmitter<CommandsEvent> for Commands {}

#[derive(Default, PartialEq, Eq)]
struct Target {
    epoch: String,
    session: Option<String>,
    workspace: String,
    instance: String,
    provider: String,
    profile_revision: Option<String>,
    removed: bool,
}

impl Target {
    fn read(model: &Model, session: Option<&SessionSummary>) -> Self {
        let snapshot = &model.snapshot;
        let (workspace, instance, provider) = match (session, &snapshot.draft) {
            (Some(s), _) => (
                s.workspace.as_str(),
                s.provider_instance.as_str(),
                s.provider.as_str(),
            ),
            (None, Some(d)) => (
                d.launch_workspace.as_deref().unwrap_or(&d.workspace),
                d.provider_instance.as_str(),
                d.provider.as_str(),
            ),
            _ => ("", "", ""),
        };
        Self {
            epoch: snapshot.epoch.clone(),
            session: session.map(|s| s.id.clone()),
            workspace: workspace.into(),
            instance: instance.into(),
            provider: if provider == "Claude" {
                "Claude Code"
            } else {
                provider
            }
            .into(),
            profile_revision: snapshot
                .provider_profiles
                .iter()
                .find(|p| p.provider_instance == instance)
                .map(|p| p.revision.clone()),
            removed: snapshot
                .removed_providers
                .iter()
                .any(|p| p.provider_instance == instance),
        }
    }

    fn changed_profile(&self, next: &Self) -> bool {
        self.epoch == next.epoch
            && self.instance == next.instance
            && self.workspace == next.workspace
            && self.profile_revision != next.profile_revision
    }

    fn catalog<'a>(&self, model: &'a Model) -> Option<&'a CommandCatalog> {
        if self.removed {
            return None;
        }
        model
            .snapshot
            .command_catalogs
            .iter()
            .find(|c| c.provider_instance == self.instance && c.workspace == self.workspace)
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Choice {
    Entry(ProviderCommand),
    File { path: String, folder: bool },
    Retry,
}

impl Choice {
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Entry(a), Self::Entry(b)) => {
                a.name == b.name
                    && a.kind == b.kind
                    && a.source == b.source
                    && a.plugin == b.plugin
                    && a.skill_path == b.skill_path
                    && a.user_invocation_only == b.user_invocation_only
            }
            _ => self == other,
        }
    }
}

#[derive(Default)]
struct Choices {
    items: Vec<Choice>,
    active: Option<usize>,
    lost: bool,
}

impl Choices {
    fn replace(&mut self, items: Vec<Choice>, preserve: bool) {
        let old = self.active.and_then(|i| self.items.get(i));
        let active = if preserve && (old.is_some() || self.lost) {
            old.and_then(|item| items.iter().position(|new| new.same(item)))
        } else {
            items
                .first()
                .filter(|item| !matches!(item, Choice::Retry))
                .map(|_| 0)
        };
        self.lost = preserve && active.is_none() && (old.is_some() || self.lost);
        self.items = items;
        self.active = active;
    }

    fn step(&mut self, down: bool) {
        let count = self.items.len();
        if count == 0 {
            return;
        }
        self.active = Some(match (self.active, down) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(index), true) => (index + 1) % count,
            (Some(index), false) => (index + count - 1) % count,
        });
        self.lost = false;
    }
}

pub struct Commands {
    engine: LocalWorkspace,
    palette: Palette,
    target: Target,
    expected: String,
    token: Option<Token>,
    dismissed: Option<Token>,
    choices: Choices,
    /// The choices under their headings, and the height of each line.
    lines: Vec<render::Line>,
    sizes: Rc<Vec<Size<Pixels>>>,
    manage_focus: bool,
    scroll: VirtualListScrollHandle,
    status: Option<String>,
    catalog: Option<CommandCatalog>,
    previous_profile: Option<CommandCatalog>,
    read_error: Option<String>,
    files: Option<Arc<Files>>,
    read: Option<Task<()>>,
    filter: Option<Task<()>>,
    filtering: bool,
    generation: u64,
    revision: u64,
}

impl Commands {
    pub fn new(engine: LocalWorkspace, _window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {
            engine,
            palette: Palette::new(false, false),
            target: Target::default(),
            expected: String::new(),
            token: None,
            dismissed: None,
            choices: Choices::default(),
            lines: vec![],
            sizes: Default::default(),
            manage_focus: false,
            scroll: VirtualListScrollHandle::new(),
            status: None,
            catalog: None,
            previous_profile: None,
            read_error: None,
            files: None,
            read: None,
            filter: None,
            filtering: false,
            generation: 0,
            revision: 0,
        }
    }

    #[cfg(feature = "driver")]
    pub fn driver_selected_suggestion(&self) -> Option<&str> {
        if self.filtering {
            return None;
        }
        match self.choices.items.get(self.choices.active?)? {
            Choice::Entry(entry) => Some(&entry.name),
            Choice::File { path, .. } => Some(path),
            Choice::Retry => None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.token.as_ref().is_some_and(|token| {
            token.files
                || token.start == 0
                || self.choices.lost
                || self
                    .choices
                    .items
                    .iter()
                    .any(|item| matches!(item, Choice::Entry(_)))
        })
    }

    /// A file menu that has nothing to choose leaves Enter to the draft.
    pub fn takes_enter(&self) -> bool {
        let files = self.token.as_ref().is_some_and(|token| token.files);
        self.is_open() && !(files && !self.filtering && self.choices.active.is_none())
    }

    fn reset(&mut self) {
        self.generation += 1;
        self.revision += 1;
        self.read = None;
        self.filter = None;
        self.filtering = false;
        self.expected.clear();
        self.token = None;
        self.choices = Choices::default();
        self.lay_out();
        self.status = None;
        self.catalog = None;
        self.previous_profile = None;
        self.read_error = None;
        self.files = None;
        self.manage_focus = false;
        self.scroll = VirtualListScrollHandle::new();
    }

    pub fn hide(&mut self, cx: &mut Context<Self>) {
        self.dismissed = None;
        if self.token.is_some() {
            self.reset();
            cx.notify();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sync(
        &mut self,
        source: &gpui::Entity<Model>,
        session: Option<&str>,
        text: &str,
        cursor_byte: usize,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let appearance = self.palette.panel != palette.panel
            || self.palette.foreground != palette.foreground
            || self.palette.selected != palette.selected
            || self.palette.ui_size != palette.ui_size
            || self.palette.code_size != palette.code_size
            || self.palette.accent != palette.accent;
        self.palette = palette;
        if appearance {
            self.lay_out();
        }
        let (body, _) = split_session_references(text);
        let Some(token) = Token::at(body, cursor_byte) else {
            self.hide(cx);
            return;
        };
        let model = source.read(cx);
        let target = Target::read(model, session.and_then(|id| model.session(id)));
        if !token.files && (target.instance.is_empty() || target.workspace.is_empty()) {
            self.hide(cx);
            return;
        }
        let switched = self.target != target;
        if !switched && self.dismissed.as_ref().is_some_and(|d| token.extends(d)) {
            return;
        }
        self.dismissed = None;
        let opening = switched
            || self
                .token
                .as_ref()
                .is_none_or(|old| old.files != token.files);
        let edited = opening || self.expected != text || self.token.as_ref() != Some(&token);
        if opening {
            // The profile update and the engine's catalog eviction can arrive
            // in different events. Never relabel the open menu's old rows.
            let previous = if self.target.changed_profile(&target) {
                self.catalog.take().or_else(|| self.previous_profile.take())
            } else {
                None
            };
            self.reset();
            self.previous_profile = previous;
            self.target = target;
        }
        if edited {
            self.revision += 1;
            self.manage_focus = false;
            self.expected = text.into();
            self.token = Some(token.clone());
        }
        if token.files {
            if opening {
                self.read_files(window, cx);
            } else if edited && self.files.is_some() {
                self.match_files(window, cx);
            } else if appearance {
                cx.notify();
            }
            return;
        }
        let current = self.target.catalog(model);
        if self.previous_profile.as_ref() != current {
            self.previous_profile = None;
        }
        let current = current.filter(|_| self.previous_profile.is_none());
        let removed = self.catalog.is_some() && current.is_none();
        let changed = self.catalog.as_ref() != current;
        if changed {
            self.catalog = current.cloned();
            self.read_error = None;
        }
        if opening || removed {
            if self.target.removed {
                self.read_error = Some("This provider was removed.".into());
            } else {
                self.read_catalog(false, window, cx);
            }
        }
        if edited || changed {
            self.match_slash(!edited);
            cx.notify();
        } else if appearance {
            cx.notify();
        }
    }

    fn match_slash(&mut self, preserve: bool) {
        let Some(token) = &self.token else {
            return;
        };
        let mut items = vec![];
        let mut retry = false;
        self.status = if let Some(catalog) = &self.catalog {
            if catalog.entries.is_empty() {
                let (message, available) = options::status(catalog, &self.target.provider);
                retry = available;
                Some(message)
            } else {
                items = options::slash(catalog, &token.query, token.start == 0);
                items
                    .is_empty()
                    .then(|| "No command or Skill matches.".into())
            }
        } else {
            Some("Loading commands…".into())
        };
        if let Some(error) = &self.read_error
            && self.catalog.as_ref().is_none_or(|c| c.entries.is_empty())
        {
            self.status = Some(error.clone());
            retry = !self.target.removed;
        }
        if retry {
            items.push(Choice::Retry);
        }
        self.install(items, preserve);
    }

    fn install(&mut self, items: Vec<Choice>, preserve: bool) {
        self.revision += 1;
        self.choices.replace(items, preserve);
        self.lay_out();
        self.reveal(self.choices.active.unwrap_or(0));
    }

    fn reveal(&self, choice: usize) {
        let line = match choice {
            0 => 0,
            _ => render::line_of(&self.lines, choice),
        };
        self.scroll.scroll_to_item(line, ScrollStrategy::Nearest);
    }

    fn read_catalog(&mut self, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let instance = self.target.instance.clone();
        let workspace = self.target.workspace.clone();
        let generation = self.generation;
        let task = tokio::task::spawn_blocking(move || {
            engine.read_command_catalog(instance, workspace, force)
        });
        self.read = Some(cx.spawn_in(window, async move |this, cx| {
            let result = task
                .await
                .map_err(|_| "Could not read commands.".to_owned())
                .and_then(|v| v);
            if let Err(error) = result {
                let _ = this.update_in(cx, |view, _, cx| {
                    if generation != view.generation {
                        return;
                    }
                    view.read_error = Some(error);
                    view.match_slash(true);
                    cx.notify();
                });
            }
        }));
    }

    fn read_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.files = None;
        self.filter = None;
        self.filtering = false;
        self.install(vec![], false);
        if self.target.workspace.is_empty() {
            self.status = Some("Choose a workspace to mention files.".into());
            cx.notify();
            return;
        }
        self.status = Some("Finding workspace files…".into());
        let generation = self.generation;
        let engine = self.engine.clone();
        let session = self.target.session.clone();
        let workspace = self.target.workspace.clone();
        self.read = Some(cx.spawn_in(window, async move |this, cx| {
            let files = match engine.read_workspace_mentions(session, workspace).await {
                Some(index) => tokio::task::spawn_blocking(move || Arc::new(Files::new(index)))
                    .await
                    .ok(),
                None => None,
            };
            let _ = this.update_in(cx, |view, window, cx| {
                if view.generation != generation {
                    return;
                }
                view.files = files;
                if view.files.is_some() {
                    view.match_files(window, cx);
                } else {
                    view.status = Some("Could not list workspace files.".into());
                    view.install(vec![Choice::Retry], false);
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn match_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(files), Some(token)) = (self.files.clone(), self.token.as_ref()) else {
            return;
        };
        let query = token.query.clone();
        self.filtering = true;
        // The rows of the previous query stay in sight until the new ones
        // replace them. Nothing can be chosen meanwhile.
        if matches!(self.choices.items.first(), None | Some(Choice::Retry)) {
            self.install(vec![], false);
            self.status = Some("Finding workspace files…".into());
            cx.notify();
        }
        let revision = self.revision;
        self.filter = Some(cx.spawn_in(window, async move |this, cx| {
            let partial = files.partial;
            let result = tokio::task::spawn_blocking(move || files.matches(&query)).await;
            let _ = this.update_in(cx, |view, _, cx| {
                if revision != view.revision {
                    return;
                }
                view.filtering = false;
                match result {
                    Ok(items) => {
                        view.status = if partial {
                            Some("Only part of the workspace was searched.".into())
                        } else if items.is_empty() {
                            Some("No matching files or folders.".into())
                        } else {
                            None
                        };
                        view.install(items, false);
                    }
                    Err(_) => {
                        view.status = Some("Could not list workspace files.".into());
                        view.install(vec![Choice::Retry], false);
                    }
                }
                cx.notify();
            });
        }));
    }

    fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.filtering {
            return;
        }
        let (Some(token), Some(item)) = (&self.token, self.choices.items.get(index)) else {
            return;
        };
        if matches!(item, Choice::Retry) {
            if token.files {
                self.read_files(window, cx);
            } else {
                self.read_error = None;
                self.status = Some("Loading commands…".into());
                self.install(vec![], false);
                self.read_catalog(true, window, cx);
                cx.notify();
            }
        } else if let Some(event) = token.replace(&self.expected, item, &self.target) {
            self.reset();
            cx.emit(event);
            cx.notify();
        }
    }

    fn manage(&mut self, cx: &mut Context<Self>) {
        let Some(token) = &self.token else {
            return;
        };
        if token.files {
            return;
        }
        let no_match = self
            .catalog
            .as_ref()
            .is_some_and(|c| c.state == CommandCatalogState::Ready && !c.refreshing)
            && self.choices.items.is_empty();
        let event = CommandsEvent::Manage {
            instance: self.target.instance.clone(),
            workspace: self.target.workspace.clone(),
            query: token.query.clone(),
            no_match,
        };
        self.reset();
        cx.emit(event);
        cx.notify();
    }

    pub fn key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.is_open() {
            return false;
        }
        let files = self.token.as_ref().is_some_and(|t| t.files);
        match key {
            "escape" | "Escape" | "esc" => {
                if self.manage_focus {
                    self.manage_focus = false;
                } else {
                    self.dismissed = self.token.take();
                    self.reset();
                    cx.emit(CommandsEvent::Close);
                }
            }
            "down" | "up" | "ArrowDown" | "ArrowUp" => {
                if self.manage_focus {
                    self.manage_focus = false;
                } else {
                    self.choices.step(matches!(key, "down" | "ArrowDown"));
                    if let Some(index) = self.choices.active {
                        self.reveal(index);
                    }
                }
            }
            "enter" | "return" | "Enter" | "tab" | "Tab" => {
                if self.filtering {
                    return true;
                } else if self.manage_focus {
                    self.manage(cx);
                } else if let Some(index) = self.choices.active {
                    self.choose(index, window, cx);
                } else if files {
                    return false;
                } else if matches!(key, "tab" | "Tab") {
                    self.manage_focus = true;
                }
                // Enter without a slash selection must not send the draft.
            }
            _ => return false,
        }
        cx.notify();
        true
    }
}
