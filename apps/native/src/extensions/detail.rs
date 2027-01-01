//! Installed as the beta draws it: one list of rows, and a page for each
//! extension with a switch for every harness.
use super::{
    access::{Access, Part},
    catalog::artwork,
    library::{kind_name, kind_order},
    operations::accepts_servers,
    render::{button, column, mark, named, row, title},
    *,
};
use crate::tooltip::Tooltip;
use crate::{appearance::Appearance, preferences::SettingsSwitch, provider_mark::provider_mark};
use gpui::{Anchor, AnyElement, Div, FontWeight, div, px};
use gpui_component::{
    Disableable, Sizable,
    button::Button,
    menu::{DropdownMenu, PopupMenuItem},
};

/// "A, B and C"
fn joined(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

impl Extensions {
    /// The driver behind an instance, as the provider marks name it.
    fn driver(&self, id: &str) -> String {
        let profile = self
            .scope
            .profiles
            .iter()
            .find(|p| p.provider_instance == id);
        match (profile, id) {
            (Some(profile), _) => format!("{:?}", profile.driver).to_lowercase(),
            (None, "default") => "codex".into(),
            (None, id) => id.to_owned(),
        }
    }

    pub(super) fn harness_mark(&self, id: &str, size: f32, cx: &gpui::App) -> AnyElement {
        let p = Palette::current(cx);
        let colors = cx.global::<Appearance>().preferences.provider_colors;
        let driver = self.driver(id);
        if matches!(
            driver.as_str(),
            "codex" | "claude" | "claude-code" | "opencode" | "antigravity"
        ) {
            provider_mark(&driver, colors, p)
                .size(px(size))
                .into_any_element()
        } else {
            mark("terminal", size - 4., p.muted).into_any_element()
        }
    }

    pub(super) fn product_art(&self, product: &Product, large: bool, cx: &gpui::App) -> Div {
        let service = self
            .items(product)
            .find_map(|(_, entry)| entry.service.as_deref());
        artwork(service, product.kind, large, Palette::current(cx))
    }

    pub(super) fn access_switch(
        &self,
        id: impl Into<gpui::ElementId>,
        label: String,
        on: bool,
        change: Option<Review>,
        direct: bool,
        cx: &Context<Self>,
    ) -> Div {
        let busy = self.writing || self.loading || self.waiting.is_some();
        let motion = cx.global::<Appearance>().preferences.motion;
        let enabled = change.is_some() && !busy;
        let view = cx.weak_entity();
        // The row below the switch has a press of its own.
        div()
            .flex_none()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                SettingsSwitch::new(id, label, on, motion)
                    .disabled(!enabled)
                    .on_change(move |_, window, cx| {
                        let Some(review) = change.clone() else {
                            return;
                        };
                        let _ = view.update(cx, |view, cx| {
                            if !view.visible {
                                return;
                            }
                            if direct {
                                view.apply(review, window, cx);
                            } else {
                                view.prepare(review, cx);
                            }
                        });
                    }),
            )
    }

    fn installed_header(&self, count: usize, cx: &Context<Self>) -> Div {
        let p = Palette::current(cx);
        let search = self.installed_search.read(cx).value();
        let mut body = column().gap(px(16.)).child(self.filters(cx));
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
        if count == 0 {
            return body
                .child(div().py(px(64.)).text_center().text_color(p.muted).child(
                    if self.products.is_empty() {
                        "No extensions found in supported local sources."
                    } else {
                        "No matching installed extensions"
                    },
                ))
                .child(self.ask(cx));
        }
        body
    }

    pub(super) fn installed(
        &self,
        listed: Vec<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use gpui_component::scroll::ScrollableElement as _;
        let width = px(self.content_width());
        let query = self.installed_query(cx);
        let count = listed.len();
        let length = if count == 0 { 1 } else { count + 2 };
        let state = window
            .use_keyed_state("installed-rows", cx, |_, _| {
                gpui::ListState::new(length, gpui::ListAlignment::Top, px(200.))
                    .with_uniform_item_height(px(73.))
            })
            .read(cx)
            .clone();
        if state.item_count() != length {
            state.reset_with_uniform_height(length, px(73.));
        }
        let mut totals = [0usize; 3];
        for &index in &listed {
            totals[kind_order(self.products[index].kind)] += 1;
        }
        let owner = cx.weak_entity();
        let rows = gpui::list(state.clone(), move |at, _, cx| {
            owner
                .update(cx, |view, cx| {
                    let body = if at == 0 {
                        view.page_header(true, width, cx)
                            .pb(px(16.))
                            .child(view.installed_header(count, cx))
                    } else if at > count {
                        column()
                            .w(width)
                            .pt(px(16.))
                            .pb(px(32.))
                            .child(view.ask(cx))
                    } else {
                        let index = listed[at - 1];
                        let kind = view.products[index].kind;
                        let first = at == 1 || view.products[listed[at - 2]].kind != kind;
                        let last = at == count || view.products[listed[at]].kind != kind;
                        let mut row = column().gap(px(4.)).w(width);
                        if first {
                            let p = Palette::current(cx);
                            row = row.pt(px(if at == 1 { 0. } else { 24. })).child(
                                div()
                                    .flex()
                                    .items_end()
                                    .gap(px(8.))
                                    .line_height(px(24.))
                                    .child(
                                        title(format!("{}s", kind_name(kind)))
                                            .text_size(px(p.ui_size + 1.)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px((p.ui_size - 2.).max(10.)))
                                            .text_color(p.muted)
                                            .child(totals[kind_order(kind)].to_string()),
                                    ),
                            );
                        }
                        row.child(view.installed_row(index, last, &query, cx))
                    };
                    div()
                        .flex()
                        .justify_center()
                        .w_full()
                        .child(body)
                        .into_any_element()
                })
                .unwrap_or_else(|_| div().into_any_element())
        });
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(rows.size_full())
            .vertical_scrollbar(&state)
            .into_any_element()
    }

    fn installed_row(&self, index: usize, last: bool, query: &str, cx: &Context<Self>) -> Div {
        let p = Palette::current(cx);
        let small = px((p.ui_size - 2.).max(10.));
        let product = &self.products[index];
        let chosen = |id: &&String| self.filter.harness.as_ref().is_none_or(|own| own == *id);
        let matched = product
            .entries
            .iter()
            .filter(|&&entry| self.matches(product, entry, query))
            .map(|&(f, e)| {
                let file = &self.inventory.files[f];
                (file, &file.entries[e])
            })
            .collect::<Vec<_>>();
        let off = |file: &ExtensionFile, entry: &LocalExtension| {
            entry.enabled == Some(false)
                || (entry.kind == ExtensionKind::McpServer
                    && file.project_id.is_some()
                    && self.blocked(file, &entry.name))
        };
        // A shared Skill folder can be off for one of its readers alone.
        let skill_off = |id: &String| {
            product.kind == ExtensionKind::Skill
                && matched.iter().all(|(_, entry)| self.skill_off(id, entry))
        };
        let readers = matched
            .iter()
            .filter(|(file, entry)| !off(file, entry))
            .flat_map(|(file, _)| &file.instances)
            .filter(chosen)
            .filter(|id| !skill_off(id))
            .collect::<BTreeSet<_>>();
        let names = readers
            .iter()
            .map(|id| self.profile(id))
            .collect::<Vec<_>>();
        let scope = if names.is_empty() {
            "Off".to_owned()
        } else {
            format!("On in {}", joined(&names))
        };
        // Servers and shared Skills are one row for every place that has them.
        let single = match matched.as_slice() {
            [(file, entry)]
                if product.kind == ExtensionKind::Plugin
                    || (product.kind == ExtensionKind::Skill && file.project_id.is_some()) =>
            {
                Some((*file, *entry))
            }
            _ => None,
        };
        let description = if let Some((file, entry)) = single {
            let project = file.project_id.is_some();
            [
                Some(if project {
                    self.project_label(file)
                } else {
                    "Profile"
                }),
                Some(file.source.as_str()),
                entry.version.as_deref(),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
        } else {
            matched
                .iter()
                .find_map(|(_, entry)| discovery::listed_name(entry.service.as_deref()?))
                .map_or_else(|| scope.clone(), |listing| listing.description.to_owned())
        };
        let hint = (product.kind == ExtensionKind::McpServer)
            .then(|| {
                let projects = self
                    .items(product)
                    .filter(|(file, _)| file.project_id.is_some())
                    .map(|(file, _)| self.project_label(file).to_owned())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect::<Vec<_>>();
                let defaults = self
                    .items(product)
                    .any(|(file, _)| file.project_id.is_none());
                let agent = self
                    .items(product)
                    .find_map(|(_, entry)| self.inventory.added_by.get(&entry.name));
                [
                    (!projects.is_empty()).then(|| {
                        let prefix = if defaults { "Also set in" } else { "Only in" };
                        format!("{prefix} {}", joined(&projects))
                    }),
                    agent.map(|by| format!("Added by {}", by.provider)),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ")
            })
            .filter(|hint| !hint.is_empty());
        // With one project and one harness chosen, the row is that one setting.
        let access = single.filter(|(file, entry)| {
            file.project_id.is_some()
                && file.project_id == self.filter.project
                && self.filter.harness.is_some()
                && file.instances.len() == 1
                && entry.enabled.is_some()
        });
        let access = access.and_then(|(file, entry)| {
            let rows = self.access(product);
            let row = rows
                .into_iter()
                .find(|row| row.part == Part::Item && row.project == file.project_id)?;
            let change = row.toggle()?.1.clone();
            Some((entry.enabled == Some(true), change))
        });
        let marks = || {
            let more = readers.len().saturating_sub(4);
            div()
                .flex()
                .flex_none()
                .items_center()
                .px(px(4.))
                .when(readers.is_empty(), |marks| {
                    marks.child(div().text_size(small).text_color(p.muted).child("Off"))
                })
                .children(readers.iter().take(4).enumerate().map(|(at, id)| {
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(32.))
                        .when(at > 0, |disc| disc.ml(px(-10.)))
                        .rounded_full()
                        .bg(p.background)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(28.))
                                .rounded_full()
                                .bg(p.hover)
                                .child(self.harness_mark(id, 20., cx)),
                        )
                }))
                .when(more > 0, |marks| {
                    marks.child(div().pl(px(6.)).text_size(small).child(format!("+{more}")))
                })
        };
        let summary = scope.clone();
        let line = self
            .control(
                format!("inspect-{index}"),
                format!("Configure {} · {scope}", product.name),
                cx,
                move |v, window, cx| {
                    v.detail = Some(index);
                    v.installed_return_page = v.page;
                    v.page = 0;
                    v.change_page(window, cx);
                },
            )
            .w_full()
            .min_h(px(72.))
            .gap(px(8.))
            .py(px(12.))
            .hover(move |style| style.bg(p.hover))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(12.))
                    .child(self.product_art(product, false, cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .gap(px(4.))
                            .line_height(px(20.))
                            .child(title(product.name.clone()).truncate())
                            .child(div().truncate().text_color(p.muted).child(description))
                            .children(hint.map(|hint| {
                                div()
                                    .text_size(small)
                                    .line_height(px(16.))
                                    .text_color(p.muted)
                                    .child(hint)
                            })),
                    ),
            )
            .child(match access {
                Some((on, change)) => self.access_switch(
                    format!("installed-switch-{index}"),
                    format!("{} · {scope}", product.name),
                    on,
                    Some(change),
                    false,
                    cx,
                ),
                None => marks(),
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(28.))
                    .child(mark("chevron-right-md", 16., p.muted)),
            )
            .tooltip(move |window, cx| Tooltip::new(summary.clone()).build(window, cx));
        div()
            .w_full()
            .when(!last, |row| row.border_b_1().border_color(p.border))
            .child(line)
    }

    /// A Claude rule of the project rejects this server.
    fn blocked(&self, file: &ExtensionFile, name: &str) -> bool {
        file.writer == Some(ExtensionWriter::ProjectServers)
            && self.inventory.files.iter().any(|rules| {
                rules.writer == Some(ExtensionWriter::ProjectPlugins)
                    && rules.project_id == file.project_id
                    && rules
                        .entries
                        .iter()
                        .any(|entry| entry.kind == ExtensionKind::McpServer && entry.name == name)
            })
    }

    pub(super) fn details(&self, product: &Product, rows: Vec<Access>, cx: &Context<Self>) -> Div {
        let p = Palette::current(cx);
        let kind = product.kind;
        let server = kind == ExtensionKind::McpServer;
        let shared_skill =
            kind == ExtensionKind::Skill && rows.iter().any(|row| row.part == Part::Reader);
        let listing = self
            .items(product)
            .find_map(|(_, entry)| discovery::listed_name(entry.service.as_deref()?));
        let version = self
            .items(product)
            .find_map(|(_, entry)| entry.version.clone());
        let subtitle = match kind {
            ExtensionKind::McpServer if listing.is_some() => "Verified address".to_owned(),
            ExtensionKind::McpServer => "MCP server · Not reviewed by ByteBite".to_owned(),
            ExtensionKind::Skill if shared_skill => {
                format!("Skill · {}", self.skill_place(product))
            }
            kind => [Some(kind_name(kind).to_owned()), version]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · "),
        };
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(16.))
            .child(self.product_art(product, true, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(160.))
                    .gap(px(4.))
                    .line_height(px(20.))
                    .child(
                        title(product.name.clone())
                            .text_size(px(p.ui_size + 6.))
                            .line_height(px(28.)),
                    )
                    .children(listing.as_ref().map(|listing| listing.description))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_color(p.muted)
                            .when(listing.is_some(), |line| {
                                line.child(mark("shield-check", 14., p.muted))
                            })
                            .child(subtitle),
                    ),
            )
            .children(self.removal(product, &rows, cx));
        let mut body = column().gap(px(32.)).child(header);
        if server
            && let Some(by) = self
                .items(product)
                .find_map(|(_, entry)| self.inventory.added_by.get(&entry.name))
        {
            body = body.child(
                div()
                    .text_color(p.muted)
                    .child(format!("Added by {} in {}", by.provider, by.session)),
            );
        }
        let removals = rows
            .iter()
            .filter(|row| row.choices.iter().any(|(action, _)| *action == "Remove"))
            .count();
        if server || shared_skill {
            let (harness, project): (Vec<_>, Vec<_>) = rows
                .iter()
                .enumerate()
                .filter(|(_, row)| !shared_skill || row.part != Part::Item)
                .partition(|(_, row)| row.project.is_none());
            let about = if server {
                "Used in all projects, unless a project has its own setting. Restart open sessions to load changes."
            } else {
                "Every harness uses the same folder, so an edit reaches all of them. Restart open sessions to load changes."
            };
            body = body.child(
                column()
                    .child(self.heading("Harnesses", cx))
                    .child(div().text_color(p.muted).child(about))
                    .child(self.access_rows(product, &harness, removals, cx))
                    .child(div().flex().ml(px(-12.)).child(self.ask_to_change(cx))),
            );
            let (absent, own): (Vec<_>, Vec<_>) = project
                .into_iter()
                .partition(|(_, row)| row.part == Part::Absent);
            if !own.is_empty() || !absent.is_empty() {
                let mut section = column().child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(self.heading("Projects", cx))
                        .when(!absent.is_empty(), |line| {
                            let open = self.adding_to_project;
                            line.child(
                                button(
                                    "add-to-project",
                                    "Add to a project",
                                    cx,
                                    move |v, _, cx| {
                                        v.adding_to_project = !open;
                                        cx.notify();
                                    },
                                )
                                .icon(named("plus")),
                            )
                        }),
                );
                if own.is_empty() {
                    section = section.child(
                        div()
                            .text_color(p.muted)
                            .child("No project adds this server itself."),
                    );
                }
                section = section.child(self.access_rows(product, &own, removals, cx));
                if self.adding_to_project {
                    section = section.child(self.access_rows(product, &absent, removals, cx));
                }
                body = body.child(section);
            }
            return body;
        }
        let mut configuration = column()
            .gap(px(12.))
            .child(self.heading("Configuration", cx));
        for (index, row) in rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.part == Part::Item)
        {
            configuration = configuration.child(self.configuration(product, index, row, cx));
        }
        body = body.child(configuration);
        let rules = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.part == Part::Rule)
            .collect::<Vec<_>>();
        if !rules.is_empty() {
            let skill = kind == ExtensionKind::Skill;
            body = body.child(
                column()
                    .gap(px(12.))
                    .child(self.heading(
                        if skill {
                            "Access by profile"
                        } else {
                            "Project access"
                        },
                        cx,
                    ))
                    .child(div().text_color(p.muted).child(if skill {
                        "Codex settings cover this exact file. Claude Code and OpenCode settings cover every Skill with this name."
                    } else {
                        "Project settings apply to all profiles of this harness using the project. Other projects keep their settings."
                    }))
                    .child(self.access_rows(product, &rules, removals, cx)),
            );
        }
        body.child(div().flex().ml(px(-12.)).child(self.ask_to_change(cx)))
    }

    fn heading(&self, text: &'static str, cx: &gpui::App) -> Div {
        let p = Palette::current(cx);
        title(text)
            .text_size(px(p.ui_size + 1.))
            .line_height(px(24.))
    }

    fn ask_to_change(&self, cx: &Context<Self>) -> Button {
        let prompt = self.ask_prompt(cx);
        button("ask", "Ask an agent to change this", cx, move |_, _, cx| {
            cx.emit(ExtensionsEvent::Ask(prompt.clone()))
        })
    }

    fn skill_place(&self, product: &Product) -> &'static str {
        let mut library = self.items(product).filter(|(file, _)| file.library);
        match library.next() {
            Some((_, entry)) if entry.skill.as_ref().is_some_and(|skill| skill.linked) => {
                "Your own folder, linked from the ByteBite library"
            }
            Some(_) => "ByteBite library",
            None => "A harness Skill folder",
        }
    }

    /// Remove takes the product out of every place that lists it.
    fn removal(&self, product: &Product, rows: &[Access], cx: &Context<Self>) -> Option<Button> {
        let busy = self.writing || self.loading || self.waiting.is_some();
        let (label, review) = if product.kind == ExtensionKind::McpServer {
            // Removing one entry makes the review of its file's others stale.
            let mut files = BTreeSet::new();
            let changes = self
                .items(product)
                .filter(|(file, _)| accepts_servers(file) && files.insert(file.id.clone()))
                .map(|(file, entry)| {
                    operations::change(
                        file,
                        ExtensionEdit::RemoveServer {
                            name: entry.name.clone(),
                        },
                    )
                })
                .collect::<Vec<_>>();
            (!changes.is_empty()).then(|| {
                (
                    "Remove…",
                    Review {
                        title: format!("Remove {}?", product.name),
                        note: "Deletes its entry, including any headers saved with it, from these places. Your account with the service is not affected.".into(),
                        operation: Operation::Edit(changes, None),
                    },
                )
            })?
        } else {
            let (_, review) = rows
                .iter()
                .flat_map(|row| &row.choices)
                .find(|(action, _)| *action == "Remove from library")?;
            ("Remove from library…", review.clone())
        };
        Some(
            Button::new("remove-extension")
                .small()
                .outline()
                .label(label)
                .disabled(busy)
                .on_click(cx.listener(move |view, _, _, cx| view.prepare(review.clone(), cx))),
        )
    }

    fn access_rows(
        &self,
        product: &Product,
        rows: &[(usize, &Access)],
        removals: usize,
        cx: &Context<Self>,
    ) -> Div {
        let p = Palette::current(cx);
        let small = px((p.ui_size - 2.).max(10.));
        div()
            .flex()
            .flex_col()
            .children(rows.iter().enumerate().map(|(at, &(index, entry))| {
                let names = entry
                    .readers
                    .iter()
                    .map(|id| self.profile(id))
                    .collect::<Vec<_>>()
                    .join(", ");
                let project = entry
                    .project
                    .as_ref()
                    .and_then(|id| self.scope.projects.iter().find(|p| &p.id == id));
                let name = match project {
                    Some(project) => format!("{} · {names}", project.name),
                    None => names.clone(),
                };
                let toggle = entry.toggle();
                let removes = toggle.is_some_and(|(action, _)| *action == "Remove");
                let caption = match entry.part {
                    Part::Item if removes => {
                        format!("Turning this off removes it from {names}")
                    }
                    Part::Item if toggle.is_none() => format!("Manage in {names}"),
                    Part::Item | Part::Rule => entry.source.clone(),
                    Part::Absent | Part::Reader => entry.status.clone(),
                };
                let mut line = row()
                    .min_h(px(56.))
                    .gap(px(12.))
                    .py(px(8.))
                    .when(at + 1 < rows.len(), |line| {
                        line.border_b_1().border_color(p.border)
                    })
                    .child(
                        div().flex().gap(px(2.)).children(
                            entry
                                .readers
                                .iter()
                                .map(|id| self.harness_mark(id, 20., cx)),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(120.))
                            .line_height(px(20.))
                            .child(name.clone())
                            .child(
                                div()
                                    .text_size(small)
                                    .line_height(px(16.))
                                    .text_color(p.muted)
                                    .child(caption),
                            ),
                    );
                if entry.part == Part::Rule {
                    return line.child(self.rule_menu(index, &name, entry, cx));
                }
                let toggled = toggle.map(|(action, _)| *action);
                for (n, (action, review)) in entry.choices.iter().enumerate() {
                    let redundant = Some(*action) == toggled
                        || *action == "Remove from library"
                        || (*action == "Remove" && removals < 2);
                    if redundant {
                        continue;
                    }
                    let review = review.clone();
                    line = line.child(
                        button(
                            format!("access-{index}-{n}"),
                            *action,
                            cx,
                            move |v, _, cx| v.prepare(review.clone(), cx),
                        )
                        .text_color(p.muted),
                    );
                }
                let Some(on) = entry.on else {
                    return line.child(div().text_color(p.muted).child(entry.status.clone()));
                };
                // Git can share a project's file, and a removed entry may not
                // come back, so those ask first.
                let direct = entry.project.is_none() && !removes;
                line.child(self.access_switch(
                    format!("access-switch-{index}"),
                    format!("Use {} in {name}", product.name),
                    on,
                    toggle.map(|(_, review)| review.clone()),
                    direct,
                    cx,
                ))
            }))
    }

    fn rule_menu(
        &self,
        index: usize,
        name: &str,
        entry: &Access,
        cx: &Context<Self>,
    ) -> AnyElement {
        let p = Palette::current(cx);
        let current = entry.status.clone();
        let weak = cx.weak_entity();
        let choices = entry
            .options
            .iter()
            .map(|option| {
                let review = entry
                    .choices
                    .iter()
                    .find(|(action, _)| action == option)
                    .map(|(_, review)| review.clone());
                (*option, review)
            })
            .collect::<Vec<_>>();
        Button::new(format!("rule-{index}"))
            .small()
            .outline()
            .w(px(224.))
            .disabled(self.writing || self.loading)
            .accessibility_label(format!("{name}: {current}"))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .font_weight(FontWeight::NORMAL)
                    .child(current.clone())
                    .child(mark("chevron-down-md", 16., p.muted)),
            )
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                for (option, review) in choices.clone() {
                    let active = option == current;
                    let weak = weak.clone();
                    let label = if review.is_none() && !active {
                        format!("{option} · Check each profile first")
                    } else {
                        option.to_owned()
                    };
                    menu = menu.item(
                        PopupMenuItem::new(label)
                            .checked(active)
                            .disabled(review.is_none() && !active)
                            .on_click(move |_, _, cx| {
                                if let Some(review) = review.clone() {
                                    let _ = weak.update(cx, |view, cx| view.prepare(review, cx));
                                }
                            }),
                    );
                }
                menu
            })
            .into_any_element()
    }

    fn configuration(
        &self,
        product: &Product,
        index: usize,
        entry: &Access,
        cx: &Context<Self>,
    ) -> Div {
        let p = Palette::current(cx);
        let project = entry
            .project
            .as_ref()
            .and_then(|id| self.scope.projects.iter().find(|p| &p.id == id));
        let source = if product.kind == ExtensionKind::Skill {
            format!("{}/{}/SKILL.md", entry.source, product.name)
        } else {
            entry.source.clone()
        };
        let place =
            column()
                .gap(px(12.))
                .p(px(16.))
                .rounded(px(12.))
                .bg(p.code)
                .child(
                    row()
                        .gap(px(12.))
                        .children(entry.readers.iter().map(|id| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(self.harness_mark(id, 20., cx))
                                .child(self.profile(id))
                        }))
                        .child(div().ml_auto().text_color(p.muted).child(
                            project.map_or("Profile defaults".to_owned(), |p| p.name.clone()),
                        )),
                )
                .child(
                    div()
                        .font_family(crate::scene::mono_font_family(cx))
                        .text_color(p.muted)
                        .child(source),
                );
        let body = column().gap(px(12.)).child(place);
        let toggle = entry.toggle();
        let body = match entry.on {
            Some(on) => body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .py(px(8.))
                    .child(if project.is_some() {
                        "Enabled in this project"
                    } else {
                        "Enabled by default"
                    })
                    .child(if toggle.is_some() {
                        self.access_switch(
                            format!("access-switch-{index}"),
                            format!("Enable {}", product.name),
                            on,
                            toggle.map(|(_, review)| review.clone()),
                            false,
                            cx,
                        )
                    } else {
                        div().child(if on { "On" } else { "Off" })
                    }),
            ),
            None => body,
        };
        body.child(
            div()
                .text_color(p.muted)
                .child(if product.kind == ExtensionKind::Skill {
                    "The harness decides which Skills are available in each session."
                } else if project.is_some() {
                    "This project file can be shared. Trust and profile settings affect what loads."
                } else {
                    "Projects use this setting unless their configuration overrides it."
                }),
        )
        .when(toggle.is_none(), |body| {
            body.child(
                div()
                    .text_color(p.muted)
                    .child("Manage this source in the harness."),
            )
        })
    }
}
