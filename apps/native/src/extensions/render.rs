use super::access::Access;
use super::*;
use gpui::{Div, ElementId, FontWeight, Hsla, Role, SharedString, Stateful, Svg, div, px, svg};
use gpui_component::{
    Disableable, Icon, Sizable,
    button::{Button, ButtonVariants},
    input::Input,
    scroll::ScrollableElement,
};

pub(super) const PAGE: usize = 24;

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

/// An approved glyph for a button that takes an icon.
pub(super) fn named(name: &str) -> Icon {
    Icon::empty().path(format!("icons/{name}.svg"))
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
        if let Some(product) = self.detail.and_then(|index| self.products.get(index)) {
            return Some(self.access(product).len());
        }
        Some(match self.tab {
            Tab::Discover => 0,
            Tab::Installed => 0,
            Tab::Updates => {
                let query = self.query(cx);
                self.inventory
                    .comparisons
                    .iter()
                    .filter(|record| record.name.to_lowercase().contains(&query))
                    .count()
            }
        })
    }

    /// Persist the clamped page so a later regrowth cannot reopen a page that
    /// the current list made unreachable.
    pub(super) fn clamp_page(&mut self, cx: &Context<Self>) {
        if let Some(count) = self.current_count(cx) {
            self.page = self.shown_page(count);
        }
    }

    pub(super) fn installed_query(&self, cx: &Context<Self>) -> String {
        let search = self.installed_search.read(cx).value();
        search.trim().to_lowercase()
    }

    /// The long lists of this page. One frame builds its list once, for the
    /// number of pages and for the rows.
    fn open_list(&self, cx: &Context<Self>) -> Option<OpenList> {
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
        self.page_controls(count, self.shown_page(count), |v, n| v.page = n, cx)
    }

    pub(super) fn page_controls(
        &self,
        count: usize,
        page: usize,
        set: fn(&mut Self, usize),
        cx: &Context<Self>,
    ) -> Div {
        let mut bar = row();
        if count > PAGE {
            if page > 0 {
                bar = bar.child(button("previous", "Previous", cx, move |v, _, cx| {
                    set(v, page - 1);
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
                    set(v, page + 1);
                    cx.notify();
                }));
            }
        }
        bar
    }

    pub(super) fn ask_prompt(&self, cx: &Context<Self>) -> String {
        if let Some(product) = self.detail.and_then(|i| self.products.get(i)) {
            format!("Change how {} is set up: ", product.name)
        } else if self.tab == Tab::Installed {
            "Change my extensions: ".into()
        } else {
            let query = self.search.read(cx).value();
            if query.trim().is_empty() {
                "Find and set up an extension that can ".into()
            } else {
                format!("Find and set up {}.", query.trim())
            }
        }
    }

    pub(super) fn ask(&self, cx: &Context<Self>) -> Div {
        let prompt = self.ask_prompt(cx);
        let p = Palette::current(cx);
        let (heading, about) = if self.tab == Tab::Discover {
            (
                "Not sure what you need?",
                "Describe the task. An agent can find an extension and ask before adding it.",
            )
        } else {
            (
                "Want to change your setup?",
                "Tell an agent, such as “Turn off Linear in Codex”. You approve each change.",
            )
        };
        let mut bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .p(px(16.))
            .rounded(px(12.))
            .bg(p.code);
        if self.content_width() >= 350. {
            bar = bar.child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .flex_1()
                    .line_height(px(20.))
                    .child(title(heading))
                    .when(self.content_width() >= 560., |text| {
                        text.child(div().text_color(p.muted).child(about))
                    }),
            );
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
        let search = browsing && self.detail.is_none() && self.waiting.is_none();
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
        {
            let busy = self.writing || self.loading;
            head = head.child(
                self.control(
                    "refresh",
                    "Refresh local extensions",
                    cx,
                    move |view, window, cx| {
                        if !busy {
                            view.notice = None;
                            view.error = None;
                            view.refresh(window, cx);
                        }
                    },
                )
                .size(px(28.))
                .hover(move |style| style.bg(p.hover))
                .rounded_full()
                .justify_center()
                .when(busy, |refresh| refresh.opacity(0.5))
                .child(mark("arrow-rotate-cw", 16., p.foreground)),
            );
        }
        if browsing {
            head = head.child(
                self.control("add", "Add", cx, |v, w, cx| v.start_adding(w, cx))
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
        ] {
            let selected = self.tab == tab;
            let mut item = self
                .control(name, name, cx, move |view, window, cx| {
                    view.switch_tab(tab, window, cx)
                })
                .rounded_full()
                .hover(move |style| style.bg(p.hover))
                .h(px(32.))
                .px(px(12.))
                .gap(px(6.))
                .text_color(if selected { p.foreground } else { p.muted })
                .font_weight(if selected {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .child(name);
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
        tabs.when(!self.inventory.markets.is_empty(), |tabs| {
            tabs.child(
                button(
                    "marketplaces",
                    "Plugin marketplaces",
                    cx,
                    |view, window, cx| {
                        if view.loading
                            || view.writing
                            || view.waiting.is_some()
                            || view.inventory.markets.is_empty()
                        {
                            return;
                        }
                        view.marketplace = true;
                        view.market_page = 0;
                        view.market_search
                            .update(cx, |input, cx| input.set_value("", window, cx));
                        cx.notify();
                    },
                )
                .outline()
                .rounded_full()
                .ml_auto()
                .disabled(self.loading || self.writing || self.waiting.is_some()),
            )
        })
    }

    pub(super) fn matches(
        &self,
        product: &Product,
        (file, entry): (usize, usize),
        query: &str,
    ) -> bool {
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
}

impl Extensions {
    pub(super) fn page_header(
        &self,
        browsing: bool,
        width: gpui::Pixels,
        cx: &Context<Self>,
    ) -> Div {
        let p = Palette::current(cx);
        let detail = self.detail.and_then(|i| self.products.get(i));
        let footer = browsing && self.tab == Tab::Discover && detail.is_none();
        let asking = self.dialog.is_some();
        let mut body = column()
            .gap(px(24.))
            .w(width)
            .pt(px(if detail.is_some() { 20. } else { 12. }))
            .pb(px(if footer { 0. } else { 32. }));
        body = if detail.is_some() {
            body.child(
                div().flex().ml(px(-8.)).child(
                    button("back", "Installed", cx, |view, window, cx| {
                        view.back(window, cx);
                    })
                    .icon(named("arrow-left"))
                    .text_color(p.muted),
                ),
            )
        } else {
            body.child(self.header(browsing, cx))
        };
        if let Some(error) = self.error.as_ref().filter(|_| !asking) {
            body = body.child(div().text_color(p.danger).child(error.clone()));
        }
        if let Some(notice) = &self.notice {
            body = body.child(div().child(notice.clone()));
        }
        if self.inventory.partial {
            body = body.child(
                div()
                    .text_color(p.muted)
                    .child("Some local sources could not be read."),
            );
        }
        if !browsing {
            body = body.child(self.note("Reading local extensions…", cx));
        } else {
            if detail.is_none() {
                body = body.child(self.tabs(cx));
            }
            if let Some(waiting) = self.waiting.filter(|_| !self.adding && !self.marketplace) {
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
            }
            if let Some(proposal) = &self.proposal {
                body = body.child(self.request_card(proposal, cx));
            }
        }
        body
    }
}

impl Render for Extensions {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (mut listed, mut access) = (Vec::new(), Vec::new());
        match self.open_list(cx) {
            Some(OpenList::Products(rows)) => listed = rows,
            Some(OpenList::Access(rows)) => {
                self.page = self.shown_page(rows.len());
                access = rows;
            }
            None => self.clamp_page(cx),
        }
        let p = Palette::current(cx);
        self.sync_dialog(window, cx);
        // Later reads keep what is on the page until they are done.
        let browsing = !self.loading || !self.products.is_empty();
        let detail = self.detail.and_then(|i| self.products.get(i));
        let footer = browsing && self.tab == Tab::Discover && detail.is_none();
        let width = px(if detail.is_some() {
            self.content_width().min(720.)
        } else {
            self.content_width()
        });
        let installed = browsing && detail.is_none() && self.tab == Tab::Installed;
        let scroll_id = format!(
            "extensions-{}-{}-{:?}",
            self.tab as u8, self.page, self.detail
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
            .child(if installed {
                self.installed(listed, window, cx)
            } else {
                let mut body = self.page_header(browsing, width, cx);
                if browsing {
                    body = body.child(if let Some(product) = detail {
                        self.details(product, access, cx)
                    } else if self.tab == Tab::Discover {
                        self.discover(cx)
                    } else {
                        self.updates(cx)
                    });
                }
                div()
                    .flex_1()
                    .min_h_0()
                    .child(div().flex().justify_center().w_full().child(body))
                    .overflow_y_scrollbar()
                    .id(scroll_id)
                    .into_any_element()
            })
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
