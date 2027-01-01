//! What the beta says above the composer: cleanup after a crash, a provider
//! that cannot take work, and an extension an agent asks for.
use super::*;
mod proposal;
#[cfg(all(test, feature = "driver", target_os = "macos"))]
pub(in crate::desktop) mod states;
use bytebite_code_contracts::{
    ProviderCheck, ProviderCheckFailure, ProviderCompatibility, ProviderUpdate, ProviderUpdateState,
};
use bytebite_code_native::dispatch::{StatusAction, StatusRequests};
use bytebite_code_native::submissions::stops::ACK_TIMEOUT;
use proposal::ProposalCard;
use std::cell::RefCell;

/// What a notice asks of the window that shows it.
pub(in crate::desktop) enum Ask {
    Settings,
    Configure,
    /// Show one installed extension after the Session that asked for it.
    Extension {
        tab: TabId,
        instance: String,
        workspace: String,
        name: String,
    },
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
    /// The card of each Session with a request. It keeps its choices while
    /// the Session is out of sight.
    proposals: HashMap<String, Entity<ProposalCard>>,
    /// The Session whose card went last, and when. The next one takes its place.
    left: Option<(String, Instant)>,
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
            proposals: HashMap::new(),
            left: None,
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
pub(in crate::desktop) enum Tone {
    Warning,
    Error,
}

/// What a framed notice says under its title.
#[derive(Default)]
pub(in crate::desktop) struct Said {
    pub(in crate::desktop) body: Option<AnyElement>,
    pub(in crate::desktop) actions: Vec<Stateful<Div>>,
    /// The output of a provider, behind its disclosure.
    pub(in crate::desktop) details: Option<AnyElement>,
}

/// The one frame of a notice that the user must read or act on.
pub(in crate::desktop) fn toned(
    id: impl Into<SharedString>,
    tone: Tone,
    title: impl Into<SharedString>,
    said: Said,
    p: Palette,
) -> Stateful<Div> {
    let error = tone == Tone::Error;
    let title = title.into();
    let (glyph, ink) = if error {
        ("exclamation-mark-circle", p.danger)
    } else {
        ("warning", p.foreground.blend(p.warning.opacity(0.7)))
    };
    let text = column()
        .gap(px(2.))
        .child(div().font_weight(FontWeight::MEDIUM).child(title.clone()))
        .children(said.body.map(|body| div().text_color(faint(p)).child(body)));
    row()
        .id(id.into())
        .role(if error { Role::Alert } else { Role::Status })
        .aria_label(title)
        .w_full()
        .items_start()
        .gap(px(12.))
        .p(px(12.))
        .rounded(px(12.))
        .text_size(px(p.ui_size))
        .line_height(relative(1.5))
        .text_color(p.foreground)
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
                .when(!said.actions.is_empty(), |el| {
                    el.child(row().flex_wrap().gap(px(8.)).children(said.actions))
                })
                .children(said.details),
        )
}

/// A faint line between messages, without a frame.
pub(in crate::desktop) fn plain(icon: Option<Svg>, text: impl IntoElement, p: Palette) -> Div {
    row()
        .w_full()
        .min_h(px(28.))
        .gap(px(4.))
        .px(px(4.))
        .text_size(px(p.ui_size))
        .line_height(relative(1.5))
        .text_color(faint(p))
        .children(icon)
        .child(fill().child(text))
}

/// The button sizes of the beta, by height.
pub(in crate::desktop) fn sized(button: Stateful<Div>, height: f32, p: Palette) -> Stateful<Div> {
    let (side, text) = match height as u32 {
        0..=20 => (6., p.ui_size - 2.),
        21..=24 => (8., p.ui_size - 2.),
        _ => (12., p.ui_size),
    };
    button
        .h(px(height))
        .px(px(side))
        .rounded(px(8.))
        .text_size(px(text.max(10.)))
        .font_weight(FontWeight::MEDIUM)
}

pub(in crate::desktop) fn outlined(button: Stateful<Div>, p: Palette) -> Stateful<Div> {
    sized(button, 28., p)
        .border_1()
        .border_color(p.input)
        .bg(if p.dark {
            p.input.opacity(0.3)
        } else {
            p.background
        })
}

/// A button whose action has to wait. Its handler checks the same again.
pub(in crate::desktop) fn unavailable(button: Stateful<Div>) -> Stateful<Div> {
    button.tab_stop(false).cursor_default().opacity(0.5)
}

impl Conversation {
    /// The notices of an open Session, above its queue and composer.
    pub(in crate::desktop) fn session_notices(&self, cx: &mut ViewCx) -> Option<Div> {
        self.session.as_ref()?;
        let p = Palette::current(cx);
        let notices = [
            self.cleanup_notice(p, cx)
                .map(IntoElement::into_any_element),
            self.provider_notice(p, cx)
                .map(IntoElement::into_any_element),
            self.proposal_card(cx).map(IntoElement::into_any_element),
        ];
        let mut shown = notices.into_iter().flatten().peekable();
        shown.peek()?;
        Some(column().w_full().gap(px(6.)).children(shown))
    }

    /// The same for New session, where the provider can also be checked again.
    pub(in crate::desktop) fn launch_notices(&self, cx: &ViewCx) -> Vec<AnyElement> {
        let p = Palette::current(cx);
        self.cleanup_notice(p, cx)
            .into_iter()
            .map(IntoElement::into_any_element)
            .chain(self.launch_connection(p, cx))
            .chain(self.provider_notice(p, cx))
            .collect()
    }

    /// A notice of this pane, named by what it is about.
    fn framed(
        &self,
        about: &str,
        tone: Tone,
        title: String,
        body: String,
        actions: Vec<Stateful<Div>>,
        p: Palette,
    ) -> Stateful<Div> {
        let said = Said {
            body: Some(body.into_any_element()),
            actions,
            details: None,
        };
        toned(format!("notice-{about}-{}", self.key), tone, title, said, p)
    }

    fn cleanup_notice(&self, p: Palette, cx: &App) -> Option<Stateful<Div>> {
        let snapshot = &self.services.model.read(cx).snapshot;
        let error = snapshot.runtime_recovery_error.clone()?;
        if snapshot.runtime_cleaning {
            let body = "New work can start when this is done.".into();
            return Some(self.framed("cleanup", Tone::Warning, error, body, vec![], p));
        }
        let title = "Earlier provider work could not be cleaned up";
        Some(self.framed("cleanup", Tone::Error, title.into(), error, vec![], p))
    }

    fn update_of<'a>(&self, check: &ProviderCheck, cx: &'a App) -> Option<&'a ProviderUpdate> {
        let snapshot = &self.services.model.read(cx).snapshot;
        let mut entries = snapshot.provider_updates.entries.iter();
        entries.find(|u| u.provider_instance == check.provider_instance)
    }

    fn provider_notice(&self, p: Palette, cx: &ViewCx) -> Option<AnyElement> {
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
                let line = plain(
                    Some(mark("clock", 14., faint(p))),
                    format!(
                        "Updating {provider} to {version}. New messages to {provider} can be \
                         sent once its update finishes."
                    ),
                    p,
                );
                return Some(line.into_any_element());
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
                outlined(update, p).when(busy, unavailable)
            }
            None => outlined(self.settings_button(settings, p, cx), p),
        }];
        if let Some(key) = key {
            let dismiss = button(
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
            );
            actions.push(sized(dismiss, 28., p));
        }
        let notice = self.framed("provider", tone, title, message, actions, p);
        Some(notice.into_any_element())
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

    fn launch_connection(&self, p: Palette, cx: &ViewCx) -> Vec<AnyElement> {
        let model = self.services.model.read(cx);
        let snapshot = &model.snapshot;
        if snapshot.provider_checks.is_empty() {
            // Before the first snapshot, and until cleanup after a crash ends,
            // an empty list says nothing yet.
            if snapshot.draft.is_none() || snapshot.runtime_recovery_error.is_some() {
                return vec![];
            }
            let settings = outlined(self.settings_button("Open Settings", p, cx), p);
            let notice = self.framed(
                "launch",
                Tone::Warning,
                "No provider in your list".into(),
                "Add one in Settings → Providers to start a session.".into(),
                vec![settings],
                p,
            );
            return vec![notice.into_any_element()];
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
            let line = plain(None, format!("Checking {provider}…"), p);
            shown.push(line.into_any_element());
        }
        let Some(error) = draft.error.clone() else {
            return shown;
        };
        let Some(check) = check else {
            // Its provider was removed or replaced, so there is nothing to check.
            let settings = outlined(self.settings_button("Open Settings", p, cx), p);
            let title = format!("{provider} is unavailable");
            let notice = self.framed("launch", Tone::Error, title, error, vec![settings], p);
            shown.push(notice.into_any_element());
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
        let mut actions = vec![outlined(again, p).when(checking, unavailable)];
        if check.failure.is_some() || check.error.is_some() {
            let settings = self.settings_button("Open Settings", p, cx);
            actions.push(sized(settings, 28., p));
        }
        let title = format!("{provider} is unavailable");
        let notice = self.framed("launch", Tone::Error, title, error, actions, p);
        shown.push(notice.into_any_element());
        shown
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
            Ask::Extension {
                tab,
                instance,
                workspace,
                name,
            } => {
                this.activate(*tab, window, cx);
                this.show_extensions(Some((instance, workspace, name, false)), window, cx);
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
