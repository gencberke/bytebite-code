//! A completed setup is a receipt. A retry is a new review against the latest inventory.
use super::operations::{accepts_servers, change};
use super::render::{PAGE, button, column, title};
use super::*;
use bytebite_code_provider::extensions::endpoint;
use gpui::Div;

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
        let mut body = column().child(title(format!("Setup results for {}", report.setup.name)));
        for (index, dest) in report
            .destinations
            .iter()
            .enumerate()
            .skip(self.page * PAGE)
            .take(PAGE)
        {
            let mut card = self.card(cx).child(title(dest.label.clone()));
            card = match &dest.result {
                Some(Ok(())) => card.child(self.note("Added", cx)),
                None => card.child(self.note("Not attempted", cx)),
                Some(Err(error)) => {
                    let card = card.child(
                        self.note(error.clone(), cx)
                            .text_color(Palette::current(cx).danger),
                    );
                    match report.retry(dest, &self.inventory, self.proposal.as_ref()) {
                        Err(message) => card.child(self.note(message, cx)),
                        Ok(_) => {
                            let generation = self.generation;
                            card.child(button(
                                ("retry-server", index),
                                "Review retry",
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
                        }
                    }
                }
            };
            body = body.child(card);
        }
        body.child(self.pager(report.destinations.len(), cx))
            .child(button(
                "server-results-done",
                "Done",
                cx,
                |v, window, cx| {
                    v.back(window, cx);
                },
            ))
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
