//! An extension change that an agent asks for. The card completes it in the
//! Session, in every work mode, after the one of the beta. The engine is the
//! only writer. Each change carries the file revision that the card showed.
use super::*;
use crate::extensions::{Listing, accepts_servers, listed_address, listed_name, server_logo};
use bytebite_code_contracts::{
    ExtensionChange, ExtensionEdit, ExtensionFile, ExtensionInventory, ExtensionKind,
    ExtensionProposal, ExtensionWriter, LocalExtension, ProposedChange, ProposedEntry,
    ServerAction, ServerSignIn,
};
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use bytebite_code_provider::extensions::{endpoint, valid_server};
use gpui_component::{
    Sizable,
    button::Button,
    menu::{DropdownMenu, PopupMenuItem},
};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

/// How long a card that took the place of another one ignores its main button.
const SETTLE: Duration = Duration::from_secs(1);

pub(super) enum Outcome {
    Saving,
    Added,
    Failed(String),
}

/// A sign-in that the user started here. Dropping the task stops the harness.
pub(super) enum SignIn {
    Waiting { _task: Option<Task<()>> },
    Done,
    Failed(String),
}

enum Progress {
    Review,
    Busy,
    Done,
}

pub(super) struct ProposalCard {
    tab: TabId,
    workspace: String,
    engine: LocalWorkspace,
    model: Entity<Model>,
    notices: Entity<Notices>,
    attention: WeakEntity<Attention>,
    proposal: ExtensionProposal,
    /// What the agent said, without characters that hide or reorder text.
    reason: Option<String>,
    /// When the card took the place of another one that was open.
    replaced: Option<Instant>,
    /// The directory entry that the server to change really is.
    known: Option<Listing>,
    focus: FocusHandle,
    inventory: Option<ExtensionInventory>,
    /// The files are read when the card appears and after a change, not with
    /// every frame.
    reading: Option<Task<()>>,
    /// The project whose files take the server. Empty means every project.
    project: String,
    /// Files the user left out. The ones the agent did not name start here.
    skipped: BTreeSet<String>,
    results: Vec<(String, Outcome)>,
    /// By the file that declares the server.
    sign_ins: HashMap<String, SignIn>,
    progress: Progress,
    fault: Option<String>,
    closing: bool,
}

/// One configuration file that can take the server.
struct Target<'a> {
    file: &'a ExtensionFile,
    names: String,
    providers: Vec<String>,
}

/// What the card shows below its title.
struct Content {
    title: String,
    busy: bool,
    /// How "Cancel request" answers, or `None` where only Done is left.
    cancel: Option<bool>,
    body: Div,
    actions: Vec<Stateful<Div>>,
}

fn joined(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

fn harness(model: &Model, instance: &str) -> Option<(String, String)> {
    let provider = model.check(instance)?.provider.clone();
    let name = provider_label(&provider);
    let mut profiles = model.snapshot.provider_profiles.iter();
    let name = match profiles.find(|profile| profile.provider_instance == instance) {
        Some(profile) => format!("{name} · {}", profile.display_name),
        None => name.to_owned(),
    };
    Some((name, provider))
}

fn shown_name<'a>(listing: Option<&Listing>, name: &'a str) -> &'a str {
    listing.map_or(name, |listing| listing.name)
}

/// The declaration that an addition left in a file, once it was read again.
fn saved<'a>(file: &'a ExtensionFile, name: &str, url: &str) -> Option<&'a LocalExtension> {
    let address = endpoint(url)?;
    file.entries.iter().find(|item| {
        // The engine makes the chosen name unique with this ending.
        item.kind == ExtensionKind::McpServer
            && item.endpoint.as_ref() == Some(&address)
            && item
                .name
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with("--bb-"))
    })
}

fn title(agent: &str, change: &ProposedChange, known: Option<&Listing>) -> String {
    let name = match change {
        ProposedChange::AddServer { name, url, .. } => {
            shown_name(listed_address(url).as_ref(), name)
        }
        ProposedChange::ChangeServer { name, .. } => shown_name(known, name),
    };
    match change {
        ProposedChange::AddServer { .. } => format!("{agent} wants to add {name}"),
        ProposedChange::ChangeServer {
            action: ServerAction::Remove,
            ..
        } => format!("{agent} wants to remove {name}"),
        ProposedChange::ChangeServer { .. } => format!("{agent} wants to change {name}"),
    }
}

const SEVERAL_IN_ONE_FILE: &str =
    "One settings file lists this server more than once. Change it in Extensions.";

fn repeats_a_file(changes: &[ExtensionChange]) -> bool {
    let mut files = BTreeSet::new();
    !changes.iter().all(|change| files.insert(&change.id))
}

/// The declarations the agent named that are not yet as it asks.
fn pending<'a>(
    files: &'a [ExtensionFile],
    entries: &[ProposedEntry],
    action: ServerAction,
) -> Vec<(&'a ExtensionFile, &'a LocalExtension, ExtensionEdit)> {
    let asked = |file: &ExtensionFile, item: &LocalExtension| {
        item.kind == ExtensionKind::McpServer
            && entries
                .iter()
                .any(|entry| entry.file == file.id && entry.name == item.name)
    };
    files
        .iter()
        // A change to a server of a profile never reaches a project file.
        .filter(|file| file.project_id.is_none() && accepts_servers(file))
        .flat_map(|file| file.entries.iter().map(move |item| (file, item)))
        .filter(|(file, item)| asked(file, item))
        .filter_map(|(file, item)| {
            let name = item.name.clone();
            let edit = match action {
                ServerAction::Remove => ExtensionEdit::RemoveServer { name },
                ServerAction::TurnOn | ServerAction::TurnOff => {
                    let enabled = action == ServerAction::TurnOn;
                    item.enabled.filter(|now| *now != enabled)?;
                    ExtensionEdit::SetEnabled {
                        name,
                        extension: ExtensionKind::McpServer,
                        enabled,
                    }
                }
            };
            Some((file, item, edit))
        })
        .collect()
}

/// A server can carry the name of a listed one and lead elsewhere. Only the
/// address that the engine recognized counts.
fn recognized(
    name: &str,
    changes: &[(&ExtensionFile, &LocalExtension, ExtensionEdit)],
) -> Option<Listing> {
    listed_name(name).filter(|listing| {
        let mut items = changes.iter().map(|(_, item, _)| item);
        items.all(|item| item.service.as_deref() == Some(listing.id))
    })
}

/// Characters that hide or reorder text could disguise what the agent asks.
fn plain_text(text: &str) -> String {
    text.chars()
        .filter(|c| {
            !matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
        })
        .collect()
}

/// The harnesses the agent named are chosen at first. The user can change them.
fn left_out(files: &[ExtensionFile], change: &ProposedChange) -> BTreeSet<String> {
    let ProposedChange::AddServer { instances, .. } = change else {
        return BTreeSet::new();
    };
    files
        .iter()
        .filter(|file| !file.instances.iter().any(|id| instances.contains(id)))
        .map(|file| file.id.clone())
        .collect()
}

/// The colors of a control that `filled` paints. Its hover stays the same color.
fn solid(color: Hsla, p: Palette) -> Palette {
    Palette {
        hover: color.opacity(0.9),
        ..p
    }
}

fn filled(button: Stateful<Div>, color: Hsla, text: Hsla, p: Palette) -> Stateful<Div> {
    sized(button, 32., p).bg(color).text_color(text)
}

fn standing(button: Stateful<Div>, p: Palette) -> Stateful<Div> {
    outlined(button, p).h(px(32.))
}

impl Conversation {
    pub(super) fn proposal_card(&self, cx: &mut ViewCx) -> Option<Entity<ProposalCard>> {
        let session = self.session.as_ref()?;
        let attention = self.services.attention.clone();
        // Without a history nothing is known, so the card waits for it.
        let Some(proposal) = self.control()?.extension_proposal.as_ref() else {
            // An event can be missed while the history is read again.
            if attention.read(cx).proposals.contains_key(session) {
                attention.update(cx, |attention, cx| attention.drop_proposal(session, cx));
            }
            return None;
        };
        let known = attention.read(cx).proposals.get(session);
        if let Some(card) = known
            && card.read(cx).proposal == *proposal
        {
            return Some(card.clone());
        }
        let proposal = proposal.clone();
        let workspace = self.summary(cx)?.workspace.clone();
        let engine = self.workspace.clone();
        let (tab, model) = (self.key, self.services.model.clone());
        let card = attention.update(cx, |attention, cx| {
            let owner = cx.weak_entity();
            let left = attention.left.take();
            let took_place = attention.proposals.contains_key(session)
                || left.is_some_and(|(id, at)| id == *session && at.elapsed() < SETTLE);
            attention.drop_proposal(session, cx);
            let card = cx.new(|cx| {
                let mut card = ProposalCard {
                    tab,
                    workspace,
                    engine,
                    model,
                    notices: attention.notices.clone(),
                    attention: owner,
                    reason: proposal.reason.as_deref().map(plain_text),
                    proposal,
                    replaced: took_place.then(Instant::now),
                    known: None,
                    focus: cx.focus_handle(),
                    inventory: None,
                    reading: None,
                    project: String::new(),
                    skipped: BTreeSet::new(),
                    results: Vec::new(),
                    sign_ins: HashMap::new(),
                    progress: Progress::Review,
                    fault: None,
                    closing: false,
                };
                card.read_files(cx);
                card
            });
            // The pane around the card keeps its size until it hears of a change.
            cx.observe(&card, |_, _, cx| cx.notify()).detach();
            attention.proposals.insert(session.clone(), card.clone());
            card
        });
        Some(card)
    }
}

impl Attention {
    /// Ends the card of a request that is gone. A sign-in must not wait on
    /// where nobody can cancel it.
    pub(in crate::desktop) fn drop_proposal(&mut self, session: &str, cx: &mut Context<Self>) {
        if let Some(card) = self.proposals.remove(session) {
            card.update(cx, |card, _| card.sign_ins.clear());
            self.left = Some((session.to_owned(), Instant::now()));
        }
    }

    pub(in crate::desktop) fn proposal_changed(
        &mut self,
        session: &str,
        proposal: Option<&ExtensionProposal>,
        cx: &mut Context<Self>,
    ) {
        let card = self.proposals.get(session);
        if card.is_some_and(|card| Some(&card.read(cx).proposal) != proposal) {
            self.drop_proposal(session, cx);
        }
    }
}

impl ProposalCard {
    /// A click meant for the card before this one must not approve this one.
    fn settled(&self) -> bool {
        self.replaced.is_none_or(|at| at.elapsed() >= SETTLE)
    }

    fn take(&mut self, inventory: ExtensionInventory) {
        if self.inventory.is_none() {
            self.skipped = left_out(&inventory.files, &self.proposal.change);
        }
        match &self.proposal.change {
            // A change can take effect and still answer with an error.
            ProposedChange::AddServer { name, url, .. } => {
                for (id, outcome) in &mut self.results {
                    let mut files = inventory.files.iter();
                    if matches!(outcome, Outcome::Failed(_))
                        && let Some(file) = files.find(|file| file.id == *id)
                        && saved(file, name, url).is_some()
                    {
                        *outcome = Outcome::Added;
                    }
                }
            }
            ProposedChange::ChangeServer {
                name,
                action,
                entries,
            } => {
                let changes = pending(&inventory.files, entries, *action);
                // Once the change is made, the card keeps what it said before.
                if !changes.is_empty() {
                    self.known = recognized(name, &changes);
                }
            }
        }
        self.inventory = Some(inventory);
    }

    fn read_files(&mut self, cx: &mut Context<Self>) {
        let engine = self.engine.clone();
        let named = match &self.proposal.change {
            ProposedChange::ChangeServer { entries, .. } => entries.clone(),
            ProposedChange::AddServer { .. } => Vec::new(),
        };
        let work = tokio::task::spawn_blocking(move || {
            engine.extension_inventory().map(|mut inventory| {
                // Calls in the process bypass serde. Keep the privacy boundary
                // of the wire, except for the servers that the user reviews here.
                for file in &mut inventory.files {
                    for entry in &mut file.entries {
                        let asked = |n: &ProposedEntry| n.file == file.id && n.name == entry.name;
                        if !named.iter().any(asked) {
                            entry.address = None;
                        }
                    }
                }
                inventory
            })
        });
        self.reading = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |card, cx| {
                card.reading = None;
                // Without files the card says that it could not read them.
                if let Ok(Ok(inventory)) = result {
                    card.take(inventory);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    #[cfg(all(test, feature = "driver", target_os = "macos"))]
    pub(super) fn show_files(
        &mut self,
        files: Vec<ExtensionFile>,
        sign_in: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        self.reading = None;
        self.take(ExtensionInventory {
            files,
            sign_in,
            ..Default::default()
        });
        cx.notify();
    }

    #[cfg(all(test, feature = "driver", target_os = "macos"))]
    pub(super) fn heading(&self, cx: &Context<Self>) -> String {
        self.content(Palette::current(cx), cx).title
    }

    fn files(&self) -> &[ExtensionFile] {
        self.inventory
            .as_ref()
            .map_or(&[], |inventory| &inventory.files)
    }

    /// The card is finished. Declining keeps every file as it is.
    fn resolve(&mut self, accepted: bool, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        self.closing = true;
        // Nobody can cancel a sign-in once the card is out of sight.
        self.sign_ins.clear();
        cx.notify();
        let (session, id) = (self.proposal.session_id.clone(), self.proposal.id.clone());
        let (engine, notices) = (self.engine.clone(), self.notices.clone());
        let job = tokio::task::spawn_blocking(move || {
            engine.resolve_extension_proposal(&session, &id, accepted)
        });
        cx.spawn(async move |this, cx| {
            let result = job.await.map_err(|e| e.to_string()).and_then(|r| r);
            if let Err(error) = result {
                let _ = this.update(cx, |card, cx| {
                    card.closing = false;
                    notices.show(error, cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Opens the changed server on the Extensions page.
    fn show(&mut self, file: &str, name: &str, cx: &mut Context<Self>) {
        let instance = self
            .files()
            .iter()
            .find(|entry| entry.id == file)
            .and_then(|entry| entry.instances.first())
            .cloned();
        self.resolve(true, cx);
        let Some(instance) = instance else {
            return;
        };
        let ask = Ask::Extension {
            tab: self.tab,
            instance,
            workspace: self.workspace.clone(),
            name: name.to_owned(),
        };
        let _ = self.attention.update(cx, |_, cx| cx.emit(ask));
    }

    fn saving(&self) -> bool {
        let mut results = self.results.iter();
        results.any(|(_, result)| matches!(result, Outcome::Saving))
    }

    pub(super) fn record(&mut self, file: &str, outcome: Outcome) {
        match self.results.iter_mut().find(|(id, _)| id == file) {
            Some((_, result)) => *result = outcome,
            None => self.results.push((file.to_owned(), outcome)),
        }
    }

    fn sign_in(&mut self, request: ServerSignIn, revision: String, cx: &mut Context<Self>) {
        let file = request.id.clone();
        let waiting = matches!(self.sign_ins.get(&file), Some(SignIn::Waiting { .. }));
        if waiting || self.closing || self.reading.is_some() {
            return;
        }
        let engine = self.engine.clone();
        // Leaving the set aborts its work, which stops the waiting harness.
        let mut work = tokio::task::JoinSet::new();
        work.spawn(async move { engine.sign_in_to_server(request, revision).await });
        let id = file.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = match work.join_next().await {
                Some(Ok(result)) => result,
                _ => Err("The request stopped.".into()),
            };
            let _ = this.update(cx, |card, cx| {
                let state = match result {
                    Ok(()) => SignIn::Done,
                    Err(error) => {
                        // The file may have changed since. Another try needs
                        // its present revision.
                        card.read_files(cx);
                        SignIn::Failed(error)
                    }
                };
                card.sign_ins.insert(id, state);
                cx.notify();
            });
        });
        self.sign_ins
            .insert(file, SignIn::Waiting { _task: Some(task) });
        cx.notify();
    }

    #[cfg(all(test, feature = "driver", target_os = "macos"))]
    pub(super) fn show_sign_in(&mut self, state: SignIn, cx: &mut Context<Self>) {
        self.sign_ins.insert("profile".into(), state);
        cx.notify();
    }

    fn add(&mut self, files: Vec<String>, cx: &mut Context<Self>) {
        let ProposedChange::AddServer { name, url, .. } = &self.proposal.change else {
            return;
        };
        if !self.settled() || self.saving() || self.closing || self.reading.is_some() {
            return;
        }
        let edit = ExtensionEdit::AddServer {
            name: name.clone(),
            url: url.clone(),
            enabled: true,
        };
        let changes: Vec<_> = self
            .files()
            .iter()
            .filter(|file| files.contains(&file.id) && accepts_servers(file))
            .map(|file| self.change(file, edit.clone()))
            .collect();
        for change in &changes {
            self.record(&change.id, Outcome::Saving);
        }
        let engine = self.engine.clone();
        // Each harness keeps its own file, so one failure leaves the others in
        // place. A confirmed change also goes on when the card is gone.
        cx.spawn(async move |this, cx| {
            for change in changes {
                let file = change.id.clone();
                let outcome = match write(&engine, change).await {
                    Ok(()) => Outcome::Added,
                    Err(error) => Outcome::Failed(error),
                };
                let _ = this.update(cx, |card, cx| {
                    card.record(&file, outcome);
                    cx.notify();
                });
            }
            let _ = this.update(cx, |card, cx| card.read_files(cx));
        })
        .detach();
        cx.notify();
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        let ProposedChange::ChangeServer {
            action, entries, ..
        } = &self.proposal.change
        else {
            return;
        };
        let review = matches!(self.progress, Progress::Review);
        if !self.settled() || !review || self.closing || self.reading.is_some() {
            return;
        }
        let changes: Vec<_> = pending(self.files(), entries, *action)
            .into_iter()
            .map(|(file, _, edit)| self.change(file, edit))
            .collect();
        if changes.is_empty() {
            return;
        }
        // Each change names the file it was reviewed in. The first one written
        // makes the others stale, and would leave half of the work done.
        if repeats_a_file(&changes) {
            self.fault = Some(SEVERAL_IN_ONE_FILE.into());
            return cx.notify();
        }
        self.progress = Progress::Busy;
        self.fault = None;
        let engine = self.engine.clone();
        cx.spawn(async move |this, cx| {
            let mut result = Ok(());
            for change in changes {
                result = write(&engine, change).await;
                if result.is_err() {
                    break;
                }
            }
            let _ = this.update(cx, |card, cx| {
                card.progress = match &result {
                    Ok(()) => Progress::Done,
                    Err(_) => Progress::Review,
                };
                card.fault = result.err();
                card.read_files(cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn change(&self, file: &ExtensionFile, edit: ExtensionEdit) -> ExtensionChange {
        // The engine names the agent behind a server that it adds.
        let adds = matches!(edit, ExtensionEdit::AddServer { .. });
        ExtensionChange {
            id: file.id.clone(),
            revision: file.revision.clone(),
            edit,
            proposal: adds.then(|| self.proposal.id.clone()),
        }
    }

    fn act(
        &self,
        id: &str,
        label: impl Into<SharedString>,
        p: Palette,
        cx: &Context<Self>,
        act: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let id = format!("extension-{id}-{}", self.tab);
        button(id, label, p, cx, move |card, _, cx| act(card, cx))
    }

    fn not_now(&self, busy: bool, p: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let decline = self.act("decline", "Not now", p, cx, move |card, cx| {
            if !busy {
                card.resolve(false, cx);
            }
        });
        standing(decline, p).when(busy || self.closing, unavailable)
    }

    fn done(&self, accepted: bool, p: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let done = self.act("done", "Done", solid(p.accent, p), cx, move |card, cx| {
            card.resolve(accepted, cx)
        });
        filled(done, p.accent, p.accent_text, p).when(self.closing, unavailable)
    }

    fn view_saved(&self, file: &str, name: &str, p: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let (file, name) = (file.to_owned(), name.to_owned());
        let view = self.act("view", "View in Extensions", p, cx, move |card, cx| {
            card.show(&file, &name, cx)
        });
        standing(view, p).when(self.closing, unavailable)
    }

    fn gone(&self, title: String, p: Palette, cx: &Context<Self>) -> Content {
        let dismiss = self.act("dismiss", "Dismiss", solid(p.accent, p), cx, |card, cx| {
            card.resolve(false, cx)
        });
        Content {
            title,
            busy: false,
            cancel: Some(false),
            body: column()
                .child("This setup has changed since the request. Nothing is left to apply."),
            actions: vec![filled(dismiss, p.accent, p.accent_text, p)],
        }
    }

    fn unread(&self, title: String, p: Palette, cx: &Context<Self>) -> Content {
        let loading = self.reading.is_some();
        let body = column().map(|body| {
            if loading {
                body.text_color(p.muted).child("Reading local extensions…")
            } else {
                body.child("Could not read local extensions.")
            }
        });
        let again = self.act("retry", "Try again", solid(p.accent, p), cx, |card, cx| {
            if card.reading.is_none() {
                card.read_files(cx);
            }
        });
        Content {
            title,
            busy: false,
            cancel: Some(false),
            body,
            actions: vec![
                filled(again, p.accent, p.accent_text, p).when(loading, unavailable),
                self.not_now(false, p, cx),
            ],
        }
    }

    /// The server and where it comes from.
    fn server(&self, url: &str, listing: Option<&Listing>, p: Palette) -> Div {
        let verified = listing.is_some();
        let trust = if verified {
            "Verified address"
        } else {
            "Not reviewed by ByteBite"
        };
        let logo = server_logo(listing.map_or("", |listing| listing.id), false, p);
        let about =
            listing.map(|listing| div().text_color(p.foreground).child(listing.description));
        row().gap(px(12.)).child(logo).child(
            fill()
                .text_color(p.muted)
                .children(about)
                .child(
                    row()
                        .gap(px(4.))
                        .when(verified, |el| el.child(mark("shield-check", 14., p.muted)))
                        .child(trust),
                )
                .child(url.to_owned()),
        )
    }

    fn targets(&self, model: &Model) -> Vec<Target<'_>> {
        let projects = &model.snapshot.projects;
        self.files()
            .iter()
            .filter(|file| {
                let project = file.project_id.as_ref();
                accepts_servers(file)
                    && project.is_none_or(|id| projects.iter().any(|p| &p.id == id))
            })
            .filter_map(|file| {
                let readers = file.instances.iter().filter_map(|id| harness(model, id));
                let (names, providers): (Vec<_>, Vec<_>) = readers.unzip();
                (!names.is_empty()).then(|| Target {
                    file,
                    names: joined(&names),
                    providers,
                })
            })
            .collect()
    }

    fn outcome(&self, file: &str) -> Option<&Outcome> {
        let mut results = self.results.iter();
        results.find(|(id, _)| id == file).map(|(_, result)| result)
    }

    fn adding(
        &self,
        agent: &str,
        (name, url): (&str, &str),
        instances: &[String],
        p: Palette,
        cx: &Context<Self>,
    ) -> Content {
        let model = self.model.read(cx);
        let heading = title(agent, &self.proposal.change, None);
        if !valid_server(name, url) {
            return self.gone(heading, p, cx);
        }
        let key = endpoint(url);
        let targets = self.targets(model);
        let has =
            |target: &Target| {
                matches!(self.outcome(&target.file.id), Some(Outcome::Added))
                    || target.file.entries.iter().any(|entry| {
                        entry.kind == ExtensionKind::McpServer && entry.endpoint == key
                    })
            };
        let scoped: Vec<_> = targets
            .iter()
            .filter(|t| t.file.project_id.as_deref().unwrap_or_default() == self.project)
            .collect();
        let chosen: Vec<_> = scoped
            .iter()
            .filter(|t| !self.skipped.contains(&t.file.id) && !has(t))
            .map(|t| t.file.id.clone())
            .collect();
        let reviewing = self.results.is_empty();
        let working = self.saving();
        // A card that was restored can find its work already done.
        let asked = || {
            targets.iter().filter(|t| {
                t.file.project_id.is_none()
                    && t.file.instances.iter().any(|i| instances.contains(i))
            })
        };
        let present = reviewing && asked().next().is_some() && asked().all(has);
        let failed: Vec<_> = targets
            .iter()
            .filter(|t| matches!(self.outcome(&t.file.id), Some(Outcome::Failed(_))))
            .map(|t| t.names.clone())
            .collect();
        // A file that became unreadable is no longer listed, but still failed.
        let lost: Vec<_> = self
            .results
            .iter()
            .filter(|(id, _)| !targets.iter().any(|target| target.file.id == *id))
            .filter_map(|(_, outcome)| match outcome {
                Outcome::Failed(error) => Some(error.clone()),
                _ => None,
            })
            .collect();
        let failures = failed.len() + lost.len();
        let listing = listed_address(url);
        let shown = shown_name(listing.as_ref(), name);

        let mut body = column().gap(px(12.));
        if reviewing {
            body = body
                .children(self.reason.clone().map(|text| div().child(text)))
                .child(self.server(url, listing.as_ref(), p))
                .child(self.destinations(&targets, &scoped, &has, p, cx));
            if listing.is_none() {
                body = body.child(div().text_color(p.foreground.blend(p.warning.opacity(0.7))).child(
                    "Only add this if you trust its publisher. It can receive what an agent \
                     sends to its tools.",
                ));
            }
        } else {
            body = body
                .child(
                    div()
                        .text_color(p.muted)
                        .child("New sessions can use it. Restart open sessions to use it there."),
                )
                .child(self.answers(&targets, (name, url), listing.as_ref(), p, cx))
                .children(lost.into_iter().map(|error| {
                    div().text_color(p.danger).child(format!(
                        "A settings file could not be changed, and is no longer listed. {error}"
                    ))
                }));
            if !failed.is_empty() && !working {
                body = body.child(div().text_color(p.muted).child(format!(
                    "{} kept its previous settings. The other harnesses are not affected.",
                    joined(&failed)
                )));
            }
            if listing.is_none() && self.project.is_empty() && !working {
                body = body.child(
                    div()
                        .text_color(p.muted)
                        .child("Sign in only if this server uses an account."),
                );
            }
        }

        let title = if reviewing && !present {
            heading
        } else if working {
            format!("Setting up {shown}")
        } else if failures > 0 {
            "Some harnesses need attention".into()
        } else {
            format!("{shown} is added")
        };
        let finished = (!reviewing && !working) || (present && chosen.is_empty());
        let actions = if finished {
            let saved = targets
                .iter()
                .find(|t| matches!(self.outcome(&t.file.id), Some(Outcome::Added)));
            let mut actions = vec![self.done(failures < self.results.len() || present, p, cx)];
            actions.extend(saved.map(|t| self.view_saved(&t.file.id, name, p, cx)));
            actions
        } else {
            let label = match chosen.len() {
                _ if working => "Adding…".into(),
                2.. => format!("Add to {} harnesses", chosen.len()),
                _ => "Add".into(),
            };
            let ready = reviewing && !chosen.is_empty() && self.reading.is_none() && !self.closing;
            let add = self.act("add", label, solid(p.accent, p), cx, move |card, cx| {
                if ready && card.results.is_empty() {
                    card.add(chosen.clone(), cx);
                }
            });
            vec![
                filled(add, p.accent, p.accent_text, p).when(!ready, unavailable),
                self.not_now(working, p, cx),
            ]
        };
        Content {
            title,
            busy: working,
            cancel: reviewing.then_some(present),
            body,
            actions,
        }
    }

    fn destinations(
        &self,
        targets: &[Target],
        scoped: &[&Target],
        has: &dyn Fn(&Target) -> bool,
        p: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let model = self.model.read(cx);
        let projects: Vec<_> = model
            .snapshot
            .projects
            .iter()
            .filter(|project| {
                let mut files = targets.iter().map(|t| t.file.project_id.as_ref());
                files.any(|id| id == Some(&project.id))
            })
            .map(|project| (project.id.clone(), project.name.clone()))
            .collect();
        let mut list = column()
            .id(format!("extension-harnesses-{}", self.tab))
            .role(Role::Group)
            .aria_label("Harnesses");
        for (index, target) in scoped.iter().enumerate() {
            let installed = has(target);
            let checked = installed || !self.skipped.contains(&target.file.id);
            let id = target.file.id.clone();
            let row = action(
                format!("extension-harness-{}-{index}", self.tab),
                target.names.clone(),
                Palette {
                    hover: transparent_black(),
                    ..p
                },
                cx,
                move |card: &mut Self, _, cx| {
                    if installed {
                        return;
                    }
                    if !card.skipped.remove(&id) {
                        card.skipped.insert(id.clone());
                    }
                    cx.notify();
                },
            )
            .role(Role::CheckBox)
            .aria_toggled(checked.into())
            .w_full()
            .h_auto()
            .min_h(px(44.))
            .flex_wrap()
            .gap(px(12.))
            .rounded(px(0.))
            .when(index + 1 < scoped.len(), |row| {
                row.border_b_1().border_color(p.border)
            })
            .when(installed, |row| row.tab_stop(false).cursor_default())
            .child(checkbox(checked, installed, p))
            .children(marks(target, p, cx))
            .child(target.names.clone())
            .child(
                div()
                    .ml_auto()
                    .min_w_0()
                    .text_color(p.muted)
                    .child(if installed {
                        "Already added".to_owned()
                    } else {
                        target.file.source.clone()
                    }),
            );
            list = list.child(row);
        }
        column()
            .gap(px(12.))
            .child(
                row()
                    .flex_wrap()
                    .justify_between()
                    .gap(px(8.))
                    .child("Use in")
                    .child(self.project_menu(projects, p, cx)),
            )
            .when(!scoped.is_empty(), |el| el.child(list))
            .when(scoped.is_empty(), |el| {
                el.child(
                    div()
                        .text_color(p.muted)
                        .child("No harness configuration can be changed here."),
                )
            })
            .when(!self.project.is_empty(), |el| {
                el.child(div().text_color(p.muted).child(
                    "Saved in the project folder. Git can share these files with other people.",
                ))
            })
    }

    fn project_menu(
        &self,
        projects: Vec<(String, String)>,
        p: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let all = ("".to_owned(), "All projects".to_owned());
        let projects: Vec<_> = std::iter::once(all).chain(projects).collect();
        let current = projects
            .iter()
            .find(|(id, _)| *id == self.project)
            .map_or("All projects", |(_, name)| name.as_str())
            .to_owned();
        let chosen = self.project.clone();
        let card = cx.weak_entity();
        Button::new(SharedString::from(format!(
            "extension-project-{}",
            self.tab
        )))
        .small()
        .h(px(28.))
        .max_w_full()
        .px_2()
        .rounded(px(8.))
        .bg(p.background)
        .border_color(p.input)
        .text_color(p.foreground)
        .accessibility_label(format!("Use in: {current}"))
        .child(
            row()
                .gap(px(8.))
                .text_size(px(p.ui_size))
                .child(div().min_w_0().truncate().child(current))
                .child(mark("chevron-down", 16., p.muted)),
        )
        .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
            menu = menu.min_w(px(192.)).max_h(px(320.)).scrollable(true);
            for (id, name) in projects.clone() {
                let card = card.clone();
                let item = PopupMenuItem::new(name).checked(id == chosen);
                menu = menu.item(item.on_click(move |_, _, cx| {
                    let _ = card.update(cx, |card, cx| {
                        if card.results.is_empty() {
                            card.project.clone_from(&id);
                            cx.notify();
                        }
                    });
                }));
            }
            menu
        })
    }

    /// What each harness answered.
    fn answers(
        &self,
        targets: &[Target],
        (name, url): (&str, &str),
        listing: Option<&Listing>,
        p: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let working = self.saving();
        let signs_in = listing.is_none_or(|listing| listing.signs_in);
        let mut list = column()
            .id(format!("extension-results-{}", self.tab))
            .role(Role::Status);
        let shown: Vec<_> = targets
            .iter()
            .filter_map(|target| Some((target, self.outcome(&target.file.id)?)))
            .collect();
        for (index, (target, outcome)) in shown.iter().enumerate() {
            let note = |text: &'static str| div().text_color(p.muted).child(text);
            let line = row()
                .min_h(px(44.))
                .flex_wrap()
                .gap(px(12.))
                .py(px(4.))
                .when(index + 1 < shown.len(), |row| {
                    row.border_b_1().border_color(p.border)
                })
                .children(marks(target, p, cx))
                .child(div().mr_auto().child(target.names.clone()));
            list = list.child(match outcome {
                Outcome::Saving => line.child(
                    row()
                        .gap(px(6.))
                        .child(mark("clock", 14., p.muted))
                        .child(note("Adding…")),
                ),
                Outcome::Failed(error) => {
                    let id = target.file.id.clone();
                    let again = self
                        .act(
                            &format!("again-{index}"),
                            "Try again",
                            p,
                            cx,
                            move |card, cx| card.add(vec![id.clone()], cx),
                        )
                        .aria_label(format!("Try again for {}", target.names));
                    let waiting = working || self.reading.is_some();
                    line.child(outlined(again, p).when(waiting, unavailable))
                        .child(
                            div()
                                .id(format!("extension-fault-{}-{index}", self.tab))
                                .role(Role::Alert)
                                .w_full()
                                .text_color(p.danger)
                                .child(error.clone()),
                        )
                }
                Outcome::Added if target.file.writer == Some(ExtensionWriter::ProjectServers) => {
                    line.child(note("Claude Code asks before using it"))
                }
                Outcome::Added => {
                    let saved = saved(target.file, name, url)
                        .filter(|_| signs_in && target.file.project_id.is_none());
                    match saved {
                        Some(item) => line.children(self.account(
                            target,
                            item,
                            shown_name(listing, name),
                            index,
                            p,
                            cx,
                        )),
                        None => line.child(settled("Added", p)),
                    }
                }
            });
        }
        list
    }

    /// The sign-in of one harness. The harness opens the browser and keeps the
    /// credentials.
    fn account(
        &self,
        target: &Target,
        item: &LocalExtension,
        name: &str,
        index: usize,
        p: Palette,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let (file, names) = (target.file, &target.names);
        let able = self.inventory.iter().flat_map(|all| &all.sign_in);
        let instance = file
            .instances
            .iter()
            .find(|id| able.clone().any(|other| other == *id))
            .filter(|_| item.endpoint.is_some());
        let Some(instance) = instance else {
            let text = format!("Sign in from {names}");
            return vec![div().text_color(p.muted).child(text).into_any_element()];
        };
        let progress = self.sign_ins.get(&file.id);
        match progress {
            Some(SignIn::Waiting { .. }) => {
                let id = file.id.clone();
                let cancel = self
                    .act(
                        &format!("sign-in-cancel-{index}"),
                        "Cancel",
                        p,
                        cx,
                        move |card, cx| {
                            card.sign_ins.remove(&id);
                            cx.notify();
                        },
                    )
                    .aria_label(format!("Cancel sign-in to {name} for {names}"));
                return vec![
                    row()
                        .gap(px(8.))
                        .text_color(p.muted)
                        .child(mark("clock", 14., p.muted))
                        .child("Finish in your browser")
                        .child(sized(cancel, 28., p))
                        .into_any_element(),
                ];
            }
            Some(SignIn::Done) => return vec![settled("Signed in", p).into_any_element()],
            Some(SignIn::Failed(_)) | None => {}
        }
        let request = ServerSignIn {
            instance: instance.clone(),
            id: file.id.clone(),
            name: item.name.clone(),
        };
        let revision = file.revision.clone();
        let label = if progress.is_some() {
            "Try sign-in again"
        } else {
            "Sign in"
        };
        let start = self
            .act(
                &format!("sign-in-{index}"),
                label,
                p,
                cx,
                move |card, cx| card.sign_in(request.clone(), revision.clone(), cx),
            )
            .aria_label(format!("Sign in to {name} for {names}"));
        let waiting = self.closing || self.reading.is_some();
        let mut shown = vec![
            outlined(start, p)
                .when(waiting, unavailable)
                .into_any_element(),
        ];
        if let Some(SignIn::Failed(error)) = progress {
            shown.push(
                div()
                    .id(format!("extension-sign-in-fault-{}-{index}", self.tab))
                    .role(Role::Alert)
                    .w_full()
                    .text_color(p.danger)
                    .child(error.clone())
                    .into_any_element(),
            );
        }
        shown
    }

    fn changing(
        &self,
        agent: &str,
        (name, action, entries): (&str, ServerAction, &[ProposedEntry]),
        p: Palette,
        cx: &Context<Self>,
    ) -> Content {
        let heading = title(agent, &self.proposal.change, self.known.as_ref());
        let remove = action == ServerAction::Remove;
        let listing = self.known.as_ref();
        let shown = shown_name(listing, name);
        if matches!(self.progress, Progress::Done) {
            let state = match action {
                ServerAction::Remove => "was removed",
                ServerAction::TurnOn => "is on",
                ServerAction::TurnOff => "is off",
            };
            let mut actions = vec![self.done(true, p, cx)];
            if let Some(entry) = entries.first().filter(|_| !remove) {
                actions.push(self.view_saved(&entry.file, name, p, cx));
            }
            return Content {
                title: format!("{shown} {state}"),
                busy: false,
                cancel: None,
                body: column()
                    .text_color(p.muted)
                    .child("Restart open sessions to load the change."),
                actions,
            };
        }
        let busy = matches!(self.progress, Progress::Busy);
        let loading = self.reading.is_some();
        let changes = pending(self.files(), entries, action);
        if changes.is_empty() && !busy && !loading {
            return self.gone(heading, p, cx);
        }
        let model = self.model.read(cx);
        let readers: Vec<_> = changes
            .iter()
            .flat_map(|(file, ..)| &file.instances)
            .filter_map(|id| Some(harness(model, id)?.0))
            .collect();
        let effect = match action {
            ServerAction::TurnOn => "Turn it on in",
            ServerAction::TurnOff => "Turn it off in",
            ServerAction::Remove => "Remove its entry, including any headers saved with it, from",
        };
        let effect = format!(
            "{effect} {}. Other harnesses stay as they are.",
            joined(&readers)
        );
        // A server that is not in the directory shows where it leads.
        let addresses: BTreeSet<_> = match listing {
            Some(_) => BTreeSet::new(),
            None => changes
                .iter()
                .filter_map(|(_, item, _)| item.address.clone())
                .collect(),
        };
        let addresses = addresses
            .into_iter()
            .map(|url| div().text_color(p.muted).child(url));
        let fault = self.fault.clone().map(|error| {
            div()
                .id(format!("extension-fault-{}", self.tab))
                .role(Role::Alert)
                .text_color(p.danger)
                .child(error)
        });
        let body = column()
            .gap(px(12.))
            .children(self.reason.clone().map(|text| div().child(text)))
            .child(
                row()
                    .gap(px(12.))
                    .child(server_logo(
                        listing.map_or("", |listing| listing.id),
                        false,
                        p,
                    ))
                    .child(fill().child(effect).children(addresses)),
            )
            .children(fault);
        let label = match action {
            _ if busy => "Applying…",
            ServerAction::Remove => "Remove",
            _ => "Apply change",
        };
        let ready = !busy && !loading && !self.closing;
        let (color, text) = if remove {
            (p.danger, if p.dark { p.background } else { white() })
        } else {
            (p.accent, p.accent_text)
        };
        let apply = self.act("apply", label, solid(color, p), cx, |card, cx| {
            card.apply(cx)
        });
        Content {
            title: heading,
            busy,
            cancel: Some(false),
            body,
            actions: vec![
                filled(apply, color, text, p).when(!ready, unavailable),
                self.not_now(busy, p, cx),
            ],
        }
    }

    fn content(&self, p: Palette, cx: &Context<Self>) -> Content {
        let agent = harness(self.model.read(cx), &self.proposal.provider_instance)
            .map_or_else(|| "The agent".into(), |(name, _)| name);
        if self.inventory.is_none() {
            return self.unread(title(&agent, &self.proposal.change, None), p, cx);
        }
        match &self.proposal.change {
            ProposedChange::AddServer {
                name,
                url,
                instances,
            } => self.adding(&agent, (name, url), instances, p, cx),
            ProposedChange::ChangeServer {
                name,
                action,
                entries,
            } => self.changing(&agent, (name, *action, entries), p, cx),
        }
    }
}

async fn write(engine: &LocalWorkspace, change: ExtensionChange) -> Result<(), String> {
    let engine = engine.clone();
    // Its own task, so a closed window does not cut a change off halfway.
    tokio::spawn(async move { engine.apply_extension(change).await })
        .await
        .unwrap_or_else(|_| {
            Err("The result is unknown. Check local settings before retrying.".into())
        })
}

fn settled(text: &'static str, p: Palette) -> Div {
    row()
        .gap(px(6.))
        .text_color(p.muted)
        .child(mark("check-lg", 14., p.muted))
        .child(text)
}

fn marks(target: &Target, p: Palette, cx: &App) -> Vec<Div> {
    let colors = cx.global::<Appearance>().preferences.provider_colors;
    let providers = target.providers.iter();
    providers
        .map(|provider| sidebar::provider_mark(provider, colors, p).size(px(16.)))
        .collect()
}

fn checkbox(checked: bool, fixed: bool, p: Palette) -> Div {
    row()
        .justify_center()
        .flex_none()
        .size(px(16.))
        .rounded(px(4.))
        .border_1()
        .border_color(if checked { p.accent } else { p.input })
        .when(checked, |el| {
            el.bg(p.accent).child(mark("check-lg", 12., p.accent_text))
        })
        .when(fixed, |el| el.opacity(0.5))
}

impl Render for ProposalCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(cx);
        let content = self.content(p, cx);
        let cancel = content.cancel.filter(|_| !content.busy && !self.closing);
        let close = content.cancel.map(|accepted| {
            icon(
                format!("extension-cancel-{}", self.tab),
                "Cancel request",
                "x",
                p,
                cx,
                move |card: &mut Self, _, cx| {
                    if !card.saving() && !matches!(card.progress, Progress::Busy) {
                        card.resolve(accepted, cx);
                    }
                },
            )
            .size(px(24.))
            .mt(px(-2.))
            .mr(px(-6.))
            .when(cancel.is_none(), unavailable)
        });
        let shade = black().opacity(if p.dark { 0.35 } else { 0.05 });
        column()
            .id(format!("extension-request-{}", self.tab))
            .track_focus(&self.focus)
            .role(Role::Region)
            .aria_label("Extension request")
            .aria_description(content.title.clone())
            .on_key_down(cx.listener(move |card, event: &KeyDownEvent, _, cx| {
                let plain = !event.is_held && !event.keystroke.modifiers.modified();
                if event.keystroke.key == "escape"
                    && plain
                    && let Some(accepted) = cancel
                {
                    cx.stop_propagation();
                    card.resolve(accepted, cx);
                }
            }))
            .w_full()
            .rounded(px(12.))
            .border_1()
            .border_color(p.agent_question().opacity(0.5))
            .bg(p.popover)
            .shadow(vec![
                BoxShadow::new(px(0.), px(1.), shade).blur_radius(px(2.)),
            ])
            .text_size(px(p.ui_size))
            .line_height(relative(1.5))
            .text_color(p.foreground)
            .child(
                row()
                    .items_start()
                    .gap(px(8.))
                    .px(px(16.))
                    .pt(px(16.))
                    .child(mark("plugin", 16., p.agent_question()).mt(px(2.)))
                    .child(fill().font_weight(FontWeight::MEDIUM).child(content.title))
                    .children(close),
            )
            .child(
                div()
                    .id(format!("extension-body-{}", self.tab))
                    .max_h(px(384.))
                    .overflow_y_scroll()
                    .px(px(16.))
                    .pt(px(8.))
                    .child(content.body),
            )
            .child(
                row()
                    .flex_wrap()
                    .gap(px(8.))
                    .px(px(16.))
                    .pt(px(12.))
                    .pb(px(16.))
                    .children(content.actions),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // The gpui glob otherwise shadows the standard test attribute.
    use ::core::prelude::v1::test;
    use serde_json::json;

    fn file(
        id: &str,
        instance: &str,
        project: Option<&str>,
        entries: serde_json::Value,
    ) -> ExtensionFile {
        serde_json::from_value(json!({
            "id":id, "instances":[instance], "projectId":project, "source":"config.toml",
            "writer":"codex", "revision":"r", "owners":[], "library":false, "entries":entries
        }))
        .unwrap()
    }

    #[test]
    fn one_file_with_two_matching_servers_is_not_half_changed() {
        let change = |id: &str| ExtensionChange {
            id: id.into(),
            revision: "r".into(),
            edit: ExtensionEdit::RemoveServer {
                name: "docs".into(),
            },
            proposal: None,
        };
        assert!(!repeats_a_file(&[change("work"), change("home")]));
        assert!(repeats_a_file(&[
            change("work"),
            change("home"),
            change("work")
        ]));
    }

    #[test]
    fn a_change_reaches_only_the_named_profile_entries_that_differ() {
        let server = |name: &str, enabled: bool| json!({"kind":"mcpServer", "name":name, "plain":true, "enabled":enabled});
        let files = [
            file(
                "work",
                "a",
                None,
                json!([server("docs", false), server("other", false)]),
            ),
            file("home", "b", None, json!([server("docs", true)])),
            file("repo", "a", Some("app"), json!([server("docs", false)])),
        ];
        let named = ["work", "home", "repo"].map(|file| ProposedEntry {
            file: file.into(),
            name: "docs".into(),
        });
        let reached = |action| {
            pending(&files, &named, action)
                .into_iter()
                .map(|(file, ..)| file.id.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(reached(ServerAction::TurnOn), ["work"]);
        assert_eq!(reached(ServerAction::TurnOff), ["home"]);
        assert_eq!(reached(ServerAction::Remove), ["work", "home"]);
    }

    #[test]
    fn only_the_harnesses_the_agent_named_are_chosen_at_first() {
        let files = [
            file("work", "a", None, json!([])),
            file("home", "b", None, json!([])),
        ];
        let change = ProposedChange::AddServer {
            name: "docs".into(),
            url: "https://docs.invalid/mcp".into(),
            instances: vec!["a".into()],
        };
        assert_eq!(left_out(&files, &change), ["home".to_owned()].into());
    }
}
