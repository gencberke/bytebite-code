//! Device-local launch choices. The engine owns provider model and effort
//! memory; a project default stores only its instance and model, never effort.
use super::configuration::{Step, Target};
use super::*;
use bytebite_code_contracts::{DraftState, Project};
use gpui_component::input::{Input, InputState, MoveDown, MoveUp};
use rusqlite::{Connection as Db, OpenFlags, params};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Choice {
    instance: String,
    model: String,
}

#[derive(Default)]
pub(in crate::desktop) struct Preferences {
    db: Option<Db>,
    defaults: HashMap<String, Choice>,
    last: Option<String>,
    draft: Option<String>,
    picker: Option<Picker>,
    target_generation: u64,
}

impl Preferences {
    pub(super) fn pinned(&self, draft: &DraftState) -> bool {
        draft
            .project_id
            .as_ref()
            .and_then(|id| self.defaults.get(id))
            .is_some_and(|choice| choice.instance == draft.provider_instance)
    }

    pub(in crate::desktop) fn open(dir: &std::path::Path) -> Self {
        Self::load(dir).unwrap_or_default()
    }

    fn load(dir: &std::path::Path) -> rusqlite::Result<Self> {
        let db = Db::open_with_flags(
            dir.join("projects.sqlite3"),
            OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_timeout(Duration::ZERO)?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS defaults(project TEXT PRIMARY KEY,instance TEXT NOT NULL,model TEXT NOT NULL);
           CREATE TABLE IF NOT EXISTS recent(slot INTEGER PRIMARY KEY,project TEXT);")?;
        let defaults = db
            .prepare("SELECT project,instance,model FROM defaults")?
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    Choice {
                        instance: row.get(1)?,
                        model: row.get(2)?,
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let read = |slot: i32| {
            db.query_row("SELECT project FROM recent WHERE slot=?", [slot], |row| {
                row.get(0)
            })
            .unwrap_or(None)
        };
        Ok(Self {
            defaults,
            last: read(0),
            draft: read(1),
            db: Some(db),
            picker: None,
            target_generation: 0,
        })
    }

    fn save(&mut self, project: &str, value: Option<Choice>) -> bool {
        let Some(db) = &self.db else { return false };
        if let Some(choice) = value {
            if db
                .execute(
                    "INSERT OR REPLACE INTO defaults VALUES(?,?,?)",
                    params![project, choice.instance, choice.model],
                )
                .is_err()
            {
                return false;
            }
            self.defaults.insert(project.into(), choice);
        } else {
            if db
                .execute("DELETE FROM defaults WHERE project=?", [project])
                .is_err()
            {
                return false;
            }
            self.defaults.remove(project);
        }
        true
    }

    fn remember(&mut self, project: Option<&str>, draft: bool) {
        let Some(db) = &self.db else { return };
        for (slot, current) in [(0, &mut self.last), (1, &mut self.draft)] {
            if (slot == 0 && project.is_none())
                || (slot == 1 && !draft)
                || current.as_deref() == project
            {
                continue;
            }
            if db
                .execute(
                    "INSERT OR REPLACE INTO recent VALUES(?,?)",
                    params![slot, project],
                )
                .is_ok()
            {
                *current = project.map(str::to_owned);
            }
        }
    }
}

fn current(draft: &DraftState) -> Option<Choice> {
    if draft.checking || draft.error.is_some() {
        return None;
    }
    Some(Choice {
        instance: draft.provider_instance.clone(),
        model: draft.selection.as_ref()?.model.clone(),
    })
}

fn latest(sessions: &[SessionSummary], project: &str) -> Option<Choice> {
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
    Some(Choice {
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

impl Desktop {
    pub(in crate::desktop) fn restore_when_returning(
        &self,
        key: TabId,
        window: &Window,
        cx: &mut Cx,
    ) {
        let generation = self.projects.target_generation;
        cx.defer_in(window, move |this, _, cx| {
            if this.active == key
                && this.external.is_none()
                && this.projects.target_generation == generation
            {
                this.restore_project(false, cx);
                this.sync_initial_provider(cx);
            }
        });
    }

    pub(in crate::desktop) fn remember_session_project(&mut self) {
        if let Some(project) = self.summary(self.active).and_then(|s| s.project_id.clone()) {
            self.projects.remember(Some(&project), false);
        }
    }

    pub(in crate::desktop) fn restore_project(&mut self, initial: bool, cx: &mut Cx) {
        let Some(tab) = self.tabs.get(&self.active).filter(|t| {
            t.session.is_none() && t.sending.is_none() && !t.intake.busy() && !t.uncertain
        }) else {
            return;
        };
        let edited = tab.draft != Draft::default();
        let Some(draft) = self.model.snapshot.draft.as_ref() else {
            return;
        };
        if self.configuration.blocked(None).is_some()
            || (initial && !draft.workspace.is_empty())
            || (edited && !initial)
        {
            return;
        }
        let saved = if edited {
            &self.projects.draft
        } else {
            &self.projects.last
        };
        if let Some(project) = self
            .model
            .snapshot
            .projects
            .iter()
            .find(|p| Some(&p.id) == saved.as_ref())
            && draft.project_id.as_ref() != Some(&project.id)
        {
            self.configure_workspace(project.root.clone(), Some(project.id.clone()), cx);
        }
    }

    pub(in crate::desktop) fn configure_workspace(
        &mut self,
        workspace: String,
        project_id: Option<String>,
        cx: &mut Cx,
    ) {
        self.projects.target_generation += 1;
        let draft = self.model.snapshot.draft.as_ref();
        let same = draft.is_some_and(|d| d.workspace == workspace && d.project_id == project_id);
        // A no-model Configure on the same target would force another CLI check.
        // A default is a launch preference, not a command to edit the active draft.
        if same
            && self.configuration.blocked(None).is_none()
            && draft.is_some_and(|d| d.error.is_none())
        {
            self.projects.remember(project_id.as_deref(), true);
            return;
        }
        let mut choice = None;
        if !same && let Some(project) = &project_id {
            if let Some(pinned) = self.projects.defaults.get(project) {
                self.initial_provider.picked();
                if self.model.check(&pinned.instance).is_some() {
                    choice = Some(pinned.clone());
                } else {
                    self.notice=Some("Project provider unavailable. Clear the project default or choose another provider.".into());
                }
            } else if let Some(last) = latest(&self.model.snapshot.sessions, project)
                && self
                    .model
                    .check(&last.instance)
                    .is_some_and(|check| usable(check, &last.model))
            {
                choice = Some(last);
            }
        }
        let active = draft.map(|d| d.provider_instance.clone());
        let target = Target {
            workspace,
            project_id,
            instance: choice
                .as_ref()
                .map(|c| c.instance.clone())
                .or_else(|| active.clone()),
            model: choice.map(|c| c.model),
        };
        if let Some(instance) = target.instance.clone()
            && Some(&instance) != active.as_ref()
        {
            self.initial_provider.picked();
            self.configuration.stage(Step::Selected(target));
            self.send(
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

    fn apply_workspace(&mut self, target: Target, cx: &mut Cx) {
        self.configuration.stage(Step::Configured(target.clone()));
        self.send(
            Command::Configure {
                command_id: id(),
                workspace: target.workspace,
                project_id: target.project_id,
                model: target.model,
                effort: None,
            },
            cx,
        );
    }

    /// Both contiguous updates and a replacement snapshot can deliver the
    /// permission edit. A confirmation never belongs to the new revision.
    pub(in crate::desktop) fn reconcile_branch(&mut self, next: &DraftState) {
        let Some(old) = &self.model.snapshot.draft else {
            return;
        };
        if !self.configuration.draft_changed(old, next) {
            return;
        }
        for tab in self.tabs.values_mut().filter(|tab| tab.session.is_none()) {
            if let Some(request) = &mut tab.pending_branch
                && !request.confirmed
                && request.target == BranchTarget::Draft
                && request.expected_draft_revision.as_ref() == Some(&old.work_mode_revision)
            {
                request.expected_draft_revision = Some(next.work_mode_revision.clone());
            }
        }
    }

    pub(in crate::desktop) fn sync_configuration(&mut self, cx: &mut Cx) {
        let snapshot = &self.model.snapshot;
        let draft = snapshot.draft.as_ref().map(|d| {
            (
                d.provider_instance.as_str(),
                d.project_id.as_deref(),
                d.workspace.as_str(),
            )
        });
        match self.configuration.observe(snapshot.sequence, draft) {
            Some(Step::Added(target)) => {
                self.configure_workspace(target.workspace, target.project_id, cx)
            }
            Some(Step::Selected(target)) => self.apply_workspace(target, cx),
            Some(Step::Configured(target)) => {
                self.projects.remember(target.project_id.as_deref(), true)
            }
            Some(Step::Branch {
                key,
                mut request,
                checkout_revision,
            }) => {
                if let Some(tab) = self.tabs.get_mut(&key).filter(|tab| tab.session.is_none())
                    && snapshot
                        .draft
                        .as_ref()
                        .is_some_and(|d| Some(&d.work_mode_revision) == checkout_revision.as_ref())
                {
                    request.expected_draft_revision = checkout_revision;
                    tab.pending_branch = Some(request);
                }
            }
            None => {}
        }
        self.sync_initial_provider(cx);
    }

    pub(super) fn project_default(&self, p: Palette, cx: &Cx) -> Option<Div> {
        if self.configuration.blocked(None).is_some() {
            return None;
        }
        let draft = self.model.snapshot.draft.as_ref()?;
        let project = draft.project_id.as_ref()?;
        let saved = self.projects.defaults.get(project);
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
            let glyph = if choice.is_some() { "pin" } else { "pin-off" };
            body = body.child(
                action(label, label, p, cx, move |this, _, cx| {
                    if this.configuration.blocked(None).is_some()
                        || this.projects.defaults.get(&project) != previous.as_ref()
                        || this.model.snapshot.draft.as_ref().is_none_or(|d| {
                            d.project_id.as_ref() != Some(&project) || current(d) != reviewed
                        })
                    {
                        return;
                    }
                    if !this.projects.save(&project, choice.clone()) {
                        this.notice = Some("Could not save the project default.".into());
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

impl Desktop {
    pub(in crate::desktop) fn open_workspace_picker(&mut self, window: &mut Window, cx: &mut Cx) {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search projects"));
        let listener =
            cx.subscribe_in(&input, window, |this, source, event: &InputEvent, w, cx| {
                let Some(picker) = this.projects.picker.as_mut().filter(|p| &p.input == source)
                else {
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
                            this.choose_place(place, w, cx);
                        }
                    }
                    _ => {}
                }
            });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.projects.picker = Some(Picker {
            input,
            _listen: listener,
            cursor: 0,
            scroll: ScrollHandle::new(),
        });
    }

    pub(in crate::desktop) fn close_workspace_picker(&mut self) {
        self.projects.picker = None;
    }

    fn places(&self, cx: &Cx) -> Vec<Place> {
        let Some(picker) = &self.projects.picker else {
            return vec![];
        };
        let query = picker.input.read(cx).value().to_lowercase();
        let mut projects = self.model.snapshot.projects.iter().collect::<Vec<_>>();
        projects
            .sort_by(|a, b| (!a.pinned, a.position, &a.id).cmp(&(!b.pinned, b.position, &b.id)));
        let mut places = projects
            .into_iter()
            .cloned()
            .map(Place::Project)
            .collect::<Vec<_>>();
        if !managed() {
            let mut folders = self
                .model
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

    fn choose_place(&mut self, place: &Place, window: &mut Window, cx: &mut Cx) {
        let Some(Popover::Workspace(key)) = self.popover else {
            return;
        };
        if self
            .tabs
            .get(&key)
            .is_none_or(|t| t.session.is_some() || t.sending.is_some() || t.intake.busy())
            || !self.dismiss(cx)
        {
            return;
        }
        self.focus_editor(window, cx);
        match place {
            Place::Project(p) if self.model.snapshot.projects.contains(p) => {
                self.configure_workspace(p.root.clone(), Some(p.id.clone()), cx)
            }
            Place::Project(_) => {
                self.notice = Some("The project changed. Choose the project again.".into())
            }
            Place::Recent(path) => self.configure_workspace(path.clone(), None, cx),
            Place::Without if managed() => self.configure_workspace(String::new(), None, cx),
            Place::Without => self.choose_folder(false, window, cx),
            Place::Add => self.choose_folder(true, window, cx),
        }
    }

    fn move_place(&mut self, previous: bool, count: usize, cx: &mut Cx) {
        let Some(picker) = &mut self.projects.picker else {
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

    pub(in crate::desktop) fn workspace_picker(&self, p: Palette, cx: &Cx) -> Div {
        let menu = panel(p).w(px(288.)).p_0().gap_0().overflow_hidden();
        let Some(picker) = &self.projects.picker else {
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
            .capture_action(cx.listener(Self::dismiss_picker))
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
        for project in &self.model.snapshot.projects {
            *names.entry(&project.name).or_insert(0usize) += 1;
        }
        let current = self
            .model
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
            let item = action(
                format!("place-{index}"),
                label,
                p,
                cx,
                move |this, w, cx| this.choose_place(&place, w, cx),
            )
            .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(title.clone()).build(w, cx))
            .when(tall, |row| row.h_auto().items_start().py(px(6.)))
            .px_2()
            .gap_2()
            .when(index == picker.cursor, |el| el.bg(p.hover))
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if let Some(picker) = &mut this.projects.picker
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

#[cfg(test)]
mod tests {
    use super::{Choice, Place, Preferences, Project};
    #[test]
    fn project_defaults_are_local_to_the_id_and_never_include_effort() {
        let directory = tempfile::tempdir().unwrap();
        // The host resolves the store parent before using SQLite NOFOLLOW.
        // macOS temporary directories often start with the /var symlink.
        let root = bytebite_code_contracts::path_spelling::canonical(directory.path()).unwrap();
        let mut prefs = Preferences::load(&root).unwrap();
        let choice = Choice {
            instance: "work".into(),
            model: "large".into(),
        };
        assert!(prefs.save("project-a", Some(choice.clone())));
        prefs.remember(Some("project-a"), true);
        prefs.remember(Some("project-b"), false);
        drop(prefs);
        let mut prefs = Preferences::load(&root).unwrap();
        assert_eq!(prefs.defaults.get("project-a"), Some(&choice));
        assert!(prefs.defaults.get("project-b").is_none());
        assert_eq!(prefs.last.as_deref(), Some("project-b"));
        assert_eq!(prefs.draft.as_deref(), Some("project-a"));
        assert!(prefs.save("project-a", None));
        assert!(Preferences::load(&root).unwrap().defaults.is_empty());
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
