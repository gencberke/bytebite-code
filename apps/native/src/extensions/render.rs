use super::access::Access;
use super::library::kind_name;
use super::operations::accepts_servers;
use super::*;
use bytebite_code_provider::extensions::endpoint;
use gpui::{Div, ElementId, FontWeight, Hsla, Role, SharedString, Stateful, Svg, div, px, svg};
use gpui_component::{
    IconName, Sizable,
    button::{Button, ButtonVariants},
    input::Input,
};

const PAGE: usize = 24;

enum OpenList {
    Products(Vec<usize>),
    Access(Vec<Access>),
}

pub(super) fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Extensions>,
    action: impl Fn(&mut Extensions, &mut Window, &mut Context<Extensions>) + 'static,
) -> Button {
    Button::new(id)
        .small()
        .ghost()
        .label(label)
        .on_click(cx.listener(move |view, _, window, cx| {
            if view.visible {
                action(view, window, cx);
            }
        }))
}

pub(super) fn row() -> Div {
    div().flex().flex_wrap().items_center().gap_2().min_w_0()
}
pub(super) fn column() -> Div {
    div().flex().flex_col().gap_2().min_w_0().flex_none()
}
pub(super) fn title(text: impl Into<String>) -> Div {
    div().font_weight(FontWeight::MEDIUM).child(text.into())
}

pub(super) fn mark(name: &'static str, size: f32, color: Hsla) -> Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .flex_none()
        .text_color(color)
}

impl Extensions {
    pub(super) fn card(&self, cx: &gpui::App) -> Div {
        column()
            .rounded_lg()
            .p_3()
            .border_1()
            .border_color(Palette::current(cx).border)
            .bg(Palette::current(cx).panel)
    }
    pub(super) fn note(&self, text: impl Into<String>, cx: &gpui::App) -> Div {
        div()
            .text_size(px((Palette::current(cx).ui_size - 1.).max(11.)))
            .text_color(Palette::current(cx).muted)
            .child(text.into())
    }
    pub(super) fn query(&self, cx: &Context<Self>) -> String {
        self.search.read(cx).value().trim().to_lowercase()
    }

    /// The list can lose entries while a later page is open. Show its last
    /// page then, never an empty one.
    fn shown_page(&self, count: usize) -> usize {
        self.page.min(count.saturating_sub(1) / PAGE)
    }

    fn current_count(&self, cx: &Context<Self>) -> Option<usize> {
        if self.writing || self.loading || self.review.is_some() {
            // The list is only covered. Its page is still there afterwards.
            return None;
        }
        if self.setup.is_some() {
            return Some(
                self.inventory
                    .files
                    .iter()
                    .filter(|file| accepts_servers(file))
                    .count(),
            );
        }
        if matches!(self.results, Some(Results::Servers(_))) {
            // The report owns its destination list; its setup path starts at
            // page zero and the report itself keeps a fixed length.
            return None;
        }
        if let Some(product) = self.detail.and_then(|index| self.products.get(index)) {
            return Some(self.access(product).len());
        }
        Some(match self.tab {
            Tab::Discover => 0,
            Tab::Installed => self.listed(&self.installed_query(cx)).len(),
            Tab::Updates => {
                let query = self.query(cx);
                self.inventory
                    .comparisons
                    .iter()
                    .filter(|record| record.name.to_lowercase().contains(&query))
                    .count()
            }
            Tab::Market => match &self.results {
                Some(Results::Plugins(_, entries)) => {
                    let query = self.query(cx);
                    entries
                        .iter()
                        .filter(|plugin| plugin.selector.to_lowercase().contains(&query))
                        .count()
                }
                _ => 0,
            },
            Tab::Add => match &self.results {
                Some(Results::Registry(found)) => found.servers.len(),
                Some(Results::Skills(found)) => found.skills.len(),
                _ => 0,
            },
        })
    }

    /// Persist the clamped page so a later regrowth cannot reopen a page that
    /// the current list made unreachable.
    pub(super) fn clamp_page(&mut self, cx: &Context<Self>) {
        if let Some(count) = self.current_count(cx) {
            self.page = self.shown_page(count);
        }
    }

    fn installed_query(&self, cx: &Context<Self>) -> String {
        let search = self.installed_search.read(cx).value();
        search.trim().to_lowercase()
    }

    /// The long lists of this page. One frame builds its list once, for the
    /// number of pages and for the rows.
    fn open_list(&self, cx: &Context<Self>) -> Option<OpenList> {
        if self.writing
            || self.loading
            || self.review.is_some()
            || self.setup.is_some()
            || matches!(self.results, Some(Results::Servers(_)))
        {
            return None;
        }
        if let Some(product) = self.detail.and_then(|index| self.products.get(index)) {
            return Some(OpenList::Access(self.access(product)));
        }
        (self.tab == Tab::Installed)
            .then(|| OpenList::Products(self.listed(&self.installed_query(cx))))
    }

    pub(super) fn on_page<I: Iterator>(
        &self,
        count: usize,
        entries: I,
    ) -> impl Iterator<Item = I::Item> + use<I> {
        entries.skip(self.shown_page(count) * PAGE).take(PAGE)
    }

    pub(super) fn pager(&self, count: usize, cx: &Context<Self>) -> Div {
        let mut bar = row();
        let page = self.shown_page(count);
        if count > PAGE {
            if page > 0 {
                bar = bar.child(button("previous", "Previous", cx, move |v, _, cx| {
                    v.page = page - 1;
                    cx.notify();
                }));
            }
            bar = bar.child(self.note(
                format!(
                    "{}–{} of {count}",
                    page * PAGE + 1,
                    ((page + 1) * PAGE).min(count)
                ),
                cx,
            ));
            if (page + 1) * PAGE < count {
                bar = bar.child(button("next", "Next", cx, move |v, _, cx| {
                    v.page = page + 1;
                    cx.notify();
                }));
            }
        }
        bar
    }

    pub(super) fn ask(&self, cx: &Context<Self>) -> Div {
        let prompt = if let Some(product) = self.detail.and_then(|i| self.products.get(i)) {
            format!("Change how {} is set up: ", product.name)
        } else if self.tab == Tab::Installed {
            "Change my extensions: ".into()
        } else {
            let query = self.search.read(cx).value();
            if query.trim().is_empty() || self.tab == Tab::Add {
                "Find and set up an extension that can ".into()
            } else {
                format!("Find and set up {}.", query.trim())
            }
        };
        let p = Palette::current(cx);
        if self.tab != Tab::Discover {
            return row()
                .child(
                    button("ask", "Ask an agent", cx, move |_, _, cx| {
                        cx.emit(ExtensionsEvent::Ask(prompt.clone()))
                    })
                    .icon(IconName::Bot),
                )
                .child(self.note("Prepare a draft for you to finish and send.", cx));
        }
        let mut bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .p(px(16.))
            .rounded(px(12.))
            .bg(p.code);
        if self.content_width() >= 350. {
            bar = bar.child(div().flex().flex_col().min_w_0().flex_1().line_height(px(20.))
                .child(title("Not sure what you need?"))
                .when(self.content_width() >= 560., |text| text.child(div().text_color(p.muted)
                    .child("Describe the task. An agent can find an extension and ask before adding it."))));
        }
        bar.child(
            self.control("ask", "Ask an agent", cx, move |_, _, cx| {
                cx.emit(ExtensionsEvent::Ask(prompt.clone()))
            })
            .when(cfg!(feature = "driver"), |button| {
                button.key_context("DriverExtensionAsk")
            })
            .h(px(32.))
            .px(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(p.input)
            .bg(p.code)
            .hover(move |style| style.bg(p.hover))
            .child(title("Ask an agent")),
        )
    }

    pub(super) fn content_width(&self) -> f32 {
        let inset = if self.panel_width < 576. {
            16.
        } else if self.panel_width < 896. {
            32.
        } else {
            64.
        };
        (self.panel_width.min(992.) - 2. * inset).max(0.)
    }

    pub(super) fn control(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let p = Palette::current(cx);
        div()
            .id(id.into())
            .role(Role::Button)
            .aria_label(label.into())
            .tab_index(0)
            .flex()
            .items_center()
            .flex_shrink_0()
            .cursor_pointer()
            .focus_visible(move |style| style.shadow(p.focus_ring()))
            .on_click(cx.listener(move |view, _, window, cx| {
                if view.visible {
                    cx.stop_propagation();
                    action(view, window, cx);
                }
            }))
    }

    fn switch_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_page();
        self.notice = None;
        self.tab = tab;
        self.search
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn header(&self, browsing: bool, cx: &Context<Self>) -> Div {
        let p = Palette::current(cx);
        let narrow = self.content_width() < 500.;
        let mut head = row()
            .gap(px(12.))
            .flex_none()
            .child(
                title("Extensions")
                    .text_size(px(p.ui_size + 6.))
                    .line_height(px(28.)),
            )
            .child(div().flex_1());
        let search =
            browsing && self.detail.is_none() && self.tab != Tab::Add && self.waiting.is_none();
        let field = || {
            div()
                .flex()
                .items_center()
                .h(px(32.))
                .pl(px(8.))
                .rounded_full()
                .border_1()
                .border_color(p.input)
                .bg(p.code)
                .overflow_hidden()
                .child(mark("search", 16., p.muted))
                .child(
                    div().min_w_0().flex_1().child(
                        Input::new(if self.tab == Tab::Installed {
                            &self.installed_search
                        } else {
                            &self.search
                        })
                        .aria_label("Search extensions")
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .w_full()
                        .text_color(p.foreground)
                        .text_size(px(p.ui_size)),
                    ),
                )
        };
        if search && !narrow {
            head = head.child(field().w(px(240.)));
        }
        if !self.writing && !self.loading {
            head = head.child(
                self.control(
                    "refresh",
                    "Refresh local extensions",
                    cx,
                    |view, window, cx| {
                        view.notice = None;
                        let results = view.results.take();
                        view.reload(window, cx);
                        if let Some(Results::Servers(report)) = results {
                            view.results = Some(Results::Servers(report));
                        }
                    },
                )
                .size(px(28.))
                .hover(move |style| style.bg(p.hover))
                .rounded_full()
                .justify_center()
                .child(mark("arrow-rotate-cw", 16., p.foreground)),
            );
        }
        if browsing && self.tab != Tab::Add {
            head = head.child(
                self.control("add", "Add", cx, |v, w, cx| v.switch_tab(Tab::Add, w, cx))
                    .h(px(32.))
                    .px(px(12.))
                    .gap(px(8.))
                    .rounded_full()
                    .bg(p.accent)
                    .text_color(p.accent_text)
                    .hover(move |style| style.bg(p.accent.opacity(0.9)))
                    .child(mark("plus", 16., p.accent_text))
                    .child(title("Add")),
            );
        }
        if search && narrow {
            return column().child(head).child(field().w_full());
        }
        head
    }

    fn tabs(&self, cx: &Context<Self>) -> Div {
        let p = Palette::current(cx);
        let mut tabs = row().gap(px(4.)).mx(px(-4.));
        for (tab, name, count) in [
            (Tab::Discover, "Discover", None),
            (Tab::Installed, "Installed", Some(self.products.len())),
            (
                Tab::Updates,
                "Updates",
                Some(
                    self.inventory
                        .comparisons
                        .iter()
                        .filter(|r| r.newer)
                        .count(),
                )
                .filter(|n| *n > 0),
            ),
            (Tab::Market, "Plugin marketplaces", None),
        ] {
            let selected = self.tab == tab;
            let market = tab == Tab::Market;
            let mut item = self
                .control(name, name, cx, move |view, window, cx| {
                    view.switch_tab(tab, window, cx)
                })
                .rounded_full()
                .hover(move |style| style.bg(p.hover))
                .h(px(if market { 28. } else { 32. }))
                .px(px(12.))
                .gap(px(6.))
                .text_color(if selected || market {
                    p.foreground
                } else {
                    p.muted
                })
                .font_weight(if selected || market {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .child(name);
            if market {
                item = item.ml_auto().bg(p.code).border_1().border_color(p.input);
            }
            if selected {
                item = item.bg(p.hover);
            }
            if let Some(n) = count {
                item = item.child(
                    div()
                        .font_weight(FontWeight::NORMAL)
                        .text_color(p.muted)
                        .child(n.to_string()),
                );
            }
            tabs = tabs.child(item);
        }
        tabs
    }

    fn matches(&self, product: &Product, (file, entry): (usize, usize), query: &str) -> bool {
        self.filter.matches(
            &self.inventory.files[file],
            entry,
            product,
            query,
            &self.search_files[file],
        )
    }

    /// The products that Installed lists, by index.
    pub(super) fn listed(&self, query: &str) -> Vec<usize> {
        let products = self.products.iter().enumerate();
        products
            .filter(|(_, p)| p.entries.iter().any(|&entry| self.matches(p, entry, query)))
            .map(|(index, _)| index)
            .collect()
    }

    fn installed(&self, listed: Vec<usize>, cx: &Context<Self>) -> Div {
        let search = self.installed_search.read(cx).value();
        let query = search.trim().to_lowercase();
        let mut body = column().child(self.filters(cx)).child(self.note("Local declarations show what a harness can read. They do not establish a live connection.", cx));
        let count = listed.len();
        let mut totals = [0usize; 3];
        for &index in &listed {
            totals[library::kind_order(self.products[index].kind)] += 1;
        }
        if let Some(opening) = &self.opening {
            let same_project = self.filter.project.as_ref() == Some(&opening.project);
            if same_project && opening.project.is_empty() {
                body = body.child(self.note(
                    "This folder has no saved project match. Showing profile sources only.",
                    cx,
                ));
            }
            if same_project
                && count > 0
                && !search.is_empty()
                && self.filter.harness.as_ref() == Some(&opening.harness)
                && opening.missed.as_deref() == Some(search.as_ref())
            {
                body = body.child(self.note(format!("{} returned no match for /{search} in this session. Select a local result to check access.", self.profile(&opening.harness)), cx));
            }
        }
        let mut last = None;
        for i in self.on_page(count, listed.into_iter()) {
            let p = &self.products[i];
            if last != Some(p.kind) {
                let total = totals[library::kind_order(p.kind)];
                body = body.child(title(format!("{}s  {total}", kind_name(p.kind))).mt_3());
                last = Some(p.kind);
            }
            let readers = p
                .entries
                .iter()
                .filter(|&&entry| self.matches(p, entry, &query))
                .flat_map(|&(f, _)| &self.inventory.files[f].instances)
                .filter(|id| {
                    self.filter
                        .harness
                        .as_ref()
                        .is_none_or(|selected| selected == *id)
                })
                .map(|id| self.profile(id))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            let sources = if readers.is_empty() {
                "ByteBite library".into()
            } else {
                readers.join(", ")
            };
            let mut summary = column()
                .flex_1()
                .child(title(p.name.clone()))
                .child(self.note(sources, cx));
            if p.entries.len() == 1 {
                let (f, e) = p.entries[0];
                let file = &self.inventory.files[f];
                let entry = &file.entries[e];
                let scope = self.project_label(file);
                if !file.library {
                    summary = summary.child(self.note(
                        format!(
                            "{scope} · {}{}",
                            file.source,
                            match entry.enabled {
                                Some(true) => " · On",
                                Some(false) => " · Off",
                                None => "",
                            }
                        ),
                        cx,
                    ));
                }
            }
            body = body.child(
                self.card(cx).child(
                    row().child(summary).child(
                        button(("inspect", i), "Manage", cx, move |v, window, cx| {
                            v.detail = Some(i);
                            v.installed_return_page = v.page;
                            v.page = 0;
                            v.change_page(window, cx);
                        })
                        .icon(IconName::ChevronRight),
                    ),
                ),
            );
        }
        if count == 0 {
            body = body.child(self.note(
                if self.products.is_empty() {
                    "No extensions found in supported local sources."
                } else {
                    "No matching installed extensions"
                },
                cx,
            ));
        }
        body.child(self.pager(count, cx)).child(self.ask(cx))
    }

    fn details(&self, product: &Product, rows: Vec<Access>, cx: &Context<Self>) -> Div {
        let mut body = column()
            .child(
                row()
                    .child(
                        button("back", "Installed", cx, |view, window, cx| {
                            view.back(window, cx);
                        })
                        .icon(IconName::ArrowLeft),
                    )
                    .child(title(product.name.clone()).text_lg())
                    .child(self.note(kind_name(product.kind), cx)),
            )
            .child(self.note("Review each change before it affects native settings. Project rules apply to all profiles reading the Project file.", cx));
        let count = rows.len();
        for (index, entry) in self.on_page(count, rows.into_iter().enumerate()) {
            let mut actions = row();
            for (n, (action, review)) in entry.choices.into_iter().enumerate() {
                actions = actions.child(button(
                    format!("access-{index}-{n}"),
                    action,
                    cx,
                    move |v, _, cx| v.prepare(review.clone(), cx),
                ));
            }
            body = body.child(
                self.card(cx)
                    .child(title(entry.target))
                    .child(self.note(entry.status, cx))
                    .child(actions),
            );
        }
        body.child(self.pager(count, cx)).child(self.ask(cx))
    }

    fn updates(&self, cx: &Context<Self>) -> Div {
        let mut list = column().child(title("Local plugin versions")).child(self.note("Compared from the cache and local marketplace manifests. Running Sessions may have loaded a different version.", cx));
        let query = self.query(cx);
        let mut records = self
            .inventory
            .comparisons
            .iter()
            .filter(|r| r.name.to_lowercase().contains(&query))
            .collect::<Vec<_>>();
        records.sort_by_key(|r| (!r.newer, &r.name));
        let count = records.len();
        for record in self.on_page(count, records.into_iter()) {
            let scope = record
                .project_id
                .as_ref()
                .and_then(|id| self.scope.projects.iter().find(|p| &p.id == id))
                .map_or("Personal marketplace", |p| p.name.as_str());
            list = list.child(
                self.card(cx)
                    .child(title(record.name.clone()))
                    .child(self.note(format!("{scope} · {}", self.profile(&record.instance)), cx))
                    .child(
                        row()
                            .child(format!(
                                "Cached {} · Offered {}",
                                record.cached, record.offered
                            ))
                            .when(record.newer, |line| {
                                line.child(
                                    div()
                                        .text_color(Palette::current(cx).success)
                                        .child("Update available"),
                                )
                            }),
                    ),
            );
        }
        if count == 0 {
            list = list.child(self.note("No matching local versions to compare.", cx));
        }
        list.child(self.pager(count, cx))
    }

    fn setup_form(&self, setup: &Setup, cx: &Context<Self>) -> Div {
        let mut body = column()
            .child(title(format!("Set up {}", setup.name)).text_lg())
            .child(self.note(setup.url.clone(), cx))
            .child(self.note(if discovery::listed_address(&setup.url).is_some() {
                "Operator-documented address"
            } else {
                "Not reviewed by ByteBite. Only add this server if you trust its publisher."
            }, cx))
            .child(self.note("Select the exact profiles or Project files that should use this server. Project access affects every harness reading the file.", cx));
        let key = endpoint(&setup.url);
        let targets = self
            .inventory
            .files
            .iter()
            .filter(|f| accepts_servers(f))
            .collect::<Vec<_>>();
        let count = targets.len();
        for (index, file) in self.on_page(count, targets.into_iter().enumerate()) {
            let id = file.id.clone();
            let mut item = row().child(div().flex_1().child(self.target(file)));
            if file.entries.iter().any(|entry| entry.endpoint == key) {
                item = item.child(self.note("Already added", cx));
            } else {
                let chosen = setup.selected.contains(&id);
                let toggle = button(
                    ("dest", index),
                    if chosen { "Selected" } else { "Select" },
                    cx,
                    move |v, _, cx| {
                        if let Some(setup) = &mut v.setup
                            && !setup.selected.remove(&id)
                        {
                            setup.selected.insert(id.clone());
                        }
                        cx.notify();
                    },
                );
                item = item.child(if chosen { toggle.primary() } else { toggle });
            }
            body = body.child(self.card(cx).child(item));
        }
        if count == 0 {
            body = body.child(self.note("No writable server destinations are available.", cx));
        }
        let mut buttons = row().child(button("cancel-setup", "Cancel", cx, |v, _, cx| {
            v.setup = None;
            v.page = 0;
            cx.notify();
        }));
        if !setup.selected.is_empty() {
            buttons = buttons.child(
                button(
                    "review-server",
                    format!("Review {} selected", setup.selected.len()),
                    cx,
                    |v, _, cx| v.review_setup(cx),
                )
                .primary(),
            );
        }
        body.child(self.pager(count, cx)).child(buttons)
    }

    fn request_card(&self, proposal: &ExtensionProposal, cx: &Context<Self>) -> Div {
        let agent = self.profile(&proposal.provider_instance);
        let request = match &proposal.change {
            ProposedChange::AddServer { name, url, .. } => {
                format!("{agent} wants to add {name}\n{url}")
            }
            ProposedChange::ChangeServer { name, action, .. } => format!(
                "{agent} wants to {} {name}",
                match action {
                    ServerAction::TurnOn => "turn on",
                    ServerAction::TurnOff => "turn off",
                    ServerAction::Remove => "remove",
                }
            ),
        };
        let mut card = self
            .card(cx)
            .border_color(Palette::current(cx).accent)
            .child(title(request));
        if let Some(reason) = &proposal.reason {
            card = card.child(self.note(reason.clone(), cx));
        }
        let session = proposal.session_id.clone();
        let proposal = proposal.clone();
        card.child(
            row()
                .child(
                    button("review-proposal", "Review request", cx, |v, _, cx| {
                        v.review_proposal(cx)
                    })
                    .primary(),
                )
                .child(button("decline", "Not now", cx, move |v, window, cx| {
                    if v.proposal.as_ref() != Some(&proposal) {
                        return;
                    }
                    v.review = Some(Review {
                        title: String::new(),
                        note: String::new(),
                        operation: Operation::Decline(proposal.clone()),
                    });
                    v.confirm(window, cx);
                }))
                .child(button(
                    "open-session",
                    "Open Session",
                    cx,
                    move |_, _, cx| cx.emit(ExtensionsEvent::OpenSession(session.clone())),
                )),
        )
    }

    fn confirmation(&self, review: &Review, cx: &Context<Self>) -> Div {
        let mut body = self
            .card(cx)
            .child(title(review.title.clone()).text_lg())
            .child(review.note.clone());
        let mut action = "Confirm";
        if let Operation::Edit(changes, _) | Operation::SharedSkill { changes, .. } =
            &review.operation
        {
            for change in changes {
                if let Some(file) = self.inventory.files.iter().find(|f| f.id == change.id) {
                    body = body.child(self.note(self.target(file), cx));
                }
            }
            if let Operation::SharedSkill { guards, .. } = &review.operation {
                for (id, _) in guards {
                    if let Some(file) = self.inventory.files.iter().find(|f| f.id == *id) {
                        body = body.child(self.note(self.target(file), cx));
                    }
                }
            }
            if !changes.is_empty() {
                body = body.child(self.note("Native settings can also affect the CLI and other clients. Running Sessions may keep their current access.", cx));
            }
        } else if matches!(review.operation, Operation::SignIn { .. }) {
            action = "Sign in";
        }
        body.child(
            row()
                .child(button("cancel", "Cancel", cx, |v, _, cx| {
                    v.review = None;
                    cx.notify();
                }))
                .child(button("confirm", action, cx, Self::confirm).primary()),
        )
    }
}

impl Render for Extensions {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (mut listed, mut access) = (Vec::new(), Vec::new());
        match self.open_list(cx) {
            Some(OpenList::Products(rows)) => {
                self.page = self.shown_page(rows.len());
                listed = rows;
            }
            Some(OpenList::Access(rows)) => {
                self.page = self.shown_page(rows.len());
                access = rows;
            }
            None => self.clamp_page(cx),
        }
        let p = Palette::current(cx);
        let browsing = !self.writing
            && !self.loading
            && self.review.is_none()
            && self.setup.is_none()
            && !matches!(self.results, Some(Results::Servers(_)));
        let footer = browsing
            && self.tab == Tab::Discover
            && self.detail.is_none()
            && self.waiting.is_none();
        let width = px(self.content_width());
        let mut body = column()
            .gap(px(24.))
            .w(width)
            .pt(px(12.))
            .pb(px(if footer { 0. } else { 32. }))
            .child(self.header(browsing, cx));
        if let Some(error) = &self.error {
            body = body.child(div().text_color(p.danger).child(error.clone()));
        }
        if let Some(notice) = &self.notice {
            body = body.child(div().text_color(p.success).child(notice.clone()));
        }
        if self.inventory.partial {
            body = body.child(div().text_color(p.warning).child(
                "Some local sources could not be read. Refresh before relying on this list.",
            ));
        }
        if self.writing {
            body = body.child(self.note("Applying your decision…", cx));
        } else if self.loading {
            body = body.child(self.note("Reading local extensions…", cx));
        } else if let Some(review) = &self.review {
            body = body.child(self.confirmation(review, cx));
        } else if let Some(setup) = &self.setup {
            body = body.child(self.setup_form(setup, cx));
        } else if let Some(Results::Servers(report)) = &self.results {
            body = body.child(self.server_results(report, cx));
        } else {
            body = body.child(self.tabs(cx));
            if let Some(waiting) = self.waiting {
                body = body.child(row().child(waiting).child(button(
                    "cancel-read",
                    "Cancel",
                    cx,
                    |view, _, cx| {
                        view.lookup = None;
                        view.waiting = None;
                        cx.notify();
                    },
                )));
            } else {
                if let Some(proposal) = &self.proposal {
                    body = body.child(self.request_card(proposal, cx));
                }
                if let Some(product) = self.detail.and_then(|i| self.products.get(i)) {
                    body = body.child(self.details(product, access, cx));
                } else {
                    body = body.child(match self.tab {
                        Tab::Discover => self.discover(cx),
                        Tab::Installed => self.installed(listed, cx),
                        Tab::Updates => self.updates(cx),
                        Tab::Market => self.market(cx),
                        Tab::Add => self.add(cx),
                    });
                }
            }
        }
        let scroll_id = format!(
            "extensions-{}-{}-{}-{}-{}",
            self.tab as u8,
            self.page,
            self.detail.is_some(),
            self.setup.is_some(),
            self.review.is_some()
        );
        div()
            .track_focus(&self.focus)
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .bg(crate::appearance::page(cx))
            .text_color(p.foreground)
            .text_size(px(p.ui_size))
            .font_weight(FontWeight::NORMAL)
            .child(
                div()
                    .id(scroll_id)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(div().flex().justify_center().w_full().child(body)),
            )
            .when(footer, |root| {
                root.child(
                    div()
                        .flex()
                        .flex_none()
                        .justify_center()
                        .w_full()
                        .pt(px(12.))
                        .pb(px(if window.viewport_size().height >= px(840.) {
                            46.
                        } else {
                            12.
                        }))
                        .child(div().w(width).child(self.ask(cx))),
                )
            })
    }
}
