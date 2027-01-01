//! Local inventory is separate from public discovery and harness commands.
//! The engine is the only writer. Each confirmation binds the exact revisions
//! the user reviewed, even when the page closes while a change is running.
mod access;
mod catalog;
mod detail;
mod dialog;
mod discovery;
pub use catalog::logo as server_logo;
pub use discovery::{Listing, listed_address, listed_name};
mod filters;
mod library;
mod operations;
pub use operations::accepts_servers;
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
}

#[derive(Default, PartialEq)]
struct Scope {
    epoch: String,
    session: Option<String>,
    projects: Vec<Project>,
    profiles: Vec<ProviderProfile>,
    removed: Vec<String>,
}

impl Scope {
    /// Built-in providers have no profile and are listed once removed.
    fn loses(&self, id: &str, next: &Self) -> bool {
        let profile = |scope: &Self| scope.profiles.iter().any(|p| p.provider_instance == id);
        let removed = |scope: &Self| scope.removed.iter().any(|removed| removed == id);
        (profile(self) && !profile(next)) || (!removed(self) && removed(next))
    }

    /// Order and pins of the sidebar do not reach a configuration file.
    fn reads_as(&self, next: &Self) -> bool {
        let project = |p: &Project| (p.id.clone(), p.name.clone(), p.root.clone());
        self.profiles == next.profiles
            && self.removed == next.removed
            && self.projects.len() == next.projects.len()
            && self
                .projects
                .iter()
                .all(|p| next.projects.iter().any(|n| project(n) == project(p)))
    }
}

enum Results {
    Servers(Box<setup::Report>),
    Registry(RegistrySearch),
    Skills(SkillRepository),
    Plugins(MarketProfile, Vec<MarketPlugin>),
}

#[derive(Clone)]
struct Setup {
    name: String,
    url: String,
    proposal: Option<ExtensionProposal>,
    /// None adds it to the profiles, for all projects.
    project: Option<String>,
    selected: BTreeSet<String>,
}

pub struct Extensions {
    engine: LocalWorkspace,
    focus: gpui::FocusHandle,
    scope: Scope,
    visible: bool,
    tab: Tab,
    marketplace: bool,
    market_search: Entity<InputState>,
    market_page: usize,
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
    _subscriptions: [gpui::Subscription; 3],
    _typing: [gpui::Subscription; 2],
    proposal: Option<ExtensionProposal>,
    proposal_generation: u64,
    setup: Option<Setup>,
    review: Option<Review>,
    /// The confirmed review while its dialog waits for the result.
    applying: Option<Review>,
    adding: bool,
    adding_to_project: bool,
    dialog: dialog::Open,
    notice: Option<String>,
    error: Option<String>,
    results: Option<Results>,
    generation: u64,
    loading: bool,
    reading: Option<Task<()>>,
    lookup: Option<Task<()>>,
    waiting: Option<&'static str>,
    writing: bool,
    /// A write that failed after the page was left. The next visit shows it.
    missed: Option<String>,
}

impl Extensions {
    pub fn new(engine: LocalWorkspace, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut input =
            |label: &'static str| cx.new(|cx| InputState::new(window, cx).placeholder(label));
        let search = input("Search extensions");
        let installed_search = input("Search installed");
        let market_search = input("Search plugins");
        let source = input("ElevenLabs, https://… or owner/repository");
        let name = input("Server ID");
        let selector = input("Exact plugin or package ID");
        let subscriptions = [&search, &installed_search, &market_search].map(|field| {
            cx.subscribe(field, |view, source, event, cx| {
                if matches!(event, InputEvent::Change) {
                    if source == view.market_search {
                        view.market_page = 0;
                    } else {
                        view.page = 0;
                    }
                    cx.notify();
                }
            })
        });
        let typing = [&source, &name].map(|field| {
            cx.subscribe(field, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
        });
        Self {
            engine,
            focus: cx.focus_handle(),

            scope: Scope::default(),
            visible: false,
            tab: Tab::Discover,
            marketplace: false,
            market_search,
            market_page: 0,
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
            _typing: typing,
            proposal: None,
            proposal_generation: 0,
            setup: None,
            review: None,
            applying: None,
            adding: false,
            adding_to_project: false,
            dialog: None,
            notice: None,
            error: None,
            results: None,
            generation: 0,
            loading: false,
            reading: None,
            lookup: None,
            waiting: None,
            writing: false,
            missed: None,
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

        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
            return;
        }
        let scope = Scope {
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
        self.follow(scope, window, cx);
    }

    fn follow(&mut self, scope: Scope, window: &mut Window, cx: &mut Context<Self>) {
        let same_page =
            self.visible && self.scope.session == scope.session && self.scope.epoch == scope.epoch;
        let reads_as_before = self.scope.reads_as(&scope);
        // A removed profile cannot stay selected. An unknown one can: the
        // command menu opens its page to say that nothing was found.
        if let Some(id) = &self.filter.harness
            && self.scope.loses(id, &scope)
        {
            self.filter.harness = None;
        }
        self.scope = scope;
        if same_page {
            // Someone changed a project or profile elsewhere. Keep the open
            // form, review and position, and only read the sources again. A
            // running write reads them itself once it ends.
            if !reads_as_before && !self.writing {
                self.read_inventory(window, cx);
            }
            cx.notify();
            return;
        }
        self.visible = true;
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
        self.error = self.missed.take();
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
        !self.writing
            && !self.adding
            && !self.marketplace
            && self.review.is_none()
            && self.setup.is_none()
            && self.waiting.is_none()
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
            self.adding_to_project = false;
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
        self.marketplace = false;
        self.collection = None;
        self.generation += 1;
        self.lookup = None;
        self.waiting = None;
        self.review = None;
        self.adding = false;
        self.adding_to_project = false;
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
        self.read_inventory(window, cx);
        cx.notify();
    }

    /// Reads the sources again and keeps the page until the answer is here.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.products.is_empty() {
            self.reload(window, cx);
            return;
        }
        self.loading = true;
        self.read_inventory(window, cx);
        cx.notify();
    }

    fn read_inventory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                // An open page follows its proposal through events alone.
                let opened = std::mem::take(&mut view.loading);
                match result {
                    Ok((proposal, inventory)) => {
                        if opened && proposal_generation == view.proposal_generation {
                            view.proposal = proposal;
                        }
                        match inventory {
                            Ok((inventory, products)) => {
                                view.replace_inventory(inventory, products, cx);
                            }
                            Err(error) => view.error = Some(error),
                        }
                    }
                    Err(_) => view.error = Some("Could not read local extensions.".into()),
                }
                cx.notify();
            });
        }));
    }

    fn replace_inventory(
        &mut self,
        inventory: ExtensionInventory,
        products: Vec<Product>,
        cx: &Context<Self>,
    ) {
        self.search_files = inventory
            .files
            .iter()
            .map(|file| {
                library::SearchFile::new(
                    file,
                    self.project_label(file),
                    file.instances.iter().map(|id| self.profile(id)),
                )
            })
            .collect();
        // The open product is an index into the list that goes away.
        if let Some(old) = self.detail.and_then(|i| self.products.get(i)) {
            self.detail = access::position(old, &self.inventory, &products, &inventory);
            if self.detail.is_none() {
                self.page = std::mem::take(&mut self.installed_return_page);
            }
        }
        let known = |id: &String| inventory.files.iter().any(|file| &file.id == id);
        if self
            .review
            .as_ref()
            .is_some_and(|review| !review.operation.files().all(known))
        {
            self.review = None;
            self.error = Some("A project or profile in this change is no longer available.".into());
        }
        if let Some(setup) = &mut self.setup {
            setup.selected.retain(known);
        }
        if let Some(project) = &self.filter.project
            && !project.is_empty()
            && !self.scope.projects.iter().any(|p| &p.id == project)
        {
            self.filter.project = None;
        }
        self.inventory = inventory;
        self.products = products;
        self.clamp_page(cx);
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

#[cfg(all(test, feature = "driver"))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};

    fn scope(session: &str, projects: &[(&str, bool)]) -> Scope {
        Scope {
            epoch: "engine".into(),
            session: Some(session.into()),
            projects: projects
                .iter()
                .map(|&(id, pinned)| Project {
                    id: id.into(),
                    name: id.into(),
                    root: format!("/{id}"),
                    pinned,
                    position: 0,
                })
                .collect(),
            ..Scope::default()
        }
    }

    fn inventory(files: &[&str]) -> ExtensionInventory {
        let file = |id: &&str| {
            serde_json::from_value(serde_json::json!({
                "id": id, "instances": ["default"], "source": "config.toml", "writer": "codex",
                "revision": "1", "owners": [], "library": false, "entries": [{
                    "kind": "mcpServer", "name": "docs", "endpoint": "same", "plain": true
                }]
            }))
            .unwrap()
        };
        ExtensionInventory {
            files: files.iter().map(file).collect(),
            ..Default::default()
        }
    }

    fn open<'a>(
        folder: &std::path::Path,
        cx: &'a mut TestAppContext,
    ) -> (Entity<Extensions>, &'a mut VisualTestContext) {
        cx.update(gpui_component::init);
        let engine = LocalWorkspace::fixture(folder);
        // Only its state matters here, not the page it draws.
        let cx = cx.add_empty_window();
        let view = cx.update(|window, cx| cx.new(|cx| Extensions::new(engine, window, cx)));
        view.update_in(cx, |view, window, cx| {
            view.follow(scope("one", &[("app", false)]), window, cx);
            view.reading = None;
            view.loading = false;
            let files = inventory(&["profile", "project"]);
            let products = access::group(&files);
            view.replace_inventory(files, products, cx);
        });
        (view, cx)
    }

    #[gpui::test]
    fn a_covered_list_keeps_its_page(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let (view, cx) = open(folder.path(), cx);
        view.update_in(cx, |view, _, cx| {
            view.tab = Tab::Updates;
            view.page = 1;
            for cover in [true, false] {
                view.writing = cover;
                view.clamp_page(cx);
                // The empty list clamps only once it is the list on screen.
                assert_eq!(view.page, usize::from(cover));
            }
        });
    }

    #[gpui::test]
    fn an_unrelated_project_change_keeps_the_open_review(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        // The worker's answer arrives from another thread.
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let (view, cx) = open(folder.path(), cx);
        view.update_in(cx, |view, window, cx| {
            view.tab = Tab::Installed;
            view.detail = Some(0);
            view.source
                .update(cx, |input, cx| input.set_value("typed", window, cx));
            let edit = ExtensionEdit::RemoveServer {
                name: "docs".into(),
            };
            let change = operations::change(&view.inventory.files[1], edit);
            view.prepare(
                Review {
                    title: "Remove".into(),
                    note: String::new(),
                    operation: Operation::Edit(vec![change], None),
                },
                cx,
            );
            view.follow(scope("one", &[("app", true)]), window, cx);
            assert!(view.reading.is_none(), "a pin reaches no configuration");
            view.follow(scope("one", &[("app", true), ("new", false)]), window, cx);
            assert!(view.reading.take().is_some());
            assert!(view.review.is_some() && view.tab == Tab::Installed);
            assert_eq!(view.source.read(cx).value(), "typed");

            // The same product keeps its page, and the review its file.
            let files = inventory(&["other", "project"]);
            let products = access::group(&files);
            view.replace_inventory(files, products, cx);
            assert!(view.review.is_some() && view.detail == Some(0));
            let files = inventory(&["unrelated"]);
            let products = access::group(&files);
            view.replace_inventory(files, products, cx);
            assert!(view.review.is_none() && view.detail.is_none());
            assert!(view.error.is_some());
        });
    }

    #[gpui::test]
    fn a_shorter_list_keeps_a_page_and_drops_a_removed_profile(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        // The worker's answer arrives from another thread.
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let (view, cx) = open(folder.path(), cx);
        let products = |count: usize| {
            let mut files = inventory(&["profile"]);
            files.files[0].entries = (0..count)
                .map(|n| {
                    serde_json::from_value(serde_json::json!({
                        "kind": "mcpServer", "name": format!("server-{n}"),
                        "endpoint": format!("address-{n}"), "plain": true
                    }))
                    .unwrap()
                })
                .collect();
            let products = access::group(&files);
            (files, products)
        };
        view.update_in(cx, |view, window, cx| {
            let shown = |view: &Extensions| {
                let listed = view.listed("");
                view.on_page(listed.len(), listed.into_iter()).count()
            };
            let (files, grouped) = products(30);
            view.replace_inventory(files, grouped, cx);
            view.page = 1;
            assert_eq!(shown(view), 6);
            let (files, grouped) = products(10);
            view.replace_inventory(files, grouped, cx);
            assert_eq!(shown(view), 10);

            let with = |id: Option<&str>| {
                let profile = |id| {
                    serde_json::from_value(serde_json::json!({
                        "id": id, "revision": "1", "providerInstance": id, "driver": "codex",
                        "displayName": "Work", "configHome": "/work", "executablePath": null
                    }))
                    .unwrap()
                };
                Scope {
                    profiles: id.map(profile).into_iter().collect(),
                    ..scope("one", &[("app", false)])
                }
            };
            view.follow(with(Some("work")), window, cx);
            view.filter.harness = Some("work".into());
            view.follow(with(None), window, cx);
            assert!(view.filter.harness.is_none());
            view.filter.harness = Some("codex".into());
            view.follow(with(Some("work")), window, cx);
            assert!(view.filter.harness.is_some());
            let mut removed = with(Some("work"));
            removed.removed.push("codex".into());
            view.follow(removed, window, cx);
            assert!(view.filter.harness.is_none());
            view.reading = None;
        });
    }

    #[gpui::test]
    fn a_shrunk_list_does_not_restore_a_stale_page_when_it_grows_again(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        // The worker's answer arrives from another thread.
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let (view, cx) = open(folder.path(), cx);
        let products = |count: usize| {
            let mut files = inventory(&["profile"]);
            files.files[0].entries = (0..count)
                .map(|n| {
                    serde_json::from_value(serde_json::json!({
                        "kind": "mcpServer", "name": format!("server-{n}"),
                        "endpoint": format!("address-{n}"), "plain": true
                    }))
                    .unwrap()
                })
                .collect();
            let products = access::group(&files);
            (files, products)
        };
        view.update_in(cx, |view, _, cx| {
            view.tab = Tab::Installed;
            let (files, grouped) = products(60);
            view.replace_inventory(files, grouped, cx);
            view.page = 2;
            let listed = view.listed("");
            assert_eq!(view.on_page(listed.len(), listed.into_iter()).count(), 12);

            let (files, grouped) = products(10);
            view.replace_inventory(files, grouped, cx);
            assert_eq!(view.page, 0);
            let listed = view.listed("");
            assert_eq!(view.on_page(listed.len(), listed.into_iter()).count(), 10);

            let (files, grouped) = products(60);
            view.replace_inventory(files, grouped, cx);
            assert_eq!(view.page, 0);
            let listed = view.listed("");
            assert_eq!(view.on_page(listed.len(), listed.into_iter()).count(), 24);
        });
    }

    #[gpui::test]
    fn a_confirmation_that_can_no_longer_run_is_taken_off_the_screen(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        // The worker's answer arrives from another thread.
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let (view, cx) = open(folder.path(), cx);
        view.update(cx, |view, _| {
            view.review = Some(Review {
                title: "Link".into(),
                note: String::new(),
                operation: Operation::Folder(folder.path().join("missing")),
            });
            view.waiting = Some("Waiting for sign-in…");
        });
        cx.run_until_parked();
        let told = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = told.clone();
        let _told = cx.update(|_, cx| cx.observe(&view, move |_, _| count.set(count.get() + 1)));
        view.update_in(cx, |view, window, cx| view.confirm(window, cx));
        cx.run_until_parked();
        assert!(view.read_with(cx, |view, _| view.review.is_none() && !view.writing));
        assert_eq!(told.get(), 1);
    }

    #[gpui::test]
    fn a_failed_write_is_reported_after_the_page_changed(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        // The worker's answer arrives from another thread.
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let (view, cx) = open(folder.path(), cx);
        for leave in [false, true] {
            view.update_in(cx, |view, window, cx| {
                view.reading = None;
                view.review = Some(Review {
                    title: "Link".into(),
                    note: String::new(),
                    operation: Operation::Folder(folder.path().join("missing")),
                });
                view.confirm(window, cx);
                assert!(view.writing);
                if leave {
                    view.hide(cx);
                } else {
                    view.follow(scope("two", &[("app", false)]), window, cx);
                }
            });
            for _ in 0..400 {
                cx.run_until_parked();
                if !view.read_with(cx, |view, _| view.writing) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            view.update_in(cx, |view, window, cx| {
                if leave {
                    view.follow(scope("two", &[("app", false)]), window, cx);
                }
                assert!(!view.writing && view.error.is_some());
            });
        }
    }
}
