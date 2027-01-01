//! A completed setup is a receipt. A retry is a new review against the latest inventory.
use super::operations::{accepts_servers, change};
use super::render::{button, column, mark, title};
use super::*;
use bytebite_code_provider::extensions::endpoint;
use gpui::{Div, div, px};
use gpui_component::button::{Button, ButtonVariants};

impl Setup {
    pub(super) fn review<'a>(
        &self,
        files: impl Iterator<Item = &'a ExtensionFile>,
    ) -> Option<Review> {
        let changes = files
            .map(|file| {
                let mut edit = change(
                    file,
                    ExtensionEdit::AddServer {
                        name: self.name.clone(),
                        url: self.url.clone(),
                        enabled: true,
                    },
                );
                edit.proposal = self.proposal.as_ref().map(|p| p.id.clone());
                edit
            })
            .collect::<Vec<_>>();
        (!changes.is_empty()).then(|| Review {
            title: format!("Add and turn on {}?", self.name),
            note: format!("{}\nThis server can receive data an agent sends to its tools. Claude may connect immediately if a prior rule allows it.", self.url),
            operation: Operation::Edit(changes, self.proposal.clone()),
        })
    }
}

struct Destination {
    id: String,
    project: Option<String>,
    readers: Vec<String>,
    writer: Option<ExtensionWriter>,
    label: String,
    result: Option<Result<(), String>>,
}

pub(super) struct Report {
    setup: Setup,
    destinations: Vec<Destination>,
}

impl Report {
    pub(super) fn new(
        inventory: &ExtensionInventory,
        setup: Setup,
        label: impl Fn(&ExtensionFile) -> String,
    ) -> Self {
        let destinations = inventory
            .files
            .iter()
            .filter(|file| setup.selected.contains(&file.id) && accepts_servers(file))
            .map(|file| Destination {
                id: file.id.clone(),
                project: file.project_id.clone(),
                readers: file.instances.clone(),
                writer: file.writer,
                label: label(file),
                result: None,
            })
            .collect();
        Self {
            setup,
            destinations,
        }
    }

    pub(super) fn pending(&mut self, id: &str) -> Result<&mut Option<Result<(), String>>, String> {
        self.destinations
            .iter_mut()
            .find(|d| d.id == id && !matches!(d.result, Some(Ok(()))))
            .map(|d| &mut d.result)
            .ok_or_else(|| "This destination changed. Review the setup again.".into())
    }

    pub(super) fn complete(&self) -> bool {
        !self.destinations.is_empty()
            && self
                .destinations
                .iter()
                .all(|d| matches!(d.result, Some(Ok(()))))
    }

    fn retry_review(
        &self,
        index: usize,
        inventory: &ExtensionInventory,
        proposal: Option<&ExtensionProposal>,
    ) -> Option<Review> {
        let dest = self.destinations.get(index)?;
        let file = self.retry(dest, inventory, proposal).ok()?;
        self.setup.review(std::iter::once(file))
    }

    fn retry<'a>(
        &self,
        dest: &Destination,
        inventory: &'a ExtensionInventory,
        proposal: Option<&ExtensionProposal>,
    ) -> Result<&'a ExtensionFile, &'static str> {
        if !matches!(dest.result, Some(Err(_))) {
            return Err("Only a failed destination can be retried.");
        }
        if self.setup.proposal.is_some() && self.setup.proposal.as_ref() != proposal {
            return Err("The request changed. Review the current proposal.");
        }
        let file = inventory
            .files
            .iter()
            .find(|file| {
                file.id == dest.id
                    && file.project_id == dest.project
                    && file.instances == dest.readers
                    && file.writer == dest.writer
                    && accepts_servers(file)
            })
            .ok_or("Destination unavailable or changed. Refresh Extensions.")?;
        let key = endpoint(&self.setup.url).ok_or("Review the server address again.")?;
        for entry in &file.entries {
            if entry.kind != ExtensionKind::McpServer {
                continue;
            }
            if entry.endpoint.as_ref() == Some(&key) {
                return Err("Already configured here. Check Installed before continuing.");
            }
            if access::label(&entry.name).eq_ignore_ascii_case(&self.setup.name) {
                return Err("This name is already in use. Choose another ID in Add.");
            }
        }
        Ok(file)
    }
}

impl Extensions {
    pub(super) fn server_results(&self, report: &Report, cx: &Context<Self>) -> Div {
        let p = Palette::current(cx);
        let failed = report
            .destinations
            .iter()
            .any(|dest| !matches!(dest.result, Some(Ok(()))));
        let count = report.destinations.len();
        let list = div()
            .flex()
            .flex_col()
            .children(report.destinations.iter().enumerate().map(|(index, dest)| {
                let line = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .min_h(px(44.))
                    .gap(px(12.))
                    .py(px(4.))
                    .when(index + 1 < count, |line| {
                        line.border_b_1().border_color(p.border)
                    })
                    .children(dest.readers.iter().map(|id| self.harness_mark(id, 16., cx)))
                    .child(div().flex_1().min_w_0().child(dest.label.clone()));
                match &dest.result {
                    Some(Ok(())) => line.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_color(p.muted)
                            .child(mark("check-lg", 14., p.muted))
                            .child("Added"),
                    ),
                    None => line.child(div().text_color(p.muted).child("Not attempted")),
                    Some(Err(error)) => {
                        let (retry, reason) =
                            match report.retry(dest, &self.inventory, self.proposal.as_ref()) {
                                Ok(_) => (true, None),
                                Err(message) => (false, Some(message)),
                            };
                        let generation = self.generation;
                        line.when(retry, |line| {
                            line.child(button(
                                ("retry-server", index),
                                "Try again",
                                cx,
                                move |v, _, cx| {
                                    if v.generation != generation || v.loading || v.review.is_some()
                                    {
                                        return;
                                    }
                                    let Some(Results::Servers(report)) = &v.results else {
                                        return;
                                    };
                                    if let Some(review) = report.retry_review(
                                        index,
                                        &v.inventory,
                                        v.proposal.as_ref(),
                                    ) {
                                        v.prepare(review, cx);
                                    }
                                },
                            ))
                        })
                        .child(div().w_full().text_color(p.danger).child(error.clone()))
                        .children(
                            reason.map(|reason| div().w_full().text_color(p.muted).child(reason)),
                        )
                    }
                }
            }));
        column()
            .gap(px(16.))
            .child(
                column()
                    .gap(px(6.))
                    .pr(px(24.))
                    .child(title(if failed {
                        "Some harnesses need attention".to_owned()
                    } else {
                        format!("{} is added", report.setup.name)
                    }))
                    .child(
                        div().text_color(p.muted).child(
                            "New sessions can use it. Restart open sessions to use it there.",
                        ),
                    ),
            )
            .child(list)
            .child(
                div().flex().justify_end().child(
                    Button::new("server-results-done")
                        .primary()
                        .label("Done")
                        .on_click(cx.listener(|v, _, window, cx| {
                            v.back(window, cx);
                        })),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn retry_reviews_only_the_failed_file_at_its_fresh_revision() {
        let file = |id: &str| -> ExtensionFile {
            serde_json::from_value(json!({
                "id":id, "instances":["default"], "source":"config.toml", "writer":"codex",
                "revision":"old", "owners":[], "library":false, "entries":[]
            }))
            .unwrap()
        };
        let mut inventory = ExtensionInventory {
            files: vec![file("profile"), file("project")],
            ..Default::default()
        };
        inventory.files[1].project_id = Some("app".into());
        let setup = Setup {
            name: "docs".into(),
            url: "https://docs.invalid/mcp".into(),
            proposal: None,
            project: None,
            selected: ["profile".into(), "project".into()].into(),
        };
        let mut report = Report::new(&inventory, setup, |file| file.id.clone());
        *report.pending("profile").unwrap() = Some(Ok(()));
        *report.pending("project").unwrap() = Some(Err("Changed".into()));
        assert!(!report.complete());
        assert!(report.pending("profile").is_err());
        inventory.files.reverse();
        inventory.files[0].revision = "fresh".into();
        assert!(report.retry_review(0, &inventory, None).is_none());
        let review = report.retry_review(1, &inventory, None).unwrap();
        let Operation::Edit(changes, None) = review.operation else {
            panic!()
        };
        assert!(
            matches!(changes.as_slice(), [change] if change.id == "project"
            && change.revision == "fresh"
            && matches!(&change.edit, ExtensionEdit::AddServer { name, url, enabled: true }
                if name == "docs" && url == "https://docs.invalid/mcp"))
        );

        report.setup.proposal = Some(ExtensionProposal {
            id: "reviewed".into(),
            session_id: "owner".into(),
            provider_instance: "default".into(),
            reason: None,
            change: ProposedChange::AddServer {
                name: report.setup.name.clone(),
                url: report.setup.url.clone(),
                instances: vec!["default".into()],
            },
        });
        assert!(report.retry_review(1, &inventory, None).is_none());
        assert!(
            report
                .retry_review(1, &inventory, report.setup.proposal.as_ref())
                .is_some()
        );
        report.setup.proposal = None;
        inventory.files[0].instances.push("other".into());
        assert!(report.retry_review(1, &inventory, None).is_none());
        inventory.files[0].instances.pop();
        inventory.files[0].entries.push(
            serde_json::from_value(json!({
                "kind":"mcpServer", "name":"other", "plain":true,
                "endpoint":endpoint("https://docs.invalid/mcp")
            }))
            .unwrap(),
        );
        assert!(report.retry_review(1, &inventory, None).is_none());
        let entry = &mut inventory.files[0].entries[0];
        entry.name = "Docs--bb-1234567890abcdef".into();
        entry.endpoint = endpoint("https://other.invalid/mcp");
        assert!(report.retry_review(1, &inventory, None).is_none());
        *report.pending("project").unwrap() = Some(Ok(()));
        assert!(report.complete());
    }
}
