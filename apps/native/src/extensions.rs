//! Local inventory is separate from public discovery and harness commands.
//! The engine is the only writer. Each confirmation binds the exact revisions
//! the user reviewed, even when the page closes while a change is running.
mod access;
mod catalog;
mod discovery;
mod filters;
mod library;
mod operations;
mod render;
mod setup;
use bytebite_code_desktop_platform::extension_sources as sources;

use crate::{connection::Model, theme::Palette};
use bytebite_code_contracts::{
    ExtensionChange, ExtensionEdit, ExtensionFile, ExtensionInventory, ExtensionKind,
    ExtensionProposal, ExtensionWriter, LocalExtension, MarketPlugin, MarketProfile,
    MarketplaceRequest, PluginAction, PluginChange, PluginMarket, Project, ProposedChange,
    ProviderProfile, RegistrySearch, ServerAction, ServerSignIn, SkillRepository,
};
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use gpui::{Context, Entity, EventEmitter, Task, Window, prelude::*};
use gpui_component::input::{InputEvent, InputState};
use std::collections::BTreeSet;

use access::Product;
use library::{CommandOpening, LibraryFilter};
use operations::{Operation, Review};

pub enum ExtensionsEvent {
    OpenSession(String),
    Ask(String),
}

impl EventEmitter<ExtensionsEvent> for Extensions {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Discover,
    Installed,
    Updates,
    Market,
    Add,
}

#[derive(Default, PartialEq)]
struct Scope {
    epoch: String,
    session: Option<String>,
    projects: Vec<Project>,
    profiles: Vec<ProviderProfile>,
    removed: Vec<String>,
}

enum Results {
    Servers(setup::Report),
    Registry(RegistrySearch),
    Skills(SkillRepository),
    Plugins(MarketProfile, Vec<MarketPlugin>),
}

#[derive(Clone)]
struct Setup {
    name: String,
    url: String,
    proposal: Option<ExtensionProposal>,
    selected: BTreeSet<String>,
}

pub struct Extensions {
    engine: LocalWorkspace,
    focus: gpui::FocusHandle,
    palette: Palette,
    scope: Scope,
    visible: bool,
    tab: Tab,
    panel_width: f32,
    collection: Option<catalog::Collection>,
    inventory: ExtensionInventory,
    products: Vec<Product>,
    search_files: Vec<library::SearchFile>,
    detail: Option<usize>,
    filter: LibraryFilter,
    opening: Option<CommandOpening>,
    installed_search: Entity<InputState>,
    installed_return_page: usize,
    page: usize,
    search: Entity<InputState>,
    source: Entity<InputState>,
    name: Entity<InputState>,
    selector: Entity<InputState>,
    _subscriptions: [gpui::Subscription; 2],
    proposal: Option<ExtensionProposal>,
    proposal_generation: u64,
    setup: Option<Setup>,
    review: Option<Review>,
    notice: Option<String>,
    error: Option<String>,
    results: Option<Results>,
    generation: u64,
    loading: bool,
    reading: Option<Task<()>>,
    lookup: Option<Task<()>>,
    waiting: Option<&'static str>,
    writing: bool,
}

impl Extensions {
    pub fn new(engine: LocalWorkspace, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut input =
            |label: &'static str| cx.new(|cx| InputState::new(window, cx).placeholder(label));
        let search = input("Search extensions");
        let installed_search = input("Search installed");
        let source = input("Server name, HTTPS address or owner/repository");
        let name = input("Server ID");
        let selector = input("Exact plugin or package ID");
        let subscriptions = [&search, &installed_search].map(|field| {
            cx.subscribe(field, |view, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    view.page = 0;
                    cx.notify();
                }
            })
        });
        Self {
            engine,
            focus: cx.focus_handle(),
            palette: Palette::new(false, false),
            scope: Scope::default(),
            visible: false,
            tab: Tab::Discover,
            panel_width: 0.,
            collection: None,
            inventory: ExtensionInventory::default(),
            products: Vec::new(),
            search_files: Vec::new(),
            detail: None,
            filter: LibraryFilter::default(),
            opening: None,
            installed_search,
            installed_return_page: 0,
            page: 0,
            search,
            source,
            name,
            selector,
            _subscriptions: subscriptions,
            proposal: None,
            proposal_generation: 0,
            setup: None,
            review: None,
            notice: None,
            error: None,
            results: None,
            generation: 0,
            loading: false,
            reading: None,
            lookup: None,
            waiting: None,
            writing: false,
        }
    }

    pub fn set_panel_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.panel_width != width {
            self.panel_width = width;
            cx.notify();
        }
    }

    pub fn sync(
        &mut self,
        model: &Entity<Model>,
        session: Option<&str>,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let appearance = self.palette.background != palette.background
            || self.palette.foreground != palette.foreground
            || self.palette.accent != palette.accent
            || self.palette.muted != palette.muted
            || self.palette.ui_size != palette.ui_size;
        self.palette = palette;
        let model = model.read(cx);
        let s = &model.snapshot;
        let session = session
            .and_then(|id| model.session(id))
            .map(|s| s.id.as_str());
        if self.visible
            && self.scope.session.as_deref() == session
            && self.scope.epoch == s.epoch
            && self.scope.projects == s.projects
            && self.scope.profiles == s.provider_profiles
            && self
                .scope
                .removed
                .iter()
                .eq(s.removed_providers.iter().map(|p| &p.provider_instance))
        {
            if appearance {
                cx.notify();
            }
            return;
        }
        self.visible = true;
        self.scope = Scope {
            epoch: s.epoch.clone(),
            session: session.map(str::to_owned),
            projects: s.projects.clone(),
            profiles: s.provider_profiles.clone(),
            removed: s
                .removed_providers
                .iter()
                .map(|p| p.provider_instance.clone())
                .collect(),
        };
        self.tab = Tab::Discover;
        self.filter = LibraryFilter::default();
        self.opening = None;
        self.proposal = None;
        self.notice = None;
        for field in [
            &self.source,
            &self.name,
            &self.search,
            &self.installed_search,
            &self.selector,
        ] {
            field.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.reload(window, cx);
    }

    pub fn show_commands(
        &mut self,
        instance: &str,
        workspace: &str,
        query: &str,
        no_match: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.collection = None;
        self.tab = Tab::Installed;
        let project = self
            .scope
            .projects
            .iter()
            .find(|p| p.root == workspace)
            .map(|p| p.id.clone())
            .unwrap_or_default();
        self.opening = Some(CommandOpening {
            project: project.clone(),
            harness: instance.to_owned(),
            missed: no_match.then(|| query.to_owned()),
        });
        self.filter = LibraryFilter {
            project: Some(project),
            harness: Some(instance.to_owned()),
            kind: None,
        };
        self.detail = None;
        self.page = 0;
        self.installed_search.update(cx, |input, cx| {
            input.set_value(query.to_string(), window, cx)
        });
        cx.notify();
    }

    pub fn proposal_changed(
        &mut self,
        session_id: &str,
        proposal: Option<&ExtensionProposal>,
        cx: &mut Context<Self>,
    ) {
        if !self.visible || self.scope.session.as_deref() != Some(session_id) {
            return;
        }
        self.proposal_generation += 1;
        if self.proposal.as_ref() != proposal {
            if self.setup.as_ref().is_some_and(|s| s.proposal.is_some()) {
                self.setup = None;
            }
            if self
                .review
                .as_ref()
                .is_some_and(|r| r.operation.proposal().is_some())
            {
                self.review = None;
            }
            self.proposal = proposal.cloned();
            cx.notify();
        }
    }

    #[cfg(feature = "driver")]
    pub fn driver_page(&self) -> &'static str {
        if self.loading {
            "loading"
        } else if self.writing {
            "writing"
        } else if self.review.is_some() {
            "review"
        } else if self.setup.is_some() {
            "setup"
        } else if matches!(self.results, Some(Results::Servers(_))) {
            "setup-results"
        } else if self.detail.is_some() {
            "detail"
        } else if self.collection.is_some() {
            "collection"
        } else {
            "browse"
        }
    }

    // The focused button disappears when the page changes. Keep the key path
    // attached to the window so the next Back or Escape still reaches it.
    fn change_page(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub fn can_leave(&self) -> bool {
        !self.writing && self.review.is_none() && self.setup.is_none() && self.waiting.is_none()
    }

    /// Keep the window page open while a decision is pending or a nested view owns Back.
    pub fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.can_leave() {
            return true;
        }
        if matches!(self.results, Some(Results::Servers(_))) {
            self.results = None;
            self.notice = None;
            self.error = None;
            self.page = 0;
        } else if self.detail.take().is_some() {
            self.page = std::mem::take(&mut self.installed_return_page);
            self.notice = None;
            if self.collection.is_some() {
                self.tab = Tab::Discover;
            }
        } else if self.collection.take().is_none() {
            return false;
        }
        self.change_page(window, cx);
        true
    }

    pub fn hide(&mut self, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        self.visible = false;
        self.reading = None;
        self.loading = false;
        self.clear_page();
        self.inventory = ExtensionInventory::default();
        self.products.clear();
        self.search_files.clear();
        self.proposal = None;
        cx.notify();
    }

    fn clear_page(&mut self) {
        self.collection = None;
        self.generation += 1;
        self.lookup = None;
        self.waiting = None;
        self.review = None;
        self.setup = None;
        self.results = None;
        self.detail = None;
        self.page = 0;
        self.installed_return_page = 0;
        self.error = None;
    }

    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_page();
        self.loading = true;
        self.inventory = ExtensionInventory::default();
        self.products.clear();
        self.search_files.clear();
        let engine = self.engine.clone();
        let session = self.scope.session.clone();
        let proposal_generation = self.proposal_generation;
        let work = tokio::task::spawn_blocking(move || {
            let proposal =
                session.and_then(|id| engine.read_session_control(&id).ok()?.extension_proposal);
            let inventory = engine.extension_inventory().map(|mut inventory| {
                // Native calls bypass serde. Preserve the wire privacy boundary.
                for file in &mut inventory.files {
                    for entry in &mut file.entries {
                        entry.address = None;
                    }
                }
                let products = access::group(&inventory);
                (inventory, products)
            });
            (proposal, inventory)
        });
        self.reading = Some(cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |view, _, cx| {
                if !view.visible {
                    return;
                }
                view.loading = false;
                match result {
                    Ok((proposal, inventory)) => {
                        if proposal_generation == view.proposal_generation {
                            view.proposal = proposal;
                        }
                        match inventory {
                            Ok((inventory, products)) => {
                                view.search_files = inventory
                                    .files
                                    .iter()
                                    .map(|file| {
                                        library::SearchFile::new(
                                            file,
                                            view.project_label(file),
                                            file.instances.iter().map(|id| view.profile(id)),
                                        )
                                    })
                                    .collect();
                                view.inventory = inventory;
                                view.products = products;
                            }
                            Err(error) => view.error = Some(error),
                        }
                    }
                    Err(_) => view.error = Some("Could not read local extensions.".into()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn project_label(&self, file: &ExtensionFile) -> &str {
        file.project_id
            .as_ref()
            .and_then(|id| self.scope.projects.iter().find(|p| &p.id == id))
            .map_or("Profile defaults", |p| p.name.as_str())
    }

    fn profile(&self, id: &str) -> String {
        if let Some(profile) = self
            .scope
            .profiles
            .iter()
            .find(|p| p.provider_instance == id)
        {
            return format!("{:?} · {}", profile.driver, profile.display_name);
        }
        match id {
            "claude" | "claude-code" => "Claude Code",
            "default" | "codex" => "Codex",
            "opencode" => "OpenCode",
            "antigravity" => "Antigravity",
            id => id,
        }
        .to_owned()
    }

    fn target(&self, file: &ExtensionFile) -> String {
        let scope = match &file.project_id {
            Some(id) => self
                .scope
                .projects
                .iter()
                .find(|p| &p.id == id)
                .map(|p| format!("{} ({})", p.name, p.root))
                .unwrap_or_else(|| id.clone()),
            None if file.library => "ByteBite library".into(),
            None => "Profile defaults".into(),
        };
        let readers = file
            .instances
            .iter()
            .map(|id| self.profile(id))
            .collect::<Vec<_>>()
            .join(", ");
        if readers.is_empty() {
            format!("{scope} · {}", file.source)
        } else {
            format!("{scope} · {readers} · {}", file.source)
        }
    }
}
