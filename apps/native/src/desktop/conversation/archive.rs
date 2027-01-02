//! An archived Session reads as the normal transcript and composer do, without
//! their actions. It never draws request controls, live
//! pages or media, and Restore is the only way on.
use super::*;
use crate::desktop::{choices, composer, sidebar};
use bytebite_code_contracts::{InteractionMode, ProviderCheck};
use bytebite_code_native::tooltip::Tooltip;

/// What the composer says in place of its hint, and the tooltip of its chips.
const REASON: &str = "This session is archived. Restore it before sending.";
const FIXED: &str = "This session is archived. Restore it first.";

impl Conversation {
    pub(super) fn archived_attachment_session(&self, session: &str, cx: &App) -> bool {
        self.archive.as_ref().is_some_and(|entry| {
            entry.details.session_id == session
                && entry.epoch == self.services.model.read(cx).snapshot.epoch
                && self.history.as_ref().is_some_and(|h| {
                    let row = &h.control.summary;
                    h.control.epoch == entry.epoch
                        && h.control.session_id == session
                        && row.id == session
                        && row.archive.is_some()
                        && row.remote_fork.is_none()
                })
        }) && self.session.as_deref() == Some(session)
            && self.services.submissions.read(cx).online
            && !self.closing(cx)
            && !self.state(cx).covered()
            && self.visible_conversation(cx)
    }

    pub(super) fn archive_timeline(&self, width: f32, window: &mut Window, cx: &mut ViewCx) -> Div {
        self.begin_frame(window, cx);
        self.watch_parts(cx);
        self.conversation.parts.borrow_mut().begin(width);
        let Some(history) = &self.history else {
            return div();
        };
        let weak = cx.weak_entity();
        let timeline = list(self.list.clone(), move |index, window, cx| {
            weak.update(cx, |this, cx| this.archive_turn(index, width, window, cx))
                .ok()
                .flatten()
                .unwrap_or_else(|| div().into_any_element())
        })
        .w_full()
        .flex_1()
        .min_h_0();
        let area = column().size_full().min_h_0().relative();
        self.beside_navigator(area, timeline, history, width, window, cx)
    }

    /// The composer stands where the live one does.
    pub(super) fn archive_foot(&self, width: f32, p: Palette, cx: &ViewCx) -> Div {
        column()
            .w_full()
            .px(px(12.))
            .pb(px(12.))
            .gap(px(6.))
            .children(
                self.fault
                    .clone()
                    .map(|error| caption(error, p).text_color(p.danger)),
            )
            .child(self.archive_composer(width < 470., p, cx))
    }

    /// The provider of an archived Session, which the live list does not hold.
    pub(super) fn archived_check<'a>(&self, cx: &'a App) -> Option<&'a ProviderCheck> {
        self.archive.as_ref()?;
        let summary = &self.history.as_ref()?.control.summary;
        let model = self.services.model.read(cx);
        model.check(&summary.provider_instance)
    }

    fn archive_composer(&self, narrow: bool, p: Palette, cx: &ViewCx) -> Div {
        let key = self.key;
        let reading = p.chat_size + 1.;
        // The field cannot be edited, so it holds no editor.
        let field = composer::field_frame(p).child(
            div()
                .id(format!("archive-reason-{key}"))
                .role(Role::Status)
                .aria_label(REASON)
                .px(px(8.))
                .py(px(2.))
                .truncate()
                .line_height(px(reading * 1.4))
                .font_family(cx.global::<Appearance>().conversation.clone())
                .text_color(p.chat_faint())
                .child(REASON),
        );
        let send = composer::round_button(
            format!("send-{key}"),
            "Send",
            "arrow-up",
            false,
            p,
            cx,
            |_, _, _| {},
        )
        .tooltip(|w, cx| Tooltip::new(REASON).build(w, cx));
        let tools = row()
            .gap(px(4.))
            .w_full()
            .h(px(36.))
            .font_family(gpui_component::Theme::global(cx).font_family.clone())
            .text_size(px(p.ui_size))
            .text_color(p.foreground)
            // The beta shares the free room between all of these.
            .when_some(
                self.archived_permission(narrow, p, cx),
                |row, permission| row.child(permission).child(fill()),
            )
            .children(self.archived_model(narrow, p, cx))
            .child(fill())
            .children(self.archive_way_on(p, cx))
            .child(send);
        composer::composer_frame(cx)
            .children(self.editor_notice(cx))
            .child(field)
            .child(tools)
    }

    fn archived_permission(&self, narrow: bool, p: Palette, cx: &ViewCx) -> Option<Stateful<Div>> {
        let control = &self.history.as_ref()?.control;
        let catalog = self.archived_check(cx)?.work_mode_catalog.as_ref()?;
        let modes = control
            .summary
            .next_work_modes
            .as_ref()
            .or_else(|| control.latest_turn.as_ref()?.work_modes.as_ref())
            .unwrap_or(&catalog.default_modes);
        let mode = catalog
            .runtime_modes
            .iter()
            .find(|entry| entry.id == modes.runtime_mode)
            .or_else(|| catalog.runtime_modes.first())?;
        let (label, glyph, ink) = if modes.interaction_mode == InteractionMode::Plan {
            let label = catalog.plan_runtime_label.as_deref().unwrap_or("Plan");
            (label, "hand-raised", p.foreground)
        } else if choices::permissions::warning(mode) {
            let glyph = choices::permissions::permission_icon(mode);
            (mode.label.as_str(), glyph, p.warning)
        } else {
            let glyph = choices::permissions::permission_icon(mode);
            (mode.label.as_str(), glyph, p.foreground)
        };
        let label = label.to_owned();
        Some(
            chip(format!("archived-permissions-{}", self.key))
                .aria_label(format!("Permissions: {label}"))
                .px(px(6.))
                .max_w(px(160.))
                .opacity(0.5)
                .text_color(ink)
                .child(mark(glyph, 14., ink))
                .when(!narrow, |el| el.child(div().truncate().child(label))),
        )
    }

    fn archived_model(&self, narrow: bool, p: Palette, cx: &ViewCx) -> Option<Stateful<Div>> {
        let summary = &self.history.as_ref()?.control.summary;
        let selection = summary
            .next_model_selection
            .as_ref()
            .unwrap_or(&summary.latest_model_selection);
        let model = self
            .archived_check(cx)
            .and_then(|check| check.availability.as_ref())
            .and_then(|a| a.models.iter().find(|m| m.id == selection.model))
            .map_or(&selection.model, |m| &m.label);
        let name = if narrow {
            model.clone()
        } else {
            choices::model::selection_label(model, selection)
        };
        Some(
            chip(format!("archived-model-{}", self.key))
                .aria_label(format!("Model and options, {name}"))
                .flex_shrink(1.)
                .min_w_0()
                .px(px(8.))
                .child(sidebar::provider_mark(
                    &summary.provider,
                    cx.global::<Appearance>().preferences.provider_colors,
                    p,
                ))
                .child(div().min_w_0().truncate().child(name)),
        )
    }

    /// Restore, or what stands in its place.
    fn archive_way_on(&self, p: Palette, cx: &ViewCx) -> Option<AnyElement> {
        let key = self.key;
        let restoring = self.archive_restore.is_some()
            || self
                .session
                .as_deref()
                .is_some_and(|session| self.local_archive.read(cx).restoring(session));
        if restoring {
            return Some(caption("Restoring…", p).mr(px(8.)).into_any_element());
        }
        if !self.services.submissions.read(cx).online
            || self.opening.is_some()
            || self.history.is_none()
        {
            return None;
        }
        let generation = self.generation;
        let restore = action(
            format!("restore-archive-{key}"),
            "Restore",
            p,
            cx,
            move |this, _, cx| this.restore_archive(generation, cx),
        )
        .px(px(8.))
        .mr(px(8.))
        .rounded_full()
        .child(mark("archive", 16., p.foreground))
        .child("Restore");
        #[cfg(feature = "driver")]
        let restore = restore.relative().child(acceptance::control_target(
            key,
            acceptance::Control::Archive(acceptance::ArchiveControl::Restore),
        ));
        Some(restore.into_any_element())
    }

    fn restore_archive(&mut self, generation: u64, cx: &mut ViewCx) {
        if self.state(cx).covered()
            || !self.services.submissions.read(cx).online
            || self.closing(cx)
            || !self.visible_conversation(cx)
        {
            return;
        }
        if !(self.generation == generation
            && self.opening.is_none()
            && self.archive_restore.is_none())
        {
            return;
        }
        let (Some(archive), Some(history)) = (&self.archive, &self.history) else {
            return;
        };
        if self
            .local_archive
            .read(cx)
            .restoring(&archive.details.session_id)
            || archive.epoch != self.services.model.read(cx).snapshot.epoch
            || history.control.session_id != archive.details.session_id
            || history.control.epoch != self.services.model.read(cx).snapshot.epoch
            || history
                .control
                .summary
                .archive
                .is_none_or(|a| a.archived_at_ms != archive.details.archived_at_ms)
        {
            return;
        }
        let token = id();
        let session = archive.details.session_id.clone();
        let command = Command::RestoreSession {
            command_id: token.clone(),
            session_id: session.clone(),
        };
        if self.services.submissions.send_observed(
            Purpose::TranscriptRestore,
            command,
            Some(archive.restore_target()),
            cx,
        ) {
            self.local_archive.update(cx, |archive, cx| {
                archive.track_external_restore(token.clone(), &session, cx)
            });
            self.archive_restore = Some(token);
            self.fault = None;
            cx.emit(Event::Focus);
        }
    }

    /// The same parts in the same order as `turn`, from what the archive read.
    fn archive_turn(
        &self,
        index: usize,
        width: f32,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<AnyElement> {
        let key = self.key;
        let session = &self.archive.as_ref()?.details.session_id;
        let history = self.history.as_ref()?;
        let turn = (history.turns.get(index)).filter(|t| &t.session_id == session)?;
        let p = transcript(Palette::current(cx));
        let pref = SessionViewPreferences::from_setting(
            self.services.model.read(cx).setting("sessionView"),
        );
        let mut body = column()
            .w_full()
            .max_w(px(COLUMN))
            .gap(px(12.))
            .text_size(px(p.chat_size))
            .line_height(relative(1.6));
        if index == 0 && history.before.is_some() {
            body = body.child(if self.paging == Some(crate::history::Edge::Earlier) {
                self.older_edge(p, cx)
            } else {
                // The normal edge also reads by itself. An archive waits.
                let older = button(
                    format!("archive-older-{key}"),
                    "Load earlier messages",
                    p,
                    cx,
                    |this, w, cx| this.retry_older(w, cx),
                );
                row()
                    .h(px(28.))
                    .ml(px(-8.))
                    .text_color(faint(p))
                    .child(notices::sized(older, 24., p))
            });
        }
        if index == 0
            && let Some(notice) = self.workspace_notice(p, cx)
        {
            body = body.child(notice.mb(px(12.)));
        }
        if let Some(day) = line::day_label(history, index) {
            body = body.child(
                row()
                    .w_full()
                    .justify_center()
                    .child(caption(day, p).text_color(faint(p))),
            );
        }
        let items = history
            .items
            .get(&turn.id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let user = turn
            .user_message
            .as_ref()
            .map(|first| items.iter().find(|i| i.id == first.id).unwrap_or(first))
            .or_else(|| items.iter().find(|i| i.kind == ItemKind::UserMessage));
        if let Some(message) = user {
            body = body.child(self.user_bubble(message, window, cx));
        }
        if let Some(notice) = &turn.opening_notice {
            let notice = items.iter().find(|i| i.id == notice.id).unwrap_or(notice);
            body = body.children(self.item(notice, pref, window, cx));
        }
        let reply = answer(turn, items);
        let automatic =
            turn.compaction.is_some_and(|c| c.is_automatic()) && turn.opening_notice.is_some();
        let (last_tasks, work_tasks) = match task_list::place(history, turn) {
            Some((task_list::Place::Last, tasks)) => (Some(tasks), None),
            Some((task_list::Place::Work, tasks)) => (None, Some(tasks)),
            None => (None, None),
        };
        if !automatic {
            let fold = disclosure(key, &turn.id);
            let expanded = self.expanded.contains(&fold);
            body = body
                .children(line::automatic_resume(turn, p))
                .child(self.turn_line(turn, fold, expanded, window, cx));
            if expanded {
                let apart = [user, reply];
                let work = self.archive_work(history, index, &apart, pref, window, cx);
                let tasks = work_tasks.map(|tasks| self.task_list(history, turn, tasks, cx));
                body = body.child(work.children(tasks));
            }
        }
        for item in items.iter().filter(|i| {
            matches!(i.kind, ItemKind::Notice | ItemKind::Plan)
                && i.child_item_id.is_none()
                && !(i.kind == ItemKind::Notice && steer::placed(i))
                && turn.opening_notice.as_ref().is_none_or(|n| n.id != i.id)
        }) {
            body = body.children(self.item(item, pref, window, cx));
        }
        body = body.children(outcome::unsaved_message(turn, p));
        if !compaction::tells_outcome(turn, items) {
            body = body.children(self.failure_notice(turn, false, window, cx));
        }
        if let Some(reply) = reply {
            body = body.child(
                column()
                    .w_full()
                    .gap(px(4.))
                    .children(self.item(reply, pref, window, cx))
                    .child(self.reply_footer(reply, window, cx)),
            );
        }
        body = self.append_turn_files(body, turn, reply, width, cx);
        body = body
            .children(last_tasks.map(|tasks| self.task_list(history, turn, tasks, cx)))
            .children(self.fork_lines(turn, p, cx));
        Some(
            column()
                .id(self.turn_name(&turn.id))
                .w_full()
                .items_center()
                .px(px(12.))
                .pt(px(if index == 0 { 32. } else { 0. }))
                .pb(px(if index + 1 == history.turns.len() {
                    40.
                } else {
                    24.
                }))
                .child(body)
                .into_any_element(),
        )
    }

    /// The work of one Turn. `apart` stands outside of it.
    fn archive_work(
        &self,
        history: &History,
        index: usize,
        apart: &[Option<&HistoryItem>],
        pref: SessionViewPreferences,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let p = transcript(Palette::current(cx));
        let turn = &history.turns[index];
        let items = history
            .items
            .get(&turn.id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut work = column().w_full().gap(px(4.));
        if let Some(cursor) = history.item_before.get(&turn.id).cloned() {
            let turn_id = turn.id.clone();
            work = work.child(
                button(
                    format!("archived-items-{}-{turn_id}", self.key),
                    "Load earlier activity",
                    p,
                    cx,
                    move |this, w, cx| this.older_items(turn_id.clone(), cursor.clone(), w, cx),
                )
                .self_start(),
            );
        }
        let jobs = background::by_item(history, &turn.id);
        let mut at = 0;
        while at < items.len() {
            let item = &items[at];
            let run = work::run(items, at, pref, |_| false);
            at = run.end;
            if work::passed(item, pref)
                || apart.iter().flatten().any(|other| other.id == item.id)
                || item.kind == ItemKind::Plan
                || item.kind == ItemKind::Notice && !steer::placed(item)
            {
                continue;
            }
            work = work.children(
                if item.kind == ItemKind::FileChange && item.work.is_none() {
                    self.item(item, pref, window, cx)
                } else {
                    self.row(
                        history,
                        index,
                        run,
                        pref,
                        rows::Seen::Settled,
                        &jobs,
                        window,
                        cx,
                    )
                },
            );
        }
        if history.request_count(turn) > 0 {
            let requests = history
                .requests
                .get(&turn.id)
                .map(Vec::as_slice)
                .unwrap_or_default();
            work = work.child(self.history_receipts(turn, requests, window, cx));
        }
        work
    }
}

/// A control of the composer that only tells what the Session had.
fn chip(id: String) -> Stateful<Div> {
    row()
        .id(id)
        .role(Role::Label)
        .h(px(28.))
        .flex_shrink_0()
        .gap(px(6.))
        .tooltip(|w, cx| Tooltip::new(FIXED).build(w, cx))
}
