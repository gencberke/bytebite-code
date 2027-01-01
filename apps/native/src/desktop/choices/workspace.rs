//! Where the next Session starts: its folder, project and launch defaults, and
//! the popover that chooses them.
use super::*;
use bytebite_code_contracts::{DraftState, HiddenModels, Project, hidden_models_setting_key};
use bytebite_code_native::submissions::configuration::{Step, Target};
use bytebite_code_native_client::workspace::{LaunchChoice, WorkspacePreferences};
use gpui_component::input::{Escape, Input, InputState, MoveDown, MoveUp};

pub(in crate::desktop) struct Launch {
    pub(super) services: Services,
    pub(in crate::desktop) provider: accounts::InitialProvider,
    saved: WorkspacePreferences,
    picker: Option<Picker>,
    target_generation: u64,
    /// The place chosen while cleanup after a crash refuses every change.
    held: Option<(String, Option<String>)>,
    /// The provider instances the model list is narrowed to. They stay as the
    /// user left them while the app runs.
    pub(super) model_filters: Vec<SharedString>,
}

/// A place was chosen. Only the window can close the popover first.
pub(in crate::desktop) struct Chosen(Place);

impl EventEmitter<Chosen> for Launch {}

impl Launch {
    pub(in crate::desktop) fn new(services: Services, saved: WorkspacePreferences) -> Self {
        Self {
            services,
            provider: Default::default(),
            saved,
            picker: None,
            target_generation: 0,
            held: None,
            model_filters: vec![],
        }
    }

    pub(super) fn pinned(&self, draft: &DraftState) -> bool {
        draft
            .project_id
            .as_deref()
            .and_then(|id| self.saved.project_default(id))
            .is_some_and(|choice| choice.instance == draft.provider_instance)
    }
}

fn current(draft: &DraftState) -> Option<LaunchChoice> {
    if draft.checking || draft.error.is_some() {
        return None;
    }
    Some(LaunchChoice {
        instance: draft.provider_instance.clone(),
        model: draft.selection.as_ref()?.model.clone(),
    })
}

fn latest(sessions: &[SessionSummary], project: &str) -> Option<LaunchChoice> {
    fn used(session: &SessionSummary) -> f64 {
        if session.latest_turn_compaction.is_none() {
            session
                .latest_turn_started_at_ms
                .unwrap_or(session.last_activity_at_ms)
        } else {
            session.last_activity_at_ms
        }
    }
    let last = sessions
        .iter()
        .filter(|s| {
            s.project_id.as_deref() == Some(project)
                && s.archive.is_none()
                && s.created_by_session_id.is_none()
                && s.delegated_by.is_none()
        })
        .reduce(|previous, next| {
            if used(next) > used(previous) {
                next
            } else {
                previous
            }
        })?;
    Some(LaunchChoice {
        instance: last.provider_instance.clone(),
        model: last.latest_model_selection.model.clone(),
    })
}

fn usable(check: &ProviderCheck, model: &str) -> bool {
    !check.checking
        && check.error.is_none()
        && check.availability.as_ref().is_some_and(|a| {
            a.compatibility.refusal().is_none() && a.models.iter().any(|m| m.id == model)
        })
}

/// The provider and model the last Session of a project suggests. A model that
/// was hidden since is not chosen again by itself, so the account picks another.
fn suggestion(
    last: LaunchChoice,
    check: &ProviderCheck,
    hidden: &HiddenModels,
) -> Option<(String, Option<String>)> {
    if !usable(check, &last.model) {
        return None;
    }
    let models = &check.availability.as_ref()?.models;
    let shown = models
        .iter()
        .any(|model| model.id == last.model && !hidden.hides(model));
    Some((last.instance, shown.then_some(last.model)))
}

impl Desktop {
    pub(in crate::desktop) fn restore_when_returning(
        &self,
        key: TabId,
        window: &Window,
        cx: &mut Cx,
    ) {
        let generation = self.launch.read(cx).target_generation;
        cx.defer_in(window, move |this, _, cx| {
            if this.state(cx).active == key
                && this.external.is_none()
                && this.launch.read(cx).target_generation == generation
            {
                this.restore_project(false, cx);
                this.sync_initial_provider(cx);
            }
        });
    }

    pub(in crate::desktop) fn remember_session_project(&self, cx: &mut App) {
        if let Some(project) = self
            .summary(self.state(cx).active, cx)
            .and_then(|s| s.project_id.clone())
        {
            self.launch
                .update(cx, |launch, _| launch.saved.remember_session(&project));
        }
    }

    pub(in crate::desktop) fn restore_project(&self, initial: bool, cx: &mut Cx) {
        let Some(tab) = self.tab(self.state(cx).active, cx).filter(|t| {
            t.session.is_none() && t.sending.is_none() && !t.intake.busy() && !t.uncertain
        }) else {
            return;
        };
        let edited = tab.draft != Draft::default();
        self.launch
            .update(cx, |launch, cx| launch.restore_project(edited, initial, cx));
    }

    /// Both contiguous updates and a replacement snapshot can deliver the
    /// permission edit. A confirmation never belongs to the new revision.
    pub(in crate::desktop) fn reconcile_branch(&mut self, next: &DraftState, cx: &mut App) {
        let Some(old) = &self.model.read(cx).snapshot.draft else {
            return;
        };
        let revision = old.work_mode_revision.clone();
        if !self.submissions.update(cx, |sub, cx| {
            self.model
                .read(cx)
                .snapshot
                .draft
                .as_ref()
                .is_some_and(|old| sub.configuration.draft_changed(old, next))
        }) {
            return;
        }
        for view in self.tabs.values() {
            if view.read(cx).session.is_some() {
                continue;
            }
            let mut tab = view.as_mut(cx);
            if let Some(request) = &mut tab.pending_branch
                && !request.confirmed
                && request.target == BranchTarget::Draft
                && request.expected_draft_revision.as_ref() == Some(&revision)
            {
                request.expected_draft_revision = Some(next.work_mode_revision.clone());
            }
        }
    }

    pub(in crate::desktop) fn sync_configuration(&mut self, cx: &mut Cx) {
        let step = self.submissions.update(cx, |sub, cx| {
            let snapshot = &self.model.read(cx).snapshot;
            let draft = snapshot.draft.as_ref().map(|d| {
                (
                    d.provider_instance.as_str(),
                    d.project_id.as_deref(),
                    d.workspace.as_str(),
                )
            });
            sub.configuration.observe(snapshot.sequence, draft)
        });
        match step {
            Some(Step::Added(target)) => self.launch.update(cx, |launch, cx| {
                launch.configure_workspace(target.workspace, target.project_id, cx)
            }),
            Some(Step::Selected(target)) => self
                .launch
                .update(cx, |launch, cx| launch.apply_workspace(target, cx)),
            Some(Step::Configured(target)) => self.launch.update(cx, |launch, _| {
                launch.saved.remember_draft(target.project_id.as_deref())
            }),
            Some(Step::Branch {
                key,
                mut request,
                checkout_revision,
            }) if self.tab(key, cx).is_some_and(|tab| tab.session.is_none())
                && self
                    .model
                    .read(cx)
                    .snapshot
                    .draft
                    .as_ref()
                    .is_some_and(|d| Some(&d.work_mode_revision) == checkout_revision.as_ref()) =>
            {
                request.expected_draft_revision = checkout_revision;
                self.tabs[&key].as_mut(cx).pending_branch = Some(request);
            }
            Some(Step::Branch { .. }) | None => {}
        }
        self.launch
            .update(cx, |launch, cx| launch.resume_workspace(cx));
        self.sync_initial_provider(cx);
    }

    pub(in crate::desktop) fn choose_place(
        &mut self,
        Chosen(place): &Chosen,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(Popover::Workspace(key)) = self.state(cx).popover else {
            return;
        };
        if self
            .tab(key, cx)
            .is_none_or(|t| t.session.is_some() || t.sending.is_some() || t.intake.busy())
            || !self.dismiss(cx)
        {
            return;
        }
        self.focus_editor(window, cx);
        self.launch
            .update(cx, |launch, cx| launch.start_in(place, window, cx));
    }
}

impl Launch {
    fn restore_project(&mut self, edited: bool, initial: bool, cx: &mut Context<Self>) {
        let Some(draft) = self.services.model.read(cx).snapshot.draft.as_ref() else {
            return;
        };
        if self
            .services
            .submissions
            .read(cx)
            .configuration
            .blocked(None)
            .is_some_and(|_| self.held.is_none())
            || (initial && !draft.workspace.is_empty())
            || (edited && !initial)
        {
            return;
        }
        let saved = if edited {
            self.saved.draft_project()
        } else {
            self.saved.last_project()
        };
        if let Some(project) = self
            .services
            .model
            .read(cx)
            .snapshot
            .projects
            .iter()
            .find(|p| Some(p.id.as_str()) == saved)
            && draft.project_id.as_ref() != Some(&project.id)
        {
            self.configure_workspace(project.root.clone(), Some(project.id.clone()), cx);
        }
    }

    pub(in crate::desktop) fn configure_workspace(
        &mut self,
        workspace: String,
        project_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.target_generation += 1;
        // A refusal would block New session until someone picks the place again.
        if self.recovering(cx) {
            self.saved.remember_draft(project_id.as_deref());
            self.hold(Some((workspace, project_id)), cx);
            return;
        }
        self.hold(None, cx);
        let draft = self.services.model.read(cx).snapshot.draft.as_ref();
        let same = draft.is_some_and(|d| d.workspace == workspace && d.project_id == project_id);
        // A no-model Configure on the same target would force another CLI check.
        // A default is a launch preference, not a command to edit the active draft.
        if same
            && self
                .services
                .submissions
                .read(cx)
                .configuration
                .blocked(None)
                .is_none()
            && draft.is_some_and(|d| d.error.is_none())
        {
            self.saved.remember_draft(project_id.as_deref());
            return;
        }
        let active = draft.map(|d| d.provider_instance.clone());
        let mut choice = None;
        if !same && let Some(project) = &project_id {
            if let Some(pinned) = self.saved.project_default(project) {
                self.provider.picked();
                if self
                    .services
                    .model
                    .read(cx)
                    .check(&pinned.instance)
                    .is_some()
                {
                    choice = Some((pinned.instance.clone(), Some(pinned.model.clone())));
                } else {
                    self.services.notices.show("Project provider unavailable. Clear the project default or choose another provider.".into(), cx);
                }
            } else {
                let model = self.services.model.read(cx);
                choice = latest(&model.snapshot.sessions, project).and_then(|last| {
                    let key = hidden_models_setting_key(&last.instance);
                    let setting = model.settings.settings.iter().find(|s| s.key == key);
                    let check = model.check(&last.instance)?;
                    suggestion(last, check, &HiddenModels::read(setting))
                });
            }
        }
        let (instance, model) = choice.map_or((active.clone(), None), |(instance, model)| {
            (Some(instance), model)
        });
        let target = Target {
            workspace,
            project_id,
            instance,
            model,
        };
        if let Some(instance) = target.instance.clone()
            && Some(&instance) != active.as_ref()
        {
            self.provider.picked();
            self.services
                .submissions
                .update(cx, |sub, _| sub.configuration.stage(Step::Selected(target)));
            self.services.submissions.send(
                Purpose::WorkSettings,
                Command::SelectProvider {
                    command_id: id(),
                    provider_instance: instance,
                },
                cx,
            );
        } else {
            self.apply_workspace(target, cx);
        }
    }

    /// Cleanup after a crash still runs. One that failed needs a restart, and
    /// the refusal of the engine says so.
    pub(super) fn recovering(&self, cx: &App) -> bool {
        self.services.model.read(cx).snapshot.runtime_cleaning
    }

    /// The engine can be ready a moment before the window learns of it. Nothing
    /// may start in the old place then.
    fn hold(&mut self, place: Option<(String, Option<String>)>, cx: &mut Context<Self>) {
        let holding = place.is_some();
        self.held = place;
        let submissions = &self.services.submissions;
        if submissions.read(cx).configuration.holding != holding {
            submissions.update(cx, |sub, cx| {
                sub.configuration.holding = holding;
                cx.notify();
            });
        }
    }

    fn resume_workspace(&mut self, cx: &mut Context<Self>) {
        let submissions = self.services.submissions.read(cx);
        if self.held.is_none()
            || self.recovering(cx)
            || !submissions.online
            || submissions.closing()
        {
            return;
        }
        let held = self.held.clone();
        self.hold(None, cx);
        let projects = &self.services.model.read(cx).snapshot.projects;
        let known = |id: &String| projects.iter().any(|project| &project.id == id);
        if let Some((workspace, project)) =
            held.filter(|(_, project)| project.as_ref().is_none_or(known))
        {
            self.configure_workspace(workspace, project, cx);
        }
    }

    fn apply_workspace(&mut self, target: Target, cx: &mut Context<Self>) {
        self.services.submissions.update(cx, |sub, _| {
            sub.configuration.stage(Step::Configured(target.clone()))
        });
        self.services.submissions.send(
            Purpose::WorkSettings,
            Command::Configure {
                command_id: id(),
                workspace: target.workspace,
                project_id: target.project_id,
                model: target.model,
                effort: None,
                modes: vec![],
                provider_instance: None,
            },
            cx,
        );
    }

    pub(in crate::desktop) fn project_default(
        &self,
        p: Palette,
        cx: &Context<Self>,
    ) -> Option<Div> {
        // It stays while a model or an effort is on its way, so the card keeps its size.
        if self
            .services
            .submissions
            .read(cx)
            .configuration
            .moving_draft()
        {
            return None;
        }
        let draft = self.services.model.read(cx).snapshot.draft.as_ref()?;
        let project = draft.project_id.as_ref()?;
        let saved = self.saved.project_default(project);
        let value = current(draft);
        if value.is_none() && saved.is_none() {
            return None;
        }
        let mut body = column().border_t_1().border_color(p.border).p_1().gap_1();
        let mut options = vec![];
        if saved != value.as_ref() && value.is_some() {
            options.push((
                if saved.is_some() {
                    "Replace project default"
                } else {
                    "Set as project default"
                },
                value.clone(),
            ));
        }
        if saved.is_some() {
            options.push(("Clear project default", None));
        }
        for (label, choice) in options {
            let project = project.clone();
            let reviewed = value.clone();
            let previous = saved.cloned();
            let glyph = if choice.is_some() { "pin" } else { "unpin" };
            body = body.child(
                action(label, label, p, cx, move |this, _, cx| {
                    let configuration = &this.services.submissions.read(cx).configuration;
                    if configuration.moving_draft()
                        || configuration.changing_draft()
                        || this.saved.project_default(&project) != previous.as_ref()
                        || this
                            .services
                            .model
                            .read(cx)
                            .snapshot
                            .draft
                            .as_ref()
                            .is_none_or(|d| {
                                d.project_id.as_ref() != Some(&project) || current(d) != reviewed
                            })
                    {
                        return;
                    }
                    if !this.saved.save_default(&project, choice.clone()) {
                        this.services
                            .notices
                            .show("Could not save the project default.".into(), cx);
                    }
                    cx.notify();
                })
                .px_2()
                .gap_2()
                .text_color(p.muted)
                .child(mark(glyph, 14., p.muted))
                .child(label),
            );
        }
        Some(body)
    }
}

struct Picker {
    input: Entity<InputState>,
    _listen: Subscription,
    cursor: usize,
    scroll: ScrollHandle,
}

#[derive(Clone, PartialEq)]
enum Place {
    Project(Project),
    Recent(String),
    Without,
    Add,
}

impl Place {
    fn matches(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        let value = match self {
            Self::Project(p) => format!("{} {} {}", p.name, p.root, p.id),
            Self::Recent(path) => format!("folder {path}"),
            Self::Without => "without a project folder".into(),
            Self::Add => "add project".into(),
        }
        .to_lowercase();
        query.split_whitespace().all(|word| value.contains(word))
    }
}

pub(in crate::desktop) fn managed() -> bool {
    !cfg!(feature = "acceptance") || std::env::var_os("BYTEBITE_CODE_WORKSPACE").is_none()
}

impl Launch {
    pub(in crate::desktop) fn open_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search projects"));
        let listener =
            cx.subscribe_in(&input, window, |this, source, event: &InputEvent, _, cx| {
                let Some(picker) = this.picker.as_mut().filter(|p| &p.input == source) else {
                    return;
                };
                match event {
                    InputEvent::Change => {
                        picker.cursor = 0;
                        picker.scroll.scroll_to_item(0);
                        cx.notify();
                    }
                    InputEvent::PressEnter { shift: false, .. } => {
                        let index = picker.cursor;
                        if let Some(place) = this.places(cx).get(index) {
                            cx.emit(Chosen(place.clone()));
                        }
                    }
                    _ => {}
                }
            });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.picker = Some(Picker {
            input,
            _listen: listener,
            cursor: 0,
            scroll: ScrollHandle::new(),
        });
    }

    pub(in crate::desktop) fn close_picker(&mut self) {
        self.picker = None;
    }

    fn places(&self, cx: &App) -> Vec<Place> {
        let Some(picker) = &self.picker else {
            return vec![];
        };
        let query = picker.input.read(cx).value().to_lowercase();
        let mut projects = self
            .services
            .model
            .read(cx)
            .snapshot
            .projects
            .iter()
            .collect::<Vec<_>>();
        projects
            .sort_by(|a, b| (!a.pinned, a.position, &a.id).cmp(&(!b.pinned, b.position, &b.id)));
        let mut places = projects
            .into_iter()
            .cloned()
            .map(Place::Project)
            .collect::<Vec<_>>();
        if !managed() {
            let mut folders = self
                .services
                .model
                .read(cx)
                .snapshot
                .sessions
                .iter()
                .filter(|s| s.project_id.is_none() && !s.workspace.is_empty())
                .collect::<Vec<_>>();
            folders.sort_by(|a, b| b.last_activity_at_ms.total_cmp(&a.last_activity_at_ms));
            let mut seen = HashSet::new();
            places.extend(
                folders
                    .into_iter()
                    .filter(|s| seen.insert(s.workspace.clone()))
                    .map(|s| Place::Recent(s.workspace.clone())),
            );
        }
        places.extend([Place::Without, Place::Add]);
        places.retain(|p| p.matches(&query));
        places
    }

    fn start_in(&mut self, place: &Place, window: &Window, cx: &mut Context<Self>) {
        match place {
            Place::Project(p) if self.services.model.read(cx).snapshot.projects.contains(p) => {
                self.configure_workspace(p.root.clone(), Some(p.id.clone()), cx)
            }
            Place::Project(_) => self
                .services
                .notices
                .show("The project changed. Choose the project again.".into(), cx),
            Place::Recent(path) => self.configure_workspace(path.clone(), None, cx),
            Place::Without if managed() => self.configure_workspace(String::new(), None, cx),
            Place::Without => self.choose_folder(false, window, cx),
            Place::Add => self.choose_folder(true, window, cx),
        }
    }

    fn move_place(&mut self, previous: bool, count: usize, cx: &mut Context<Self>) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        if picker.input.read(cx).is_composing() {
            return;
        }
        if count != 0 {
            picker.cursor = (picker.cursor + if previous { count - 1 } else { 1 }) % count;
            picker.scroll.scroll_to_item(picker.cursor);
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(in crate::desktop) fn workspace_picker(
        &self,
        escape: impl Fn(&Escape, &mut Window, &mut App) + 'static,
        p: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let menu = panel(p).w(px(288.)).p_0().gap_0().overflow_hidden();
        let Some(picker) = &self.picker else {
            return menu;
        };
        let places = self.places(cx);
        let count = places.len();
        let search = row()
            .h(px(36.))
            .px_3()
            .gap_2()
            .border_b_1()
            .border_color(p.border)
            .capture_action(
                cx.listener(move |this, _: &MoveUp, _, cx| this.move_place(true, count, cx)),
            )
            .capture_action(
                cx.listener(move |this, _: &MoveDown, _, cx| this.move_place(false, count, cx)),
            )
            .capture_action(escape)
            .on_action(|_: &gpui_component::input::Enter, _, cx| cx.stop_propagation())
            .child(mark("search", 16., p.muted))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&picker.input)
                        .aria_label("Search projects")
                        .appearance(false)
                        .px_0()
                        .bordered(false)
                        .focus_bordered(false)
                        .w_full()
                        .text_size(px(p.ui_size))
                        .text_color(p.foreground),
                ),
            );
        let mut list = column()
            .id("project-options")
            .max_h(px(300.))
            .overflow_y_scroll()
            .track_scroll(&picker.scroll)
            .p_1();
        if count == 0 {
            list = list.child(
                row()
                    .justify_center()
                    .h(px(64.))
                    .child("No project matches."),
            );
        }
        let mut names = HashMap::new();
        for project in &self.services.model.read(cx).snapshot.projects {
            *names.entry(&project.name).or_insert(0usize) += 1;
        }
        let current = self
            .services
            .model
            .read(cx)
            .snapshot
            .draft
            .as_ref()
            .and_then(|d| d.project_id.as_ref());
        let section = |name: &'static str| caption(name, p).h(px(26.)).pt(px(6.)).px_2();
        let mut group = "";
        for (index, place) in places.into_iter().enumerate() {
            let (heading, glyph, label, detail, checked) = match &place {
                Place::Project(item) => (
                    "Projects",
                    "folder",
                    item.name.clone(),
                    (names[&item.name] > 1).then(|| item.root.clone()),
                    current == Some(&item.id),
                ),
                Place::Recent(path) => ("Recent folders", "folder", path.clone(), None, false),
                Place::Without if managed() => (
                    "",
                    "folder-open",
                    "Without a project".into(),
                    Some("Start in a separate workspace for this session.".into()),
                    false,
                ),
                Place::Without => (
                    "",
                    "folder-open",
                    "Without a project…".into(),
                    Some("Work in a folder. It can become a project later.".into()),
                    false,
                ),
                Place::Add => ("", "plus", "Add project…".into(), None, false),
            };
            let mut entry = column().flex_shrink_0();
            // The empty Projects group still labels the initial picker.
            // Keep it in the first list entry so arrow-key offsets stay exact.
            if index == 0 && names.is_empty() && picker.input.read(cx).value().is_empty() {
                entry = entry.child(section("Projects"));
                group = "Projects";
            }
            if group != heading {
                group = heading;
                entry = entry.child(if heading.is_empty() {
                    separator(p).mx(px(-4.)).my(px(4.))
                } else {
                    section(heading)
                });
            }
            let mut text = column()
                .flex_1()
                .child(div().truncate().child(label.clone()));
            let tall = detail.is_some();
            if let Some(detail) = detail {
                text = text.child(caption(detail, p).line_height(px(p.ui_size + 2.)));
            }
            let title = match &place {
                Place::Project(project) => project.root.clone(),
                _ => label.clone(),
            };
            let item = action(format!("place-{index}"), label, p, cx, move |_, _, cx| {
                cx.emit(Chosen(place.clone()))
            })
            .tooltip(move |w, cx| {
                bytebite_code_native::tooltip::Tooltip::new(title.clone()).build(w, cx)
            })
            .when(tall, |row| row.h_auto().items_start().py(px(6.)))
            .px_2()
            .gap_2()
            .when(index == picker.cursor, |el| el.bg(p.hover))
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if let Some(picker) = &mut this.picker
                    && picker.cursor != index
                {
                    picker.cursor = index;
                    cx.notify();
                }
            }))
            .child(mark(glyph, 16., p.muted).when(tall, |icon| icon.mt(px(2.))))
            .child(text)
            .when(checked, |el| el.child(mark("check", 16., p.foreground)));
            list = list.child(entry.child(item));
        }
        menu.child(search).child(list)
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod recovery_tests {
    use super::*;
    use crate::desktop::test_window::on_a_window;
    use ::core::prelude::v1::test;
    use serde_json::json;

    #[test]
    fn cleanup_after_a_crash_only_delays_the_saved_project() {
        on_a_window(
            "desktop::choices::workspace::recovery_tests::cleanup_after_a_crash_only_delays_the_saved_project",
            |shown| {
                shown.event(json!({"kind":"projectChanged","project":{
                    "id":"saved","name":"Saved","root":"/saved","position":0,"pinned":false
                }}));
                let clean = |shown: &mut crate::desktop::test_window::Shown, running| {
                    shown.act(|this, _, cx| {
                        this.model.update(cx, |model, cx| {
                            model.snapshot.runtime_cleaning = running;
                            cx.notify();
                        });
                    });
                };
                clean(shown, true);
                let configured = |this: &Desktop| {
                    this.receipt_log
                        .iter()
                        .any(|(purpose, _)| *purpose == Purpose::WorkSettings)
                };
                shown.act(|this, _, cx| {
                    this.launch.update(cx, |launch, _| {
                        launch.saved.remember_session("saved");
                    });
                    this.restore_project(false, cx);
                });
                shown.read(|this, cx| {
                    let changes = &this.submissions.read(cx).configuration;
                    // Waiting, not failed: nobody has to choose again.
                    assert!(changes.blocked(None).is_some());
                    assert!(changes.changing_draft());
                    assert!(!configured(this));
                    assert!(this.launch.read(cx).held.is_some());
                });
                shown.event(json!({"kind":"runtimeRecoveryChanged","error":null}));
                shown.read(|this, cx| {
                    assert!(this.launch.read(cx).held.is_none());
                    assert!(!this.submissions.read(cx).configuration.holding);
                    assert!(
                        configured(this)
                            || this.submissions.read(cx).configuration.changing_draft()
                    );
                });
                // Nothing ends a failed cleanup but a restart, so its reason
                // must come back at once instead of a wait without end.
                clean(shown, true);
                shown.act(|this, _, cx| {
                    this.launch.update(cx, |launch, cx| {
                        launch.configure_workspace("/other".into(), None, cx);
                        assert!(launch.held.is_some());
                    });
                });
                shown.event(json!({"kind":"runtimeRecoveryChanged","error":"Restart"}));
                shown.read(|this, cx| {
                    assert!(this.launch.read(cx).held.is_none());
                    assert!(!this.submissions.read(cx).configuration.holding);
                });
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{HiddenModels, LaunchChoice, Place, Project, suggestion};

    #[test]
    fn a_project_does_not_bring_back_a_model_that_was_hidden() {
        let info = |id: &str| {
            serde_json::json!({
                "id":id, "label":id, "efforts":[], "defaultEffort":"", "isDefault":false
            })
        };
        let models = serde_json::json!([info("x"), info("y")]);
        let check = super::super::model::tests::check("work", models);
        let last = || LaunchChoice {
            instance: "work".into(),
            model: "x".into(),
        };
        let mut hidden = HiddenModels::default();
        let shown = suggestion(last(), &check, &hidden);
        assert_eq!(shown, Some(("work".into(), Some("x".into()))));
        hidden.models.insert("x".into());
        let other = suggestion(last(), &check, &hidden);
        assert_eq!(other, Some(("work".into(), None)));
    }

    #[test]
    fn project_search_disambiguates_same_named_folders() {
        let project = |name: &str| {
            Place::Project(Project {
                id: name.into(),
                name: "Client".into(),
                root: format!("/{name}/client"),
                position: 0,
                pinned: false,
            })
        };
        assert!(project("work").matches("client /work"));
        assert!(!project("private").matches("client /work"));
        assert!(!Place::Without.matches("client"));
    }
}
