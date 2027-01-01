//! Adding an extension and confirming a change happen over the page, as in the
//! beta. The state stays with the page, and one dialog shows whatever is open.
use super::{
    access::label,
    library::kind_name,
    operations::accepts_servers,
    render::{button, column, mark, named, title},
    *,
};
use bytebite_code_provider::extensions::{endpoint, valid_server};
use gpui::{Anchor, Div, FontWeight, WeakEntity, div, px};
use gpui_component::{
    Disableable, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    dialog::DialogId,
    input::Input,
    menu::{DropdownMenu, PopupMenuItem},
    scroll::ScrollableElement,
};

/// The content of the dialog. It closes itself once the page has nothing to ask.
struct Flow {
    owner: WeakEntity<Extensions>,
    height: std::rc::Rc<std::cell::Cell<gpui::Pixels>>,
    _watch: gpui::Subscription,
}

impl Render for Flow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(cx);
        let height = window.viewport_size().height * (11. / 12.) - px(48.);
        let body = self
            .owner
            .update(cx, |view, cx| view.dialog_body(cx))
            .ok()
            .flatten();
        // What was asked is gone before the dialog has faded, so it keeps its size.
        let Some(body) = body else {
            return div().h(self.height.get());
        };
        let shown = self.height.clone();
        let content = div()
            // The bar stands in the dialog's own padding.
            .mr(px(-16.))
            .pr(px(16.))
            .max_h(height)
            .text_size(px(p.ui_size))
            .line_height(px(20.))
            .text_color(p.foreground)
            .child(body)
            .overflow_y_scrollbar();
        div()
            .flex()
            .flex_col()
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(bounds) = bounds.first() {
                    shown.set(bounds.size.height);
                }
            })
            .child(content)
    }
}

/// `https://mcp.example.com/mcp` as a server with a name of its own.
fn pasted(text: &str) -> Option<(String, String)> {
    let url = text.trim();
    let host = url.strip_prefix("https://")?.split(['/', ':']).next()?;
    if host.is_empty() || host.trim_start_matches("www.") == "github.com" {
        return None;
    }
    let short = ["mcp.", "api.", "www."]
        .iter()
        .find_map(|prefix| host.strip_prefix(prefix))
        .unwrap_or(host);
    let id = short
        .chars()
        .take(40)
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect::<String>();
    valid_server(&id, url).then(|| (host.to_owned(), id))
}

/// `owner/repository`, also as a GitHub link.
fn repository(text: &str) -> bool {
    let text = text.trim().trim_end_matches('/');
    let path = text.strip_prefix("https://").map_or(Some(text), |link| {
        link.trim_start_matches("www.").strip_prefix("github.com/")
    });
    path.is_some_and(|path| {
        let mut parts = path.split('/');
        let named = |part: Option<&str>| {
            part.is_some_and(|part| {
                !part.is_empty()
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            })
        };
        named(parts.next()) && named(parts.next()) && parts.next().is_none()
    })
}

fn heading(text: impl Into<String>, about: Option<String>, p: Palette) -> Div {
    column()
        .gap(px(6.))
        .pr(px(24.))
        .child(title(text))
        .children(
            about
                .filter(|about| !about.is_empty())
                .map(|about| div().text_color(p.muted).child(about)),
        )
}

fn footer() -> Div {
    div().flex().flex_wrap().justify_end().gap(px(8.))
}

impl Extensions {
    fn asks(&self) -> bool {
        self.visible
            && (self.marketplace
                || self.adding
                || self.setup.is_some()
                || self.review.is_some()
                || self.applying.is_some()
                || matches!(self.results, Some(Results::Servers(_))))
    }

    /// Opens the dialog after the frame in which something needs one.
    pub(super) fn sync_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.asks() || self.dialog.is_some() {
            return;
        }
        let view = cx.entity();
        window.defer(cx, move |window, cx| {
            view.update(cx, |view, cx| view.open_flow(window, cx));
        });
    }

    fn open_flow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.asks() || self.dialog.is_some() || window.has_active_prompt() {
            return;
        }
        let owner = cx.entity();
        let flow = cx.new(|cx| Flow {
            owner: owner.downgrade(),
            height: Default::default(),
            _watch: cx.observe_in(&owner, window, |_, owner, window, cx| {
                cx.notify();
                owner.update(cx, |view, cx| {
                    if !view.asks()
                        && let Some(id) = view.dialog.take()
                    {
                        window.close_dialog_by_id(id, cx);
                    }
                });
            }),
        });
        let typing = std::cell::Cell::new(self.adding);
        let width = if self.marketplace { 672. } else { 512. };
        let owner = owner.downgrade();
        let id = window.open_dialog(cx, move |dialog, window, cx| {
            let p = Palette::current(cx);
            if typing.replace(false) {
                let _ = owner.update(cx, |view, cx| {
                    view.source.update(cx, |input, cx| input.focus(window, cx));
                });
            }
            let (cancel, close) = (owner.clone(), owner.clone());
            dialog
                .centered()
                .w(px(width))
                .bg(p.popover)
                .p(px(24.))
                .rounded(px(16.))
                .on_ok(|_, _, _| false)
                // A change that has started cannot be called back.
                .on_cancel(move |_, _, cx| {
                    cancel
                        .read_with(cx, |view, _| view.applying.is_none())
                        .unwrap_or(true)
                })
                .on_close(move |_, window, cx| {
                    let _ = close.update(cx, |view, cx| {
                        if view.dialog.take().is_some() {
                            view.dismiss(window, cx);
                        }
                    });
                })
                .child(flow.clone())
        });
        self.dialog = Some(id);
    }

    /// Leaves everything the dialog was about.
    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.review = None;
        self.setup = None;
        if self.adding || self.marketplace {
            self.lookup = None;
            self.waiting = None;
        }
        self.adding = false;
        self.marketplace = false;
        self.results = None;
        self.error = None;
        self.change_page(window, cx);
    }

    pub(super) fn start_adding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.adding = true;
        self.notice = None;
        self.error = None;
        self.results = None;
        self.source
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn dialog_body(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let p = Palette::current(cx);
        let body = if let Some(review) = &self.applying {
            self.confirmation(review, true, cx)
        } else if let Some(review) = &self.review {
            self.confirmation(review, false, cx)
        } else if let Some(setup) = &self.setup {
            self.setup_form(setup, cx)
        } else if let Some(Results::Servers(report)) = &self.results {
            self.server_results(report, cx)
        } else if self.marketplace {
            self.market(cx)
        } else if self.adding {
            self.add(cx)
        } else {
            return None;
        };
        Some(
            body.children(
                self.error
                    .as_ref()
                    .map(|error| div().text_color(p.danger).child(error.clone())),
            ),
        )
    }

    fn confirmation(&self, review: &Review, pending: bool, cx: &Context<Self>) -> Div {
        let p = Palette::current(cx);
        let product = self.detail.and_then(|index| self.products.get(index));
        let mut places = column().gap(px(8.)).p(px(12.)).rounded(px(12.)).bg(p.code);
        let mut action = "Confirm";
        let mut danger = false;
        if let Operation::Edit(changes, _) | Operation::SharedSkill { changes, .. } =
            &review.operation
        {
            action = match changes.first().map(|change| &change.edit) {
                Some(ExtensionEdit::RemoveServer { .. } | ExtensionEdit::RemoveSkill { .. }) => {
                    danger = true;
                    "Remove"
                }
                Some(ExtensionEdit::AddServer { .. } | ExtensionEdit::CopyServer { .. }) => "Add",
                Some(_) => "Apply change",
                None => "Confirm",
            };
            let guards: &[(String, String)] = match &review.operation {
                Operation::SharedSkill { guards, .. } => guards,
                _ => &[],
            };
            for id in changes
                .iter()
                .map(|change| &change.id)
                .chain(guards.iter().map(|(id, _)| id))
            {
                if let Some(file) = self.inventory.files.iter().find(|f| &f.id == id) {
                    places = places.child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(self.target(file)),
                    );
                }
            }
        } else if matches!(review.operation, Operation::SignIn { .. }) {
            action = "Sign in";
        } else if matches!(
            review.operation,
            Operation::Folder(_) | Operation::Download { .. }
        ) {
            action = "Add";
        }
        places = places.children((!review.note.is_empty()).then(|| review.note.clone()));
        if matches!(
            &review.operation,
            Operation::Edit(changes, _) | Operation::SharedSkill { changes, .. }
                if !changes.is_empty()
        ) {
            places = places.child(
                div()
                    .text_color(p.muted)
                    .child("This also affects the CLI and other clients. Open sessions keep their current setup until the harness restarts."),
            );
        }
        let confirm = Button::new("confirm")
            .label(if pending { "Saving…" } else { action })
            .disabled(pending || self.loading || self.writing)
            .on_click(cx.listener(|view, _, window, cx| {
                if view.visible {
                    view.confirm(window, cx);
                }
            }));
        column()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .pr(px(24.))
                    .children(product.map(|product| self.product_art(product, false, cx)))
                    .child(title(review.title.clone())),
            )
            .child(places)
            .child(
                footer()
                    .child(
                        Button::new("cancel")
                            .outline()
                            .label("Cancel")
                            .disabled(pending)
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.review = None;
                                cx.notify();
                            })),
                    )
                    .child(if danger {
                        confirm.danger()
                    } else {
                        confirm.primary()
                    }),
            )
    }

    /// The configurations that can take the server, in the project chosen for it.
    fn destinations<'a>(&'a self, setup: &'a Setup) -> impl Iterator<Item = &'a ExtensionFile> {
        self.inventory
            .files
            .iter()
            .filter(|file| accepts_servers(file) && file.project_id == setup.project)
    }

    pub(super) fn choose_project(&mut self, project: Option<String>, cx: &mut Context<Self>) {
        let Some(mut setup) = self.setup.take() else {
            return;
        };
        setup.project = project;
        setup.selected = self.free(&setup);
        self.setup = Some(setup);
        cx.notify();
    }

    /// Every destination that does not have the server yet.
    pub(super) fn free(&self, setup: &Setup) -> BTreeSet<String> {
        let key = endpoint(&setup.url);
        self.destinations(setup)
            .filter(|file| !file.entries.iter().any(|entry| entry.endpoint == key))
            .map(|file| file.id.clone())
            .collect()
    }

    fn setup_form(&self, setup: &Setup, cx: &Context<Self>) -> Div {
        let p = Palette::current(cx);
        let listing = discovery::listed_address(&setup.url);
        let naming = listing.is_none() && setup.proposal.is_none();
        let name = if naming {
            self.name.read(cx).value().trim().to_owned()
        } else {
            setup.name.clone()
        };
        let valid = valid_server(&name, &setup.url) && name.len() <= 40;
        let service = listing.as_ref().map(|listing| listing.id);
        let about = listing.as_ref().map_or_else(
            || "Choose where this server is available.".to_owned(),
            |listing| listing.description.to_owned(),
        );
        let shown = listing
            .as_ref()
            .map_or(setup.name.as_str(), |listing| listing.name);
        let mut body = column()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(catalog::artwork(
                        service,
                        ExtensionKind::McpServer,
                        false,
                        p,
                    ))
                    .child(heading(format!("Add {shown}"), Some(about), p).flex_1()),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap(px(8.))
                    .text_color(p.muted)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .when(listing.is_some(), |line| {
                                line.child(mark("shield-check", 14., p.muted))
                            })
                            .child(if listing.is_some() {
                                "Verified address"
                            } else {
                                "Not reviewed by ByteBite"
                            }),
                    )
                    .child(setup.url.clone()),
            );
        if naming {
            body = body
                .child(
                    column()
                        .gap(px(6.))
                        .child(title("Server name"))
                        .child(Input::new(&self.name).aria_label("Server name")),
                )
                .children((!valid).then(|| {
                    div().text_color(p.danger).child(
                        "Use an unreserved name with letters, numbers, hyphens or underscores.",
                    )
                }));
        }
        let projects = self
            .scope
            .projects
            .iter()
            .filter(|project| {
                self.inventory.files.iter().any(|file| {
                    accepts_servers(file) && file.project_id.as_ref() == Some(&project.id)
                })
            })
            .map(|project| (Some(project.id.clone()), project.name.clone()))
            .collect::<Vec<_>>();
        let chosen = projects
            .iter()
            .find(|(id, _)| id == &setup.project)
            .map_or("All projects".to_owned(), |(_, name)| name.clone());
        if setup.proposal.is_none() && !projects.is_empty() {
            let weak = cx.weak_entity();
            let selected = setup.project.clone();
            let label = chosen.clone();
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child("Use in")
                    .child(
                        Button::new("setup-project")
                            .small()
                            .outline()
                            .w(px(224.))
                            .accessibility_label(format!("Use in: {chosen}"))
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .font_weight(FontWeight::NORMAL)
                                    .child(div().min_w_0().truncate().child(label))
                                    .child(mark("chevron-down-md", 16., p.muted)),
                            )
                            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                                menu = menu.max_h(px(320.)).scrollable(true);
                                let all = (None, "All projects".to_owned());
                                for (id, name) in std::iter::once(all).chain(projects.clone()) {
                                    let weak = weak.clone();
                                    menu = menu.item(
                                        PopupMenuItem::new(name).checked(id == selected).on_click(
                                            move |_, _, cx| {
                                                let id = id.clone();
                                                let _ = weak.update(cx, |view, cx| {
                                                    view.choose_project(id, cx)
                                                });
                                            },
                                        ),
                                    );
                                }
                                menu
                            }),
                    ),
            );
        }
        let key = endpoint(&setup.url);
        // A request can name profiles and keeps its own selection.
        let targets = self.destinations(setup).collect::<Vec<_>>();
        let count = targets.len();
        let list = div()
            .flex()
            .flex_col()
            .children(targets.iter().enumerate().map(|(index, file)| {
                let id = file.id.clone();
                let installed = file.entries.iter().any(|entry| entry.endpoint == key);
                let names = file
                    .instances
                    .iter()
                    .map(|id| self.profile(id))
                    .collect::<Vec<_>>()
                    .join(", ");
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .min_h(px(44.))
                    .gap(px(12.))
                    .when(index + 1 < count, |line| {
                        line.border_b_1().border_color(p.border)
                    })
                    .child(
                        Checkbox::new(("dest", index))
                            .accessibility_label(names.clone())
                            .checked(installed || setup.selected.contains(&id))
                            .disabled(installed)
                            .on_change(cx.listener(move |v, on: &bool, _, cx| {
                                if let Some(setup) = &mut v.setup {
                                    if *on {
                                        setup.selected.insert(id.clone());
                                    } else {
                                        setup.selected.remove(&id);
                                    }
                                }
                                cx.notify();
                            })),
                    )
                    .children(
                        file.instances
                            .iter()
                            .map(|id| self.harness_mark(id, 16., cx)),
                    )
                    .child(names)
                    .child(div().ml_auto().text_color(p.muted).child(if installed {
                        "Already added".to_owned()
                    } else {
                        file.source.clone()
                    }))
            }));
        body = body.child(list);
        if count == 0 {
            body = body.child(
                div()
                    .text_color(p.muted)
                    .child("No harness configuration can be changed here."),
            );
        }
        if setup.project.is_some() {
            body = body.child(div().text_color(p.muted).child(
                "Saved in the project folder. Git can share these files with other people.",
            ));
        }
        if listing.is_none() {
            body = body.child(div().text_color(p.warning).child(
                "Only add this if you trust its publisher. It can receive what an agent sends to its tools.",
            ));
        }
        let mut picked = targets
            .iter()
            .filter(|file| setup.selected.contains(&file.id));
        let add = match (picked.next(), setup.selected.len()) {
            (None, _) => "Add".to_owned(),
            (Some(file), 1) => format!(
                "Add to {}",
                file.instances
                    .iter()
                    .map(|id| self.profile(id))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            (Some(_), count) => format!("Add to {count} harnesses"),
        };
        body.child(
            footer()
                .child(
                    Button::new("cancel-setup")
                        .outline()
                        .label(if self.adding { "Back" } else { "Cancel" })
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.setup = None;
                            v.error = None;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("review-server")
                        .primary()
                        .label(add)
                        .disabled(
                            !valid || setup.selected.is_empty() || self.loading || self.writing,
                        )
                        .on_click(cx.listener(move |v, _, window, cx| {
                            if !v.visible {
                                return;
                            }
                            if let Some(setup) = &mut v.setup {
                                setup.name = name.clone();
                            }
                            // The form already shows every place and the warning.
                            v.review_setup(cx);
                            v.confirm(window, cx);
                        })),
                ),
        )
    }

    /// One press leads to the choice of harnesses.
    fn suggestion(
        &self,
        name: String,
        service: Option<&str>,
        about: String,
        setup: (String, String),
        cx: &Context<Self>,
    ) -> Div {
        let p = Palette::current(cx);
        let verified = service.is_some();
        div().child(
            self.control(
                format!("suggest-{}-{name}", setup.1),
                format!("Set up {name}"),
                cx,
                move |view, window, cx| {
                    let (id, url) = setup.clone();
                    view.name
                        .update(cx, |input, cx| input.set_value(id.clone(), window, cx));
                    view.setup_server(id, url, None, cx);
                },
            )
            .w_full()
            .min_h(px(56.))
            .gap(px(12.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(8.))
            .hover(move |style| style.bg(p.hover))
            .child(catalog::artwork(
                service,
                ExtensionKind::McpServer,
                false,
                p,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(title(name).truncate())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_color(p.muted)
                            .when(verified, |line| {
                                line.child(mark("shield-check", 16., p.muted))
                            })
                            .child(div().min_w_0().truncate().child(about)),
                    ),
            ),
        )
    }

    fn add(&self, cx: &Context<Self>) -> Div {
        let p = Palette::current(cx);
        let typed = self.source.read(cx).value().trim().to_owned();
        let link = pasted(&typed);
        let skills = repository(&typed);
        let mut body = column()
            .gap(px(16.))
            .child(heading(
                "Add extension",
                Some("Enter a server’s name or link, or a GitHub repository with Skills.".into()),
                p,
            ))
            .child(
                column()
                    .gap(px(6.))
                    .child(title("Name or link"))
                    .child(Input::new(&self.source).aria_label("Name or link")),
            );
        let mut list = column().gap(px(4.));
        let mut found = 0;
        if let Some((name, id)) = &link {
            let known = discovery::listed_address(&typed);
            let (name, service, id) = match &known {
                Some(listing) => (listing.name.to_owned(), Some(listing.id), listing.id.into()),
                None => (name.clone(), None, id.clone()),
            };
            let about = if known.is_some() {
                "MCP server · Verified address"
            } else {
                "MCP server · Not reviewed by ByteBite"
            };
            found += 1;
            list =
                list.child(self.suggestion(name, service, about.into(), (id, typed.clone()), cx));
        } else if !typed.is_empty() {
            let needle = typed.to_lowercase();
            for (id, name, about, url) in discovery::DIRECTORY {
                if format!(
                    "{id} {name} {about} {}",
                    kind_name(ExtensionKind::McpServer)
                )
                .to_lowercase()
                .contains(&needle)
                {
                    found += 1;
                    list = list.child(self.suggestion(
                        (*name).into(),
                        Some(id),
                        "MCP server · Verified address".into(),
                        ((*id).into(), (*url).into()),
                        cx,
                    ));
                }
            }
        }
        let searched = matches!(self.results, Some(Results::Registry(_)));
        if !typed.is_empty() && found == 0 && !skills && !searched && self.waiting.is_none() {
            let hint = if typed.contains("github.com") {
                "Use a link to a repository, such as github.com/owner/repository."
            } else if typed.starts_with("http") {
                "Use an HTTPS link without credentials, query parameters or fragments."
            } else {
                "Not in the reviewed list. Paste its link or search the registry."
            };
            list = list.child(div().px(px(8.)).py(px(12.)).text_color(p.muted).child(hint));
        }
        if !typed.is_empty() {
            body = body.child(list);
        }
        if let Some(waiting) = self.waiting {
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(mark("clock", 16., p.muted))
                    .child(div().flex_1().text_color(p.muted).child(waiting))
                    .child(button("cancel-read", "Cancel", cx, |view, _, cx| {
                        view.lookup = None;
                        view.waiting = None;
                        cx.notify();
                    })),
            );
        } else if !typed.is_empty() && !cfg!(feature = "acceptance") {
            if skills {
                body = body.child(
                    div().flex().child(
                        button("github", "Find Skills on GitHub", cx, |view, window, cx| {
                            let text = view.source.read(cx).value().trim().to_owned();
                            view.request(
                                "Reading GitHub repository…",
                                sources::find_repository_skills(text),
                                |view, results| view.results = Some(Results::Skills(results)),
                                window,
                                cx,
                            );
                        })
                        .icon(named("search")),
                    ),
                );
            } else if link.is_none() && !typed.starts_with("http") {
                body = body.child(
                    div().flex().child(
                        button("registry", "Search MCP Registry", cx, |view, window, cx| {
                            let text = view.source.read(cx).value().trim().to_owned();
                            if text.contains(['?', '#', '@', '/']) {
                                view.error =
                                    Some("Search the registry with a server name only.".into());
                                cx.notify();
                                return;
                            }
                            view.request(
                                "Searching MCP Registry…",
                                sources::search_server_registry(text),
                                |view, results| view.results = Some(Results::Registry(results)),
                                window,
                                cx,
                            );
                        })
                        .icon(named("search")),
                    ),
                );
            }
        }
        body = body.children(self.found(cx));
        let prompt = if typed.is_empty() {
            "Find and set up an extension that can ".to_owned()
        } else {
            format!("Find and set up {typed}.")
        };
        body.child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .when(!skills, |line| {
                    line.child(
                        Button::new("ask-add")
                            .ghost()
                            .label("Ask an agent")
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.dismiss(window, cx);
                                cx.emit(ExtensionsEvent::Ask(prompt.clone()));
                            })),
                    )
                })
                .child(div().flex_1())
                .child(
                    Button::new("folder")
                        .outline()
                        .icon(named("folder"))
                        .label("Choose a Skill folder")
                        .on_click(cx.listener(|view, _, window, cx| {
                            if view.visible {
                                view.choose_folder(window, cx);
                            }
                        })),
                ),
        )
    }

    /// What the registry or a repository answered.
    fn found(&self, cx: &Context<Self>) -> Option<Div> {
        let p = Palette::current(cx);
        match &self.results {
            Some(Results::Registry(found)) => {
                let mut list = column().gap(px(4.)).child(
                    div().text_color(p.muted).child(format!(
                        "{} servers · {} unsupported. The registry checked these publisher namespaces. ByteBite has not reviewed the servers.",
                        found.servers.len(),
                        found.unsupported
                    )),
                );
                for server in &found.servers {
                    let id = label(&server.name)
                        .chars()
                        .take(40)
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                        .collect::<String>();
                    list = list.child(self.suggestion(
                        server.name.clone(),
                        None,
                        format!("{} · {}", server.publisher, server.description),
                        (id, server.url.clone()),
                        cx,
                    ));
                }
                Some(list)
            }
            Some(Results::Skills(found)) => {
                let mut list =
                    column()
                        .gap(px(4.))
                        .child(div().text_color(p.muted).child(format!(
                            "{} Skills · {}",
                            found.skills.len(),
                            found.repository
                        )));
                for (index, skill) in found.skills.iter().enumerate() {
                    let review = Review {
                        title: format!("Add {} to the library?", skill.name),
                        note: format!(
                            "{} · {}\n{}\nOnly add Skills from authors you trust. This downloads the files at the listed commit without running them or granting access.",
                            found.repository, skill.path, found.commit
                        ),
                        operation: Operation::Download {
                            repository: found.repository.clone(),
                            commit: found.commit.clone(),
                            path: skill.path.clone(),
                        },
                    };
                    list = list.child(
                        self.control(
                            format!("skill-{index}"),
                            format!("Add {}", skill.name),
                            cx,
                            move |view, _, cx| view.prepare(review.clone(), cx),
                        )
                        .w_full()
                        .min_h(px(56.))
                        .gap(px(12.))
                        .px(px(8.))
                        .rounded(px(8.))
                        .hover(move |style| style.bg(p.hover))
                        .child(catalog::artwork(None, ExtensionKind::Skill, false, p))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .child(title(skill.name.clone()).truncate())
                                .child(
                                    div()
                                        .truncate()
                                        .text_color(p.muted)
                                        .child(skill.path.clone()),
                                ),
                        ),
                    );
                }
                Some(list)
            }
            _ => None,
        }
    }
}

pub(super) type Open = Option<DialogId>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_text_is_a_link_a_repository_or_a_name() {
        assert_eq!(
            pasted(" https://mcp.example.com/v1 "),
            Some(("mcp.example.com".into(), "example-com".into()))
        );
        for text in [
            "https://github.com/owner/skills",
            "http://example.com",
            "https://user:key@example.com",
            "linear",
        ] {
            assert_eq!(pasted(text), None, "{text}");
        }
        assert!(repository("owner/skills") && repository("https://github.com/owner/skills/"));
        assert!(!repository("linear") && !repository("https://example.com/owner/skills"));
    }
}
