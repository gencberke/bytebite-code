use super::render::{button, column, row, title};
use super::*;
use bytebite_code_provider::marketplace;
use gpui::{Div, PathPromptOptions, div};
use gpui_component::{button::ButtonVariants, input::Input};

// Operator-documented entries in the desktop server-directory.ts. Browsing is local.
pub(super) const DIRECTORY: &[(&str, &str, &str, &str)] = &[
    (
        "figma",
        "Figma",
        "Bring design context into a session.",
        "https://mcp.figma.com/mcp",
    ),
    (
        "linear",
        "Linear",
        "Find and manage issues and projects.",
        "https://mcp.linear.app/mcp",
    ),
    (
        "vercel",
        "Vercel",
        "Search projects, deployments and build logs.",
        "https://mcp.vercel.com",
    ),
    (
        "notion",
        "Notion",
        "Search pages and update workspace docs.",
        "https://mcp.notion.com/mcp",
    ),
    (
        "cloudflare",
        "Cloudflare",
        "Manage Cloudflare resources through its API.",
        "https://mcp.cloudflare.com/mcp",
    ),
    (
        "openai-docs",
        "OpenAI Docs",
        "Look up developer guides and API references.",
        "https://developers.openai.com/mcp",
    ),
    (
        "sentry",
        "Sentry",
        "Trace errors back to the code that caused them.",
        "https://mcp.sentry.dev/mcp",
    ),
    (
        "elevenlabs",
        "ElevenLabs",
        "Create speech, music and sound effects.",
        "https://api.elevenlabs.io/v1/mcp",
    ),
    (
        "hyperframes",
        "HyperFrames",
        "Edit footage and render videos from HTML.",
        "https://mcp.heygen.com/mcp/hyperframes/",
    ),
];

/// A server of the directory that ByteBite reviewed.
pub struct Listing {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub signs_in: bool,
}

fn listing(wanted: impl Fn(&str, &str) -> bool) -> Option<Listing> {
    let found = DIRECTORY.iter().find(|entry| wanted(entry.0, entry.3));
    found.map(|&(id, name, description, _)| Listing {
        id,
        name,
        description,
        // The only entry that is public documentation without accounts.
        signs_in: id != "openai-docs",
    })
}

pub fn listed_address(url: &str) -> Option<Listing> {
    listing(|_, address| address == url)
}

pub fn listed_name(name: &str) -> Option<Listing> {
    listing(|id, _| id.eq_ignore_ascii_case(name))
}

struct CancelOnDrop(tokio::task::AbortHandle);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Extensions {
    pub(super) fn request<T: Send + 'static>(
        &mut self,
        label: &'static str,
        work: impl Future<Output = Result<T, String>> + Send + 'static,
        done: impl FnOnce(&mut Self, T) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.waiting.is_some() || self.writing {
            return;
        }
        self.waiting = Some(label);
        self.notice = None;
        self.error = None;
        self.results = None;
        self.page = 0;
        let generation = self.generation;
        let task = tokio::spawn(work);
        let cancel = CancelOnDrop(task.abort_handle());
        self.lookup = Some(cx.spawn_in(window, async move |this, cx| {
            let _guard = cancel;
            let result = task
                .await
                .map_err(|_| "The request stopped.".to_owned())
                .and_then(|v| v);
            let _ = this.update_in(cx, |view, _, cx| {
                if !view.visible || generation != view.generation {
                    return;
                }
                view.waiting = None;
                match result {
                    Ok(value) => done(view, value),
                    Err(error) => view.error = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn add(&self, cx: &Context<Self>) -> Div {
        let mut body = column().child(title("Add a server or Skill")).child(self.note("Typing stays local. Searches send only the text below to the service you choose. Do not include credentials.", cx)).child(Input::new(&self.source));
        if !cfg!(feature = "acceptance") {
            body = body.child(
                row()
                    .child(button(
                        "registry",
                        "Search MCP Registry",
                        cx,
                        |view, window, cx| {
                            let text = view.source.read(cx).value().trim().to_owned();
                            if text.contains("://") || text.contains(['?', '#', '@', '/']) {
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
                        },
                    ))
                    .child(button(
                        "github",
                        "Find Skills on GitHub",
                        cx,
                        |view, window, cx| {
                            let text = view.source.read(cx).value().trim().to_owned();
                            view.request(
                                "Reading GitHub repository…",
                                sources::find_repository_skills(text),
                                |view, results| view.results = Some(Results::Skills(results)),
                                window,
                                cx,
                            );
                        },
                    )),
            );
        }
        body = body
            .child(
                self.card(cx)
                    .child(title("HTTPS server"))
                    .child(self.note("Paste its address above and choose a local ID below.", cx))
                    .child(
                        row()
                            .child(div().flex_1().child(Input::new(&self.name)))
                            .child(button("manual", "Review address", cx, |view, _, cx| {
                                let name = view.name.read(cx).value().trim().to_owned();
                                let url = view.source.read(cx).value().trim().to_owned();
                                view.setup_server(name, url, None, cx);
                            })),
                    ),
            )
            .child(
                self.card(cx).child(
                    row()
                        .child(
                            column()
                                .flex_1()
                                .child(title("Local Skill"))
                                .child(self.note(
                                    "Link a folder containing SKILL.md to the ByteBite library.",
                                    cx,
                                )),
                        )
                        .child(button("folder", "Choose folder", cx, Self::choose_folder)),
                ),
            );
        match &self.results {
            Some(Results::Registry(found)) => {
                body = body.child(title(format!("{} servers · {} unsupported", found.servers.len(), found.unsupported))).child(self.note("The registry checked these publisher namespaces. ByteBite has not reviewed the servers.", cx));
                let count = found.servers.len();
                for (index, server) in self.on_page(count, found.servers.iter().enumerate()) {
                    let url = server.url.clone();
                    let id = server
                        .name
                        .chars()
                        .take(40)
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                        .collect::<String>();
                    body =
                        body.child(
                            self.card(cx)
                                .child(title(server.name.clone()))
                                .child(self.note(
                                    format!("{} · {}", server.publisher, server.description),
                                    cx,
                                ))
                                .child(self.note(url.clone(), cx))
                                .child(button(
                                    ("registry-item", index),
                                    "Review",
                                    cx,
                                    move |view, _, cx| {
                                        view.setup_server(id.clone(), url.clone(), None, cx);
                                    },
                                )),
                        );
                }
                body = body.child(self.pager(count, cx));
            }
            Some(Results::Skills(found)) => {
                body = body
                    .child(title(format!(
                        "{} Skills · {}",
                        found.skills.len(),
                        found.repository
                    )))
                    .child(self.note(found.commit.clone(), cx));
                let count = found.skills.len();
                for (index, skill) in self.on_page(count, found.skills.iter().enumerate()) {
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
                    body = body.child(
                        self.card(cx).child(
                            row()
                                .child(
                                    column()
                                        .flex_1()
                                        .child(title(skill.name.clone()))
                                        .child(self.note(skill.path.clone(), cx)),
                                )
                                .child(button(
                                    ("skill", index),
                                    "Review",
                                    cx,
                                    move |view, _, cx| view.prepare(review.clone(), cx),
                                )),
                        ),
                    );
                }
                body = body.child(self.pager(count, cx));
            }
            _ => (),
        }
        body.child(self.ask(cx))
    }

    fn choose_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose Skill folder".into()),
        });
        let generation = self.generation;
        self.lookup = Some(cx.spawn_in(window, async move |this, cx| {
            let result = prompt.await;
            let _ = this.update_in(cx, |view, _, cx| {
                if !view.visible || view.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(Some(paths))) if paths.len() == 1 => {
                        let path = paths[0].clone();
                        view.prepare(
                            Review {
                                title: "Link this Skill folder?".into(),
                                note: format!("{}\nThe folder stays in place and can change later. No access is granted by adding it.", path.display()),
                                operation: Operation::Folder(path),
                            },
                            cx,
                        );
                    }
                    Ok(Ok(_)) => (),
                    _ => {
                        view.error = Some("Could not open the folder picker.".into());
                        cx.notify();
                    }
                }
            });
        }));
    }

    pub(super) fn market(&self, cx: &Context<Self>) -> Div {
        let mut body = column().child(title("Plugin marketplaces")).child(self.note("Opening a catalog may run its CLI and use your account and network. No Project is selected for this command.", cx));
        let mut markets = row();
        for (i, market) in self.inventory.markets.iter().enumerate() {
            let target = market.clone();
            markets = markets.child(button(
                ("catalog", i),
                self.profile(&market.instance),
                cx,
                move |view, window, cx| {
                    let engine = view.engine.clone();
                    let profile = target.clone();
                    let request = MarketplaceRequest {
                        instance: profile.instance.clone(),
                        binding: profile.binding.clone(),
                        change: None,
                    };
                    view.selector
                        .update(cx, |input, cx| input.set_value("", window, cx));
                    view.request(
                        "Reading the catalog…",
                        async move { engine.plugin_marketplace(request).await },
                        move |view, entries| {
                            view.results = Some(Results::Plugins(profile, entries))
                        },
                        window,
                        cx,
                    );
                },
            ));
        }
        if self.inventory.markets.is_empty() {
            return body.child(self.note("No marketplace is available for these profiles.", cx));
        }
        body = body.child(markets);
        let Some(Results::Plugins(profile, entries)) = &self.results else {
            return body;
        };
        body = body.child(title(self.profile(&profile.instance)));
        if matches!(
            profile.market,
            PluginMarket::Antigravity | PluginMarket::OpenCode
        ) {
            let market = profile.clone();
            body = body
                .child(self.note(
                    if profile.market == PluginMarket::OpenCode {
                        "Use an exact package version, such as package-name@1.2.3."
                    } else {
                        "Use an exact ID from the official or partner registry."
                    },
                    cx,
                ))
                .child(
                    row()
                        .child(div().flex_1().child(Input::new(&self.selector)))
                        .child(
                            button("direct", "Review install", cx, move |view, _, cx| {
                                let change = PluginChange {
                                    selector: view.selector.read(cx).value().trim().to_owned(),
                                    revision: None,
                                    action: PluginAction::Install,
                                };
                                if !marketplace::direct(market.market, &change) {
                                    view.error = Some(
                                        "Enter an exact ID supported by this marketplace.".into(),
                                    );
                                    cx.notify();
                                    return;
                                }
                                view.plugin(&market, change, "Manual selection", cx);
                            })
                            .primary(),
                        ),
                );
        }
        let query = self.query(cx);
        let matches = entries
            .iter()
            .enumerate()
            .filter(|(_, p)| p.selector.to_lowercase().contains(&query))
            .collect::<Vec<_>>();
        let count = matches.len();
        for (index, item) in self.on_page(count, matches.into_iter()) {
            let info = format!(
                "{} · {} · {}",
                item.origin,
                item.version.as_deref().unwrap_or("Version unknown"),
                if item.installed {
                    "Installed"
                } else {
                    "Available"
                }
            );
            let mut actions = row();
            for (n, &action) in item.actions.iter().enumerate() {
                let change = PluginChange {
                    selector: item.selector.clone(),
                    revision: Some(item.revision.clone()),
                    action,
                };
                let market = profile.clone();
                let source = info.clone();
                actions = actions.child(button(
                    format!("plugin-{index}-{n}"),
                    verb(action),
                    cx,
                    move |view, _, cx| view.plugin(&market, change.clone(), &source, cx),
                ));
            }
            body = body.child(
                self.card(cx)
                    .child(title(item.selector.clone()))
                    .child(self.note(info, cx))
                    .child(actions),
            );
        }
        if count == 0 {
            body = body.child(self.note("No matching plugins.", cx));
        }
        body.child(self.pager(count, cx))
    }

    fn plugin(
        &mut self,
        market: &MarketProfile,
        change: PluginChange,
        source: &str,
        cx: &mut Context<Self>,
    ) {
        self.prepare(
            Review {
                title: format!("{} {}?", verb(change.action), change.selector),
                note: format!(
                    "{} · {source}\nThe harness CLI may download executable code and activate it immediately for this profile and other clients. The catalog does not verify the code. A check and update is one command.",
                    self.profile(&market.instance)
                ),
                operation: Operation::Plugin(MarketplaceRequest {
                    instance: market.instance.clone(),
                    binding: market.binding.clone(),
                    change: Some(change),
                }),
            },
            cx,
        );
    }
}

fn verb(action: PluginAction) -> &'static str {
    match action {
        PluginAction::Install => "Install",
        PluginAction::Update => "Check & update",
        PluginAction::Enable => "Enable",
        PluginAction::Disable => "Disable",
    }
}
