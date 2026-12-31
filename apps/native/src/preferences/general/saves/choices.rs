use super::*;
use bytebite_code_contracts::IDLE_COMPACTION_SETTING_KEY;

pub(super) const PERMISSIONS: &str = "general.defaultRuntimeMode";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::preferences) enum Choice {
    Permissions,
    FollowUp,
    Compaction,
    FileLinks,
    Editor,
}

type Options = &'static [(&'static str, &'static str)];

impl Choice {
    pub(super) const ALL: [Self; 5] = [
        Self::Permissions,
        Self::FollowUp,
        Self::Compaction,
        Self::FileLinks,
        Self::Editor,
    ];

    pub(super) fn form(self) -> Form<&'static str> {
        match self {
            Self::Permissions => Form::new(PERMISSIONS, |v| Self::Permissions.decode(v)),
            Self::FollowUp => Form::new("general.followUpBehavior", |v| Self::FollowUp.decode(v)),
            Self::Compaction => {
                Form::new(IDLE_COMPACTION_SETTING_KEY, |v| Self::Compaction.decode(v))
            }
            Self::FileLinks => Form::new("general.fileLinkTarget", |v| Self::FileLinks.decode(v)),
            Self::Editor => Form::new("editor", |v| Self::Editor.decode(v)),
        }
    }

    fn info(self) -> (&'static str, Options) {
        match self {
            Self::Permissions => (
                "Default permissions",
                &[
                    ("provider", "Each provider’s default"),
                    ("read-only", "Read only"),
                    ("approval-required", "Ask"),
                    ("auto", "Auto"),
                    ("full-access", "Full access"),
                ],
            ),
            Self::FollowUp => (
                "Messages sent while the agent works",
                &[("queue", "Queue"), ("steer", "Steer")],
            ),
            Self::Compaction => (
                "Compact idle sessions",
                &[
                    ("beforeCacheExpires", "While you’re away"),
                    ("onReturn", "When you return"),
                    ("off", "Never"),
                ],
            ),
            Self::FileLinks => (
                "Open file links in",
                &[("side-panel", "Side panel"), ("editor", "Preferred editor")],
            ),
            Self::Editor => (
                "Preferred editor",
                &[
                    ("system", "Default app"),
                    ("vscode", "VS Code"),
                    ("cursor", "Cursor"),
                ],
            ),
        }
    }

    fn decode(self, value: Option<&Value>) -> &'static str {
        let (_, options) = self.info();
        let current = value.and_then(Value::as_str);
        if self == Self::Permissions && current == Some("auto-accept-edits") {
            return "approval-required";
        }
        let fallback = if self == Self::Editor && value.is_some() {
            ""
        } else {
            options[0].0
        };
        options
            .iter()
            .find(|(id, _)| Some(*id) == current)
            .map_or(fallback, |entry| entry.0)
    }

    fn label(self, value: &str) -> &'static str {
        self.info()
            .1
            .iter()
            .find(|entry| entry.0 == value)
            .map_or("Unknown", |entry| entry.1)
    }
}

impl Form<&'static str> {
    pub(super) fn select(&mut self, next: &'static str, send: impl FnOnce(Command) -> bool) {
        if self.draft == Some(next) {
            return;
        }
        if !matches!(self.state, State::Saving(_)) {
            self.state = State::Idle;
        }
        self.edit(next);
        self.submit(false, send);
    }

    // Selecting a replacement supersedes the previous command. In particular,
    // never replay an unconfirmed permission escalation to send a downgrade.
    pub(super) fn finish_choice(
        &mut self,
        token: &str,
        outcome: Outcome,
        send: impl FnOnce(Command) -> bool,
    ) {
        if !self.sending(token) {
            return;
        }
        let newer = matches!(&self.state, State::Saving(write) if write.revision != self.revision);
        self.finish(token, outcome);
        if newer {
            self.state = State::Idle;
            self.submit(false, send);
        }
    }

    pub(super) fn retry_choice(
        &mut self,
        revision: u64,
        target: &'static str,
        send: impl FnOnce(Command) -> bool,
    ) -> Option<String> {
        if self.revision != revision || self.draft != Some(target) || self.error().is_none() {
            return None;
        }
        if let Some(token) = self.retry_read() {
            return Some(token);
        }
        self.submit(true, send);
        None
    }
}

impl Preferences {
    pub(in crate::preferences) fn choice_row(
        &self,
        field: Choice,
        detail: &str,
        cx: &Context<Self>,
    ) -> Div {
        let form = &self.general_state.saves.choices[field as usize];
        let (title, options) = field.info();
        let key = form.key;
        let revision = form.revision;
        let selected = if self.onboarding {
            field.decode(Some(self.editing_value(key)))
        } else {
            form.draft.unwrap_or(form.committed)
        };
        let control = self.choice_control(title, selected, options, cx, move |this, next, cx| {
            if this.onboarding {
                this.save(key, next.into(), cx);
                return;
            }
            let form = &mut this.general_state.saves.choices[field as usize];
            if form.revision != revision {
                return;
            }
            form.select(next, |command| {
                this.submissions
                    .read(cx)
                    .local(Purpose::Preferences, command, None)
            });
            cx.notify();
        });
        if field == Choice::Permissions {
            let saved = form.draft.map(|_| field.label(form.committed));
            let warn = form.committed == "full-access" || form.needs_write;
            self.row_with_detail(
                title,
                Some(self.permission_detail(detail, selected, saved, warn, cx)),
                control,
            )
        } else if selected.is_empty() {
            self.row(
                title,
                "The saved editor is unrecognized. Choose an editor.",
                control,
                cx,
            )
        } else {
            self.row(title, detail, control, cx)
        }
    }

    pub(in crate::preferences) fn choice_error(&self) -> bool {
        self.general_state.saves.title.error().is_some()
            || self
                .general_state
                .saves
                .choices
                .iter()
                .any(|form| form.error().is_some())
    }

    pub(in crate::preferences) fn choice_feedback(&self, padding: f32, cx: &Context<Self>) -> Div {
        let mut footer = div().flex().flex_col().flex_shrink_0().px(px(padding));
        let title = &self.general_state.saves.title;
        if let Some(error) = title.error() {
            let revision = title.revision;
            let message = if title.title_locked() {
                "Title model could not be confirmed. Refresh before changing it.".to_owned()
            } else {
                format!("Title model: {error} Choose again in Sessions.")
            };
            footer = footer.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .py_2()
                    .child(self.error(message, cx).min_w_0().flex_1())
                    .child(button(TITLE, "Refresh", cx, move |this, _, cx| {
                        let form = &mut this.general_state.saves.title;
                        if form.revision == revision
                            && let Some(token) = form.refresh_title()
                        {
                            this.refresh_preference(token, cx);
                        }
                    })),
            );
        }
        for field in Choice::ALL {
            let form = &self.general_state.saves.choices[field as usize];
            let (Some(error), Some(target)) = (form.error(), form.draft) else {
                continue;
            };
            let revision = form.revision;
            let sequence = form.sequence;
            let title = field.info().0;
            let name = field.label(target);
            let label = if matches!(form.state, State::ReadFailed(_)) {
                "Refresh"
            } else {
                "Retry"
            };
            let retry = button(form.key, label, cx, move |this, _, cx| {
                let form = &mut this.general_state.saves.choices[field as usize];
                if form.sequence != sequence {
                    return;
                }
                if let Some(token) = form.retry_choice(revision, target, |command| {
                    this.submissions
                        .read(cx)
                        .local(Purpose::Preferences, command, None)
                }) {
                    this.refresh_preference(token, cx);
                } else {
                    cx.notify();
                }
            })
            .accessibility_label(format!("{label} {title}, {name}"));
            footer = footer.child(
                div()
                    .flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .py_2()
                    .child(
                        self.error(format!("{title}: {name}. {error}"), cx)
                            .min_w_0()
                            .flex_1(),
                    )
                    .child(retry),
            );
        }
        footer
    }
}
