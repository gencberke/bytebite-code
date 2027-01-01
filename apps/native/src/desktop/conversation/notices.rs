//! What the beta says above the composer: cleanup after a crash, a provider
//! that cannot take work, and an extension an agent asks for.
use super::*;
use bytebite_code_contracts::{
    ExtensionProposal, ProposedChange, ProviderCheck, ProviderCheckFailure, ProviderCompatibility,
    ProviderUpdate, ProviderUpdateState, ServerAction,
};
use bytebite_code_native::dispatch::{StatusAction, StatusRequests};
use bytebite_code_native::submissions::stops::ACK_TIMEOUT;
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use std::cell::RefCell;

/// What a notice asks of the window that shows it.
pub(in crate::desktop) enum Ask {
    Settings,
    Configure,
    Extensions(TabId),
}

/// Dismissals and pending clicks. Every pane of the window shares them.
pub(in crate::desktop) struct Attention {
    model: Entity<Model>,
    notices: Entity<Notices>,
    submissions: Entity<Submissions>,
    status_requests: Entity<StatusRequests>,
    dismissed: HashSet<String>,
    /// The check a click asked to repeat, until the engine answers.
    rechecking: RefCell<Option<ProviderCheck>>,
    declining: Option<String>,
    updating: bool,
}

impl EventEmitter<Ask> for Attention {}

impl Attention {
    pub(in crate::desktop) fn new(
        model: Entity<Model>,
        notices: Entity<Notices>,
        submissions: Entity<Submissions>,
        status_requests: Entity<StatusRequests>,
        cx: &mut Context<Self>,
    ) -> Self {
        // Usage refreshes pass through here too, and change nothing shown.
        cx.observe(&status_requests, |this, requests, cx| {
            let updating = requests.read(cx).updating();
            if std::mem::replace(&mut this.updating, updating) != updating {
                cx.notify();
            }
        })
        .detach();
        Self {
            model,
            notices,
            submissions,
            status_requests,
            dismissed: HashSet::new(),
            rechecking: RefCell::default(),
            declining: None,
            updating: false,
        }
    }

    fn checking(&self, check: &ProviderCheck) -> bool {
        let mut asked = self.rechecking.borrow_mut();
        if asked
            .as_ref()
            .is_some_and(|asked| asked.provider_instance == check.provider_instance)
            && asked.as_ref() != Some(check)
        {
            *asked = None;
        }
        check.checking || asked.is_some()
    }

    fn recheck(&mut self, instance: &str, cx: &mut Context<Self>) {
        let Some(check) = self.model.read(cx).check(instance).cloned() else {
            return;
        };
        if self.checking(&check) {
            return;
        }
        let command = Command::RecheckProvider {
            command_id: id(),
            provider_instance: instance.to_owned(),
        };
        if !self.submissions.send(Purpose::Other, command, cx) {
            return;
        }
        self.rechecking.replace(Some(check));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ACK_TIMEOUT).await;
            let _ = this.update(cx, |this, cx| {
                this.rechecking.take();
                cx.notify();
            });
        })
        .detach();
    }

    fn update_action(&self, check: &ProviderCheck, cx: &App) -> Option<StatusAction> {
        let snapshot = &self.model.read(cx).snapshot;
        StatusAction::update(
            &snapshot.epoch,
            &snapshot.provider_updates,
            &check.provider_instance,
            &check.provider,
        )
    }

    fn decline(
        &mut self,
        proposal: &ExtensionProposal,
        workspace: LocalWorkspace,
        cx: &mut Context<Self>,
    ) {
        if self.declining.is_some() {
            return;
        }
        self.declining = Some(proposal.id.clone());
        cx.notify();
        let (session, id) = (proposal.session_id.clone(), proposal.id.clone());
        let job = tokio::task::spawn_blocking(move || {
            workspace.resolve_extension_proposal(&session, &id, false)
        });
        cx.spawn(async move |this, cx| {
            let result = job.await.map_err(|e| e.to_string()).and_then(|r| r);
            let _ = this.update(cx, |this, cx| {
                this.declining = None;
                if let Err(error) = result {
                    this.notices.show(error, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// Why the provider in view cannot take the next message, or may not.
#[derive(Debug, PartialEq, Eq)]
enum Trouble {
    Updating {
        version: String,
    },
    Version {
        broken: bool,
        message: String,
        key: String,
    },
    Account {
        title: &'static str,
        message: String,
        key: String,
    },
}

impl Trouble {
    fn of(check: &ProviderCheck, update: Option<&ProviderUpdate>, session: bool) -> Option<Self> {
        if let Some(update) = update.filter(|u| u.state == ProviderUpdateState::Updating) {
            return Some(Self::Updating {
                version: update.latest_version.clone(),
            });
        }
        if check.checking {
            return None;
        }
        let available = check.availability.as_ref();
        let (broken, message) = match available.map(|a| &a.compatibility) {
            Some(ProviderCompatibility::Broken { message }) => (true, Some(message)),
            Some(ProviderCompatibility::Unsupported { message }) => (false, Some(message)),
            _ => (false, None),
        };
        if let Some(message) = message.filter(|_| broken || check.error.is_none()) {
            let version = available.map(|a| &a.version);
            return Some(Self::Version {
                broken,
                message: check.error.as_ref().unwrap_or(message).clone(),
                key: format!("version {:?}", (&check.provider_instance, version)),
            });
        }
        // New session names the failed check beside its own retry.
        let message = check.error.clone().filter(|_| session)?;
        let title = match check.failure {
            Some(ProviderCheckFailure::SignedOut) => "is not signed in",
            Some(ProviderCheckFailure::Missing) => "is not installed",
            _ => "could not be checked",
        };
        Some(Self::Account {
            title,
            key: format!("account {:?}", (&check.provider_instance, title, &message)),
            message,
        })
    }

    /// A broken version refuses work, so its notice stays.
    fn dismissal(&self) -> Option<&String> {
        match self {
            Self::Version {
                broken: false, key, ..
            }
            | Self::Account { key, .. } => Some(key),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Warning,
    Error,
}

fn toned(tone: Tone, title: String, body: String, actions: Vec<Stateful<Div>>, p: Palette) -> Div {
    let error = tone == Tone::Error;
    let (glyph, ink) = if error {
        ("exclamation-mark-circle", p.danger)
    } else {
        ("warning", p.warning)
    };
    let spoken = title.clone();
    let text = column()
        .gap(px(2.))
        .child(div().font_weight(FontWeight::MEDIUM).child(title.clone()))
        .child(div().text_color(faint(p)).child(body));
    let frame = div()
        .flex()
        .w_full()
        .gap(px(12.))
        .p(px(12.))
        .rounded(px(8.))
        .text_size(px(p.ui_size))
        .map(|frame| {
            if error {
                frame
                    .border_1()
                    .border_color(p.danger.opacity(0.3))
                    .bg(p.danger.opacity(0.05))
            } else {
                frame.bg(p.code)
            }
        })
        .child(mark(glyph, 16., ink).mt(px(2.)))
        .child(
            column()
                .flex_1()
                .gap(px(8.))
                .child(text)
                .when(!actions.is_empty(), |el| {
                    el.child(row().flex_wrap().gap(px(8.)).children(actions))
                }),
        );
    div().w_full().child(
        frame
            .id(SharedString::from(format!("notice-{title}")))
            .role(if error { Role::Alert } else { Role::Status })
            .aria_label(spoken),
    )
}

fn plain(text: String, clock: bool, p: Palette) -> Div {
    row()
        .w_full()
        .min_h(px(28.))
        .gap(px(4.))
        .px(px(4.))
        .text_size(px(p.ui_size))
        .text_color(faint(p))
        .when(clock, |el| el.child(mark("clock", 14., faint(p))))
        .child(fill().child(text))
}

fn outline(button: Stateful<Div>, p: Palette) -> Stateful<Div> {
    button.border_1().border_color(p.border)
}

impl Conversation {
    /// The notices of an open Session, above its queue and composer.
    pub(in crate::desktop) fn session_notices(&self, cx: &ViewCx) -> Option<Div> {
        self.session.as_ref()?;
        let p = Palette::current(cx);
        let notices = [
            self.cleanup_notice(p, cx),
            self.provider_notice(p, cx),
            self.proposal_card(p, cx),
        ];
        let mut shown = notices.into_iter().flatten().peekable();
        shown.peek()?;
        Some(column().w_full().gap(px(6.)).children(shown))
    }

    /// The same for New session, where the provider can also be checked again.
    pub(in crate::desktop) fn launch_notices(&self, cx: &ViewCx) -> Vec<Div> {
        let p = Palette::current(cx);
        self.cleanup_notice(p, cx)
            .into_iter()
            .chain(self.launch_connection(p, cx))
            .chain(self.provider_notice(p, cx))
            .collect()
    }

    fn cleanup_notice(&self, p: Palette, cx: &App) -> Option<Div> {
        let snapshot = &self.services.model.read(cx).snapshot;
        let error = snapshot.runtime_recovery_error.clone()?;
        if snapshot.runtime_cleaning {
            let body = "New work can start when this is done.".into();
            return Some(toned(Tone::Warning, error, body, vec![], p));
        }
        let title = "Earlier provider work could not be cleaned up";
        Some(toned(Tone::Error, title.into(), error, vec![], p))
    }

    fn update_of<'a>(&self, check: &ProviderCheck, cx: &'a App) -> Option<&'a ProviderUpdate> {
        let snapshot = &self.services.model.read(cx).snapshot;
        let mut entries = snapshot.provider_updates.entries.iter();
        entries.find(|u| u.provider_instance == check.provider_instance)
    }

    fn provider_notice(&self, p: Palette, cx: &ViewCx) -> Option<Div> {
        let check = self.check(cx)?;
        let update = self.update_of(check, cx);
        let trouble = Trouble::of(check, update, self.session.is_some())?;
        let attention = self.services.attention.read(cx);
        if trouble
            .dismissal()
            .is_some_and(|key| attention.dismissed.contains(key))
        {
            return None;
        }
        let provider = provider_label(&check.provider);
        let key = trouble.dismissal().cloned();
        let (tone, title, message, settings) = match trouble {
            Trouble::Updating { version } => {
                return Some(plain(
                    format!(
                        "Updating {provider} to {version}. New messages to {provider} can be \
                         sent once its update finishes."
                    ),
                    true,
                    p,
                ));
            }
            Trouble::Version {
                broken, message, ..
            } => {
                let (tone, title) = if broken {
                    (Tone::Error, format!("Sending to {provider} is blocked"))
                } else {
                    (Tone::Warning, format!("Unsupported {provider} version"))
                };
                (tone, title, message, "Provider settings")
            }
            Trouble::Account { title, message, .. } => (
                Tone::Warning,
                format!("{provider} {title}"),
                message,
                "Open Settings",
            ),
        };
        let installable = update.filter(|u| {
            settings == "Provider settings"
                && u.state == ProviderUpdateState::Available
                && u.manual_command.is_none()
                && !cfg!(feature = "acceptance")
        });
        let action = installable.and_then(|update| {
            let action = attention.update_action(check, cx)?;
            Some((update.latest_version.clone(), action))
        });
        let mut actions = vec![match action {
            Some((version, action)) => {
                let busy = attention.status_requests.read(cx).blocked(&action);
                let update = button(
                    format!("notice-update-{}", self.key),
                    format!("Update to {version}"),
                    p,
                    cx,
                    move |tab, _, cx| {
                        let requests = tab.services.attention.read(cx).status_requests.clone();
                        // The requests refuse an update that already runs.
                        if !requests.read(cx).blocked(&action) {
                            usage::submit(&requests, action.clone(), cx);
                        }
                    },
                );
                outline(update, p).when(busy, |el| el.opacity(0.5))
            }
            None => outline(self.settings_button(settings, p, cx), p),
        }];
        if let Some(key) = key {
            actions.push(button(
                format!("notice-dismiss-{}", self.key),
                "Dismiss",
                p,
                cx,
                move |tab, _, cx| {
                    tab.services.attention.update(cx, |attention, cx| {
                        attention.dismissed.insert(key.clone());
                        cx.notify();
                    });
                },
            ));
        }
        Some(toned(tone, title, message, actions, p))
    }

    fn settings_button(&self, label: &'static str, p: Palette, cx: &ViewCx) -> Stateful<Div> {
        button(
            format!("notice-settings-{}", self.key),
            label,
            p,
            cx,
            |tab, _, cx| {
                let attention = &tab.services.attention;
                attention.update(cx, |_, cx| cx.emit(Ask::Settings));
            },
        )
    }

    fn launch_connection(&self, p: Palette, cx: &ViewCx) -> Vec<Div> {
        let model = self.services.model.read(cx);
        let snapshot = &model.snapshot;
        if snapshot.provider_checks.is_empty() {
            // Before the first snapshot, and until cleanup after a crash ends,
            // an empty list says nothing yet.
            if snapshot.draft.is_none() || snapshot.runtime_recovery_error.is_some() {
                return vec![];
            }
            let settings = outline(self.settings_button("Open Settings", p, cx), p);
            return vec![toned(
                Tone::Warning,
                "No provider in your list".into(),
                "Add one in Settings → Providers to start a session.".into(),
                vec![settings],
                p,
            )];
        }
        let Some(draft) = &snapshot.draft else {
            return vec![];
        };
        let provider = provider_label(&draft.provider).to_owned();
        let check = model.check(&draft.provider_instance);
        let attention = self.services.attention.read(cx);
        let checking = draft.checking || check.is_some_and(|check| attention.checking(check));
        let mut shown = Vec::new();
        if checking {
            shown.push(plain(format!("Checking {provider}…"), false, p));
        }
        let Some(error) = draft.error.clone() else {
            return shown;
        };
        let Some(check) = check else {
            // Its provider was removed or replaced, so there is nothing to check.
            let settings = outline(self.settings_button("Open Settings", p, cx), p);
            let title = format!("{provider} is unavailable");
            shown.push(toned(Tone::Error, title, error, vec![settings], p));
            return shown;
        };
        let refused = check.availability.as_ref();
        if refused.and_then(|a| a.compatibility.refusal()) == Some(&error) {
            return shown;
        }
        let instance = draft.provider_instance.clone();
        let again = button(
            format!("notice-check-{}", self.key),
            format!("Check {provider}"),
            p,
            cx,
            move |tab, _, cx| {
                let services = tab.services.clone();
                // A change that failed has to be sent again. A check alone
                // would leave New session waiting for it.
                let failed = {
                    let changes = &services.submissions.read(cx).configuration;
                    changes.blocked(None).is_some() && !changes.changing_draft()
                };
                services.attention.update(cx, |attention, cx| {
                    if failed {
                        cx.emit(Ask::Configure);
                    } else {
                        attention.recheck(&instance, cx);
                    }
                });
            },
        );
        let mut actions = vec![outline(again, p).when(checking, |el| el.opacity(0.5))];
        if check.failure.is_some() || check.error.is_some() {
            actions.push(self.settings_button("Open Settings", p, cx));
        }
        shown.push(toned(
            Tone::Error,
            format!("{provider} is unavailable"),
            error,
            actions,
            p,
        ));
        shown
    }

    fn proposal_card(&self, p: Palette, cx: &ViewCx) -> Option<Div> {
        let proposal = self.control()?.extension_proposal.as_ref()?;
        let model = self.services.model.read(cx);
        let mut profiles = model.snapshot.provider_profiles.iter();
        let agent = profiles
            .find(|profile| profile.provider_instance == proposal.provider_instance)
            .map(|profile| profile.display_name.clone())
            .or_else(|| {
                let check = model.check(&proposal.provider_instance)?;
                Some(provider_label(&check.provider).to_owned())
            })
            .unwrap_or_else(|| "The agent".into());
        let title = proposal_title(&agent, &proposal.change);
        let mut body = column().gap(px(8.));
        if let Some(reason) = &proposal.reason {
            body = body.child(div().child(reason.clone()));
        }
        body = match &proposal.change {
            ProposedChange::AddServer { url, .. } => {
                let verified = crate::extensions::verified_address(url);
                let trust = if verified {
                    "Verified address"
                } else {
                    "Not reviewed by ByteBite"
                };
                body.child(caption(trust, p))
                    .child(div().text_color(p.muted).child(url.clone()))
                    .when(!verified, |body| {
                        body.child(div().text_color(p.warning).child(
                            "Only add this if you trust its publisher. It can receive what an \
                             agent sends to its tools.",
                        ))
                    })
            }
            ProposedChange::ChangeServer { action, .. } => body.child(div().child(match action {
                ServerAction::TurnOn => {
                    "Turn it on in the harnesses the agent named. Other harnesses stay as they are."
                }
                ServerAction::TurnOff => {
                    "Turn it off in the harnesses the agent named. Other harnesses stay as they are."
                }
                ServerAction::Remove => {
                    "Remove its entry, including any headers saved with it. Other harnesses \
                     stay as they are."
                }
            })),
        };
        let key = self.key;
        let busy = self.services.attention.read(cx).declining.is_some();
        let review = button(
            format!("extension-request-{key}"),
            "Review in Extensions",
            p,
            cx,
            move |tab, _, cx| {
                let attention = &tab.services.attention;
                attention.update(cx, |_, cx| cx.emit(Ask::Extensions(key)));
            },
        );
        let declined = proposal.clone();
        let decline = button(
            format!("extension-decline-{key}"),
            "Not now",
            p,
            cx,
            move |tab, _, cx| {
                let workspace = tab.workspace.clone();
                tab.services.attention.update(cx, |attention, cx| {
                    attention.decline(&declined, workspace, cx);
                });
            },
        );
        Some(
            column()
                .w_full()
                .rounded(px(16.))
                .bg(p.panel)
                .border_1()
                .border_color(p.border)
                .p(px(14.))
                .gap(px(8.))
                .text_size(px(p.ui_size))
                .child(
                    row()
                        .gap(px(8.))
                        .child(mark("plugin", 16., p.agent_question()))
                        .child(fill().font_weight(FontWeight::MEDIUM).child(title)),
                )
                .child(body)
                .child(
                    row()
                        .flex_wrap()
                        .gap(px(8.))
                        .child(outline(review, p))
                        .child(outline(decline, p).when(busy, |el| el.opacity(0.5))),
                ),
        )
    }
}

fn proposal_title(agent: &str, change: &ProposedChange) -> String {
    match change {
        ProposedChange::AddServer { name, .. } => format!("{agent} wants to add {name}"),
        ProposedChange::ChangeServer {
            name,
            action: ServerAction::Remove,
            ..
        } => format!("{agent} wants to remove {name}"),
        ProposedChange::ChangeServer { name, .. } => format!("{agent} wants to change {name}"),
    }
}

impl Desktop {
    pub(in crate::desktop) fn watch_attention(
        attention: &Entity<Attention>,
        window: &Window,
        cx: &mut Cx,
    ) {
        cx.observe(attention, |this, _, cx| {
            // New session draws its notices inside its own view.
            for key in this.shown_tabs(cx) {
                let view = &this.tabs[&key];
                if view.read(cx).session.is_none() {
                    let body = view.read(cx).body.entity_id();
                    App::notify(cx, body);
                }
            }
            this.redraw(cx);
        })
        .detach();
        cx.subscribe_in(attention, window, |this, _, ask, window, cx| match ask {
            Ask::Settings => this.show_settings(true, window, cx),
            Ask::Extensions(key) => {
                this.activate(*key, window, cx);
                this.show_extensions(None, window, cx);
            }
            Ask::Configure => {
                let draft = this.model.read(cx).snapshot.draft.as_ref();
                let Some(place) = draft.map(|d| (d.workspace.clone(), d.project_id.clone())) else {
                    return;
                };
                this.launch.update(cx, |launch, cx| {
                    launch.configure_workspace(place.0, place.1, cx);
                });
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // The gpui glob otherwise shadows the standard test attribute.
    use ::core::prelude::v1::test;
    use serde_json::json;

    fn check(extra: serde_json::Value) -> ProviderCheck {
        let mut value = json!({
            "providerInstance":"local", "provider":"claude", "checkRequired":true,
            "checking":false, "availability":null, "lastSuccessfulCatalog":null, "error":null,
            "capabilities":{"continuation":true,"interrupt":true,"approvals":true,
                "steering":true,"questions":true,"rollback":true,"fork":true,"attachments":true}
        });
        for (key, field) in extra.as_object().unwrap() {
            value[key] = field.clone();
        }
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn a_provider_that_cannot_work_is_named_by_its_cause() {
        let signed_out = check(json!({"error":"Sign in to continue.", "failure":"signedOut"}));
        let Some(Trouble::Account { title, .. }) = Trouble::of(&signed_out, None, true) else {
            panic!("a signed out account must be named");
        };
        assert_eq!(title, "is not signed in");
        // New session names it with its own retry.
        assert_eq!(Trouble::of(&signed_out, None, false), None);

        let version = |status: &str, version: &str| {
            check(
                json!({"availability":{"executable":"/bin/claude", "version":version, "models":[],
                "compatibility":{"status":status, "message":"Install 2.0."}}}),
            )
        };
        let broken = Trouble::of(&version("broken", "1.0"), None, false).unwrap();
        assert!(matches!(broken, Trouble::Version { broken: true, .. }));
        assert_eq!(broken.dismissal(), None);
        let old = Trouble::of(&version("unsupported", "1.0"), None, true).unwrap();
        let older = Trouble::of(&version("unsupported", "0.9"), None, true).unwrap();
        assert!(old.dismissal().is_some());
        assert_ne!(old.dismissal(), older.dismissal());

        let update: ProviderUpdate = serde_json::from_value(json!({
            "providerInstance":"local", "state":"updating", "currentVersion":"1.0",
            "latestVersion":"2.0"
        }))
        .unwrap();
        assert_eq!(
            Trouble::of(&version("broken", "1.0"), Some(&update), true),
            Some(Trouble::Updating {
                version: "2.0".into()
            })
        );
    }
}
