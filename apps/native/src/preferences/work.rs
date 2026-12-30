use super::{controls::column, *};
use bytebite_code_contracts::{IDLE_COMPACTION_SETTING_KEY, SESSION_VIEW_SETTING_KEY};

use crate::activity::SIDEBAR_SETTING_KEY as SIDEBAR;
const PERMISSIONS: &str = "general.defaultRuntimeMode";

/// Change only the displayed field. Sidebar grouping and card settings also
/// have writers outside Settings, and older versions may store fewer fields.
fn replace_field(saved: &Value, path: &[&str], next: &str) -> Value {
    let mut value = saved.clone();
    let mut field = &mut value;
    for key in path {
        if !field.is_object() {
            *field = json!({});
        }
        field = &mut field[*key];
    }
    *field = next.into();
    value
}

impl Preferences {
    fn setting_choices(
        &self,
        title: &'static str,
        detail: &str,
        key: &'static str,
        path: &'static [&'static str],
        options: &[(&'static str, &'static str)],
        cx: &Context<Self>,
    ) -> Div {
        let transcript = key == SESSION_VIEW_SETTING_KEY && !self.onboarding;
        let draft = transcript.then(|| self.transcript_draft());
        let value = path.iter().fold(
            draft.as_ref().unwrap_or_else(|| self.value(key)),
            |value, field| &value[*field],
        );
        let current = match (key, value.as_str()) {
            (PERMISSIONS, Some("auto-accept-edits")) => Some("approval-required"),
            (_, value) => value,
        };
        let unknown_editor = key == "editor"
            && self.settings.settings.iter().any(|entry| entry.key == key)
            && !options.iter().any(|(id, _)| Some(*id) == current);
        let selected = options
            .iter()
            .find(|(id, _)| Some(*id) == current)
            .map_or(if unknown_editor { "" } else { options[0].0 }, |(id, _)| {
                *id
            });
        let control = self.choice_control(title, selected, options, cx, move |this, next, cx| {
            if transcript {
                this.edit_transcript(replace_field(&this.transcript_draft(), path, next), cx);
            } else if key == PERMISSIONS && next == "provider" {
                this.send(
                    Command::ClearSetting {
                        command_id: id(),
                        key: key.into(),
                    },
                    cx,
                );
            } else {
                this.save(key, replace_field(this.editing_value(key), path, next), cx);
            }
        });
        if key == PERMISSIONS {
            self.row_with_detail(title, Some(self.permission_detail(detail)), control)
        } else if unknown_editor {
            self.row(
                title,
                "The saved editor is unrecognized. Choose an editor.",
                control,
            )
        } else {
            self.row(title, detail, control)
        }
    }

    pub(super) fn editor(&self, cx: &Context<Self>) -> Div {
        self.setting_choices(
            "Preferred editor",
            "",
            "editor",
            &[],
            &[
                ("system", "Default app"),
                ("vscode", "VS Code"),
                ("cursor", "Cursor"),
            ],
            cx,
        )
    }

    pub(super) fn general(&self, cx: &Context<Self>) -> Div {
        column()
            .child(
                self.section(
                    "Workspace",
                    self.card()
                        .child(self.setting_choices(
                            "Open file links in",
                            "",
                            "general.fileLinkTarget",
                            &[],
                            &[("side-panel", "Side panel"), ("editor", "Preferred editor")],
                            cx,
                        ))
                        .child(self.editor(cx)),
                ),
            )
            .child(self.release_notes(cx))
            .child(self.diagnostics(cx))
    }

    pub(super) fn sidebar(&self, cx: &Context<Self>) -> Div {
        let saved = self.value(SIDEBAR);
        let layout = saved["cards"]["layout"].as_str().unwrap_or("reply");
        let mut cards = div().flex().flex_col().gap_1().px_2().py_0p5();
        for (id, label) in [
            ("reply", "Latest reply"),
            ("details", "Details first"),
            ("title", "Title first"),
            ("compact", "Compact"),
        ] {
            let height = match id {
                "reply" => 116.,
                "compact" => 76.,
                _ => 98.,
            };
            let selected = layout == id;
            cards = cards.child(
                Button::new(id)
                    .ghost()
                    .w_full()
                    .h(px(height))
                    .px_2()
                    .border_1()
                    .border_color(if selected {
                        self.palette.border
                    } else {
                        transparent_black()
                    })
                    .accessibility_label(label)
                    .selected(selected)
                    .when(selected, |button| {
                        button.bg(if self.palette.dark {
                            self.palette.foreground.opacity(0.15)
                        } else {
                            self.palette.background
                        })
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .w_full()
                            .min_w_0()
                            .child(self.note(label).pl_1().text_color(if selected {
                                self.palette.foreground
                            } else {
                                self.palette.muted
                            }))
                            .child(self.layout_tile(id)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.save(
                            SIDEBAR,
                            replace_field(this.editing_value(SIDEBAR), &["cards", "layout"], id),
                            cx,
                        )
                    })),
            );
        }
        let controls = column()
            .flex_1()
            .min_w_0()
            .child(self.card().child(self.setting_choices(
                "View",
                if cfg!(target_os = "macos") {
                    "Switch with ⌘1 and ⌘2."
                } else {
                    "Switch with Ctrl+1 and Ctrl+2."
                },
                SIDEBAR,
                &["view"],
                &[("projects", "Projects"), ("activity", "Activity")],
                cx,
            )))
            .child(
                self.described_section(
                    "Session cards",
                    "How a session looks in Activity.",
                    self.card()
                        .child(cards)
                        .child(self.setting_choices(
                            "Harness icon",
                            "Bottom right leaves more room for titles.",
                            SIDEBAR,
                            &["cards", "harness"],
                            &[("start", "Before the title"), ("end", "Bottom right")],
                            cx,
                        ))
                        .child(self.setting_choices(
                            "Computer name",
                            "Shown once your sessions run on several computers.",
                            SIDEBAR,
                            &["cards", "computerNames"],
                            &[("others", "Other computers"), ("every", "Every session")],
                            cx,
                        )),
                ),
            );
        div()
            .flex()
            .items_start()
            .gap_6()
            .child(controls)
            .when(self.panel_width >= 768., |root| {
                root.child(self.sidebar_preview(1., false).rounded(px(8.)))
            })
    }

    pub(super) fn sessions(&self, cx: &Context<Self>) -> Div {
        let new = self.card().child(self.setting_choices(
            "Default permissions",
            "You can still change them in the composer.",
            PERMISSIONS,
            &[],
            &[
                ("provider", "Each provider’s default"),
                ("read-only", "Read only"),
                ("approval-required", "Ask"),
                ("auto", "Auto"),
                ("full-access", "Full access"),
            ],
            cx,
        ));
        let conversation = self
            .card()
            .child(self.setting_choices(
                "Messages sent while the agent works",
                if cfg!(target_os="macos") { "Queue for the next turn or steer the current one. ⌘Enter does the other for one message." } else { "Queue for the next turn or steer the current one. Ctrl+Enter does the other for one message." },
                "general.followUpBehavior",
                &[],
                &[("queue", "Queue"), ("steer", "Steer")],
                cx,
            ))
            .child(self.setting_choices(
                "Compact idle sessions",
                "Compacts sessions over 200,000 tokens before their prompt cache expires, when you return, or never.",
                IDLE_COMPACTION_SETTING_KEY,
                &[],
                &[
                    ("beforeCacheExpires", "While you’re away"),
                    ("onReturn", "When you return"),
                    ("off", "Never"),
                ],
                cx,
            ));
        let unattended = self.card()
            .when(cfg!(target_os="macos"),|card|card.child(self.toggle(
                "Keep sessions running when the window closes",
                "Quitting the application still stops them.",
                self.value("general.keepRunning") != false, cx,
                |this, enabled, cx| this.save("general.keepRunning",enabled.into(),cx))))
            .child(self.toggle("Continue interrupted turns automatically",
                "Turning this on starts a 10-second countdown for eligible turns already waiting. After each restart, the countdown starts even in unopened sessions. Open a session to cancel.",
                self.value("general.autoContinue") == true, cx,
                |this, enabled, cx| this.save("general.autoContinue", enabled.into(), cx)))
            .child(self.toggle("Resume after usage limits",
                "For new limits, allow one automatic retry per reset. Turning this off keeps scheduled retries. Cancel them in each session.",
                self.value("general.autoResumeLimited") == true, cx,
                |this, enabled, cx| this.save("general.autoResumeLimited", enabled.into(), cx)));
        column()
            .child(self.section("New sessions", new))
            .child(self.section("Conversation", conversation))
            .child(self.section("Unattended work", unattended))
            .child(self.title_settings(cx))
    }

    pub(super) fn transcript(&self, cx: &Context<Self>) -> Div {
        let options = [("folded", "Folded"), ("open", "Open")];
        self.described_section(
            "Detail level",
            "How much of the agent’s work opens by default.",
            self.card()
                .child(self.setting_choices(
                    "Thinking",
                    "Shown when the provider shares it.",
                    SESSION_VIEW_SETTING_KEY,
                    &["reasoning"],
                    &[("folded", "Folded"), ("hidden", "Hidden"), ("open", "Open")],
                    cx,
                ))
                .child(self.setting_choices(
                    "Tool calls",
                    "Reads, edits and searches.",
                    SESSION_VIEW_SETTING_KEY,
                    &["toolCalls"],
                    &options,
                    cx,
                ))
                .child(self.setting_choices(
                    "Command output",
                    "",
                    SESSION_VIEW_SETTING_KEY,
                    &["commandOutput"],
                    &options,
                    cx,
                )),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn a_partial_card_edit_preserves_the_other_sidebar_preferences() {
        let previous = json!({"view":"activity","activityGrouping":{"attention":false,"lastActivity":true},
            "cards":{"harness":"end","layout":"reply"}});
        let next = replace_field(&previous, &["cards", "layout"], "compact");
        assert_eq!(
            next,
            json!({"view":"activity","activityGrouping":{"attention":false,"lastActivity":true},
            "cards":{"harness":"end","layout":"compact"}})
        );
        assert_eq!(
            replace_field(&Value::Null, &["view"], "activity"),
            json!({"view":"activity"})
        );
    }
}
