use super::*;
use activity::ProjectSort;
use bytebite_code_contracts::Project;
use gpui_component::input::{Input, InputState};

pub(super) enum Edit {
    Rename {
        project: Project,
        field: Entity<InputState>,
        _listener: Subscription,
    },
    Remove {
        project: Project,
    },
}

impl Sidebar {
    pub(in crate::desktop) fn editing_project(&self) -> bool {
        self.sidebar_state.edit.is_some()
    }

    /// The name field of the project that is renamed in its heading.
    pub(super) fn project_name_field(&self, id: &str) -> Option<&Entity<InputState>> {
        match self.sidebar_state.edit.as_ref()? {
            Edit::Rename { project, field, .. } if project.id == id => Some(field),
            _ => None,
        }
    }
}

fn neighbor<'a>(projects: &'a [Project], current: &Project, up: bool) -> Option<&'a Project> {
    let order = |p: &Project| (p.position, p.id.as_str().cmp(&current.id));
    let current_order = order(current);
    let peers = projects
        .iter()
        .filter(|p| p.pinned == current.pinned && p.id != current.id);
    if up {
        peers
            .filter(|p| order(p) < current_order)
            .max_by_key(|p| (p.position, &p.id))
    } else {
        peers
            .filter(|p| order(p) > current_order)
            .min_by_key(|p| (p.position, &p.id))
    }
}

impl Sidebar {
    fn project_current(&self, project: &Project, cx: &App) -> bool {
        self.state(cx).popover.as_ref() == Some(&Popover::Project(project.id.clone()))
            && self
                .services
                .model
                .read(cx)
                .snapshot
                .projects
                .iter()
                .any(|item| item == project)
    }

    fn apply_project(&mut self, project: &Project, command: Command, cx: &mut Cx) {
        if !self.project_current(project, cx) {
            self.services.notices.show(
                "The project changed. Reopen its menu and try again.".into(),
                cx,
            );
            cx.emit(SidebarEvent::Dismiss);
        } else if self.services.submissions.send(Purpose::Other, command, cx) {
            cx.emit(SidebarEvent::Dismiss);
        }
        cx.notify();
    }

    pub(super) fn rename_project(&mut self, cx: &mut Cx) {
        let Some(Edit::Rename { project, field, .. }) = &self.sidebar_state.edit else {
            return;
        };
        let name = field.read(cx).value().trim().to_owned();
        if name.is_empty() || name == project.name {
            cx.emit(SidebarEvent::Dismiss);
            return;
        }
        let project = project.clone();
        self.apply_project(
            &project,
            Command::RenameProject {
                command_id: id(),
                project_id: project.id.clone(),
                name,
            },
            cx,
        );
    }

    fn project_action(
        &self,
        key: &'static str,
        label: &'static str,
        glyph: &'static str,
        p: Palette,
        cx: &Cx,
        handler: impl Fn(&mut Sidebar, &mut Window, &mut Cx) + 'static,
    ) -> Stateful<Div> {
        action(key, label, p, cx, move |this, w, cx| {
            this.sidebar_state.sorting = false;
            handler(this, w, cx);
        })
        .on_hover(cx.listener(|this, over: &bool, _, cx| {
            if *over && std::mem::take(&mut this.sidebar_state.sorting) {
                cx.notify();
            }
        }))
        .w_full()
        .h(px(28.))
        .px_2()
        .gap_2()
        .child(mark(glyph, 16., p.muted))
        .child(label)
    }

    fn choose_project_sort(&mut self, key: &str, choice: ProjectSort, cx: &mut Cx) {
        let value = self.sidebar_state.preference(self.services.model.read(cx));
        if ProjectSort::read(value, key) == choice {
            return;
        }
        let mut setting = value.cloned().unwrap_or_else(|| json!({"view":"projects"}));
        choice.set(&mut setting, key);
        self.save_sidebar(setting, cx);
    }

    fn open_sort(&mut self, keyboard: bool, w: &mut Window, cx: &mut Cx) {
        if keyboard {
            self.focus_submenu(w, cx);
        }
        if !self.sidebar_state.sorting {
            self.sidebar_state.sorting = true;
            cx.notify();
        }
    }

    fn sort_sessions(&self, key: &str, p: Palette, cx: &Cx) -> Stateful<Div> {
        let open = self.sidebar_state.sorting;
        action("sort-sessions", "Sort sessions", p, cx, |this, w, cx| {
            this.open_sort(w.last_input_was_keyboard(), w, cx);
        })
        .aria_expanded(open)
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, w, cx| {
            if event.keystroke.key == "right" && !event.keystroke.modifiers.modified() {
                cx.stop_propagation();
                w.prevent_default();
                this.open_sort(true, w, cx);
            }
        }))
        .on_hover(cx.listener(|this, over: &bool, w, cx| {
            if *over {
                this.open_sort(false, w, cx);
            }
        }))
        .relative()
        .w_full()
        .h(px(28.))
        .px_2()
        .gap_2()
        .child(mark("sort", 16., p.muted))
        .child(fill().child("Sort sessions"))
        .child(mark("chevron-right", 16., p.muted))
        .when(open, |row| {
            let selected = ProjectSort::read(
                self.sidebar_state.preference(self.services.model.read(cx)),
                key,
            );
            let first = self.state(cx).filter_focus.as_ref().map(|(_, first)| first);
            let mut menu = panel(p)
                .w(px(160.))
                .gap_0()
                .p(px(4.))
                .occlude()
                .on_key_down(|event, _, cx| {
                    if event.keystroke.key == "right" {
                        cx.stop_propagation();
                    }
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
            for (choice, label) in [
                (ProjectSort::Created, "Date created"),
                (ProjectSort::Activity, "Last activity"),
                (ProjectSort::Name, "Name"),
            ] {
                let key = key.to_owned();
                let checked = selected == choice;
                menu = menu.child(
                    action(format!("sort-{label}"), label, p, cx, move |this, w, cx| {
                        let key = key.clone();
                        this.run_menu(
                            std::rc::Rc::new(move |this, _, cx| {
                                this.choose_project_sort(&key, choice, cx)
                            }),
                            w,
                            cx,
                        );
                    })
                    .when_some(first.filter(|_| checked), |el, focus| el.track_focus(focus))
                    .role(Role::MenuItemRadio)
                    .aria_toggled(checked.into())
                    .w_full()
                    .h(px(28.))
                    .px_2()
                    .gap_2()
                    .child(mark("check", 14., p.muted).when(!checked, |check| check.opacity(0.)))
                    .child(label),
                );
            }
            row.bg(p.hover)
                .child(div().absolute().left(px(202.)).top(px(-5.)).child(
                    deferred(anchored().snap_to_window_with_margin(px(8.)).child(menu)).priority(2),
                ))
        })
    }

    pub(in crate::desktop) fn project_menu(&self, project_id: &str, p: Palette, cx: &Cx) -> Div {
        let editing = self.sidebar_state.edit.is_some();
        let menu = if editing {
            confirmation(p)
        } else {
            panel(p).w(px(208.))
        };
        // The transient peer heading includes its epoch. Only the computer
        // and Project IDs belong in the persisted preference.
        if project_id.starts_with("peer:") {
            let key = self.sidebar_rows.iter().find_map(|item| {
                let Row::Heading {
                    source,
                    key,
                    project: Some(project),
                    ..
                } = item
                else {
                    return None;
                };
                if key != project_id {
                    return None;
                }
                let owner = self.sidebar_state.computers.source(*source)?;
                Some(activity::project_sort_key(
                    project,
                    Some(owner.peer.activity_id()),
                ))
            });
            return match key {
                Some(key) => menu
                    .gap_0()
                    .p(px(4.))
                    .child(self.sort_sessions(&key, p, cx)),
                None => menu.child(caption("Project unavailable", p)),
            };
        }
        let Some(item) = self
            .services
            .model
            .read(cx)
            .snapshot
            .projects
            .iter()
            .find(|s| s.id == project_id)
        else {
            return menu.child(caption("Project unavailable", p));
        };
        let cancel = button("cancel-project", "Cancel", p, cx, |_, _, cx| {
            cx.emit(SidebarEvent::Dismiss);
        });
        if let Some(edit) = &self.sidebar_state.edit {
            let reviewed = match edit {
                Edit::Rename { project, .. } | Edit::Remove { project } => project,
            };
            if reviewed != item {
                return menu
                    .child(caption(
                        "The project changed. Reopen the menu to review it.",
                        p,
                    ))
                    .child(cancel);
            }
            let content = menu;
            match edit {
                Edit::Rename { field, .. } => {
                    return content
                        .child("Project name")
                        .child(Input::new(field))
                        .child(
                            row().justify_end().gap_1().child(cancel).child(
                                button("save-project", "Save", p, cx, |this, _, cx| {
                                    this.rename_project(cx)
                                })
                                .bg(p.accent)
                                .text_color(p.accent_text),
                            ),
                        );
                }
                Edit::Remove { project } => {
                    let title = format!("Remove “{}”?", project.name);
                    let description = "The project is removed from the sidebar. Its sessions stay, listed under their folder. No workspace files are removed.";
                    let project = project.clone();
                    let remove = button(
                        "confirm-project-removal",
                        "Remove",
                        p,
                        cx,
                        move |this, _, cx| {
                            if matches!(&this.sidebar_state.edit, Some(Edit::Remove { project: reviewed }) if reviewed == &project)
                            {
                                this.apply_project(
                                    &project,
                                    Command::RemoveProject {
                                        command_id: id(),
                                        project_id: project.id.clone(),
                                    },
                                    cx,
                                );
                            }
                        },
                    );
                    return content
                        .child(div().font_weight(FontWeight::MEDIUM).child(title))
                        .child(caption(description, p))
                        .child(
                            row()
                                .justify_end()
                                .gap_2()
                                .child(cancel)
                                .child(destructive(remove, p)),
                        );
                }
            }
        }
        let mut menu = menu.gap_0().p(px(4.));
        let project = item.clone();
        menu = menu.child(self.project_action(
            "rename-project",
            "Rename",
            "pencil",
            p,
            cx,
            move |this, window, cx| {
                if !this.project_current(&project, cx) {
                    return;
                }
                let field =
                    cx.new(|cx| InputState::new(window, cx).default_value(project.name.clone()));
                let listener = cx.subscribe(&field, |this, _, event: &InputEvent, cx| {
                    let left = matches!(event, InputEvent::Blur) && this.renames_in_row(cx);
                    if left || matches!(event, InputEvent::PressEnter { .. }) {
                        this.rename_project(cx);
                    }
                });
                field.update(cx, |input, cx| {
                    input.focus(window, cx);
                    input.select_all(window, cx);
                });
                this.sidebar_state.edit = Some(Edit::Rename {
                    project: project.clone(),
                    field,
                    _listener: listener,
                });
                cx.notify();
            },
        ));
        let project = item.clone();
        menu = menu.child(self.project_action(
            "pin-project",
            if item.pinned { "Unpin" } else { "Pin" },
            if item.pinned { "unpin" } else { "pin" },
            p,
            cx,
            move |this, _, cx| {
                this.apply_project(
                    &project,
                    Command::PinProject {
                        command_id: id(),
                        project_id: project.id.clone(),
                        pinned: !project.pinned,
                    },
                    cx,
                );
            },
        ));
        for (up, label, glyph) in [
            (true, "Move up", "arrow-up"),
            (false, "Move down", "arrow-down"),
        ] {
            let Some(other) =
                neighbor(&self.services.model.read(cx).snapshot.projects, item, up).cloned()
            else {
                menu = menu.child(
                    self.project_action(glyph, label, glyph, within_row(p), cx, |_, _, _| {})
                        .tab_stop(false)
                        .opacity(0.5),
                );
                continue;
            };
            let project = item.clone();
            menu =
                menu.child(
                    self.project_action(glyph, label, glyph, p, cx, move |this, _, cx| {
                        if neighbor(
                            &this.services.model.read(cx).snapshot.projects,
                            &project,
                            up,
                        ) != Some(&other)
                        {
                            this.services
                                .notices
                                .show("Project order changed. Please choose again.".into(), cx);
                            cx.emit(SidebarEvent::Dismiss);
                            return;
                        }
                        this.apply_project(
                            &project,
                            Command::MoveProject {
                                command_id: id(),
                                project_id: project.id.clone(),
                                position: other.position,
                            },
                            cx,
                        );
                    }),
                );
        }
        let project = item.clone();
        menu.child(self.sort_sessions(project_id, p, cx))
            .child(separator(p))
            .child(
                self.project_action(
                    "remove-project",
                    "Remove…",
                    "trash",
                    p,
                    cx,
                    move |this, _, cx| {
                        if this.project_current(&project, cx) {
                            this.sidebar_state.edit = Some(Edit::Remove {
                                project: project.clone(),
                            });
                            cx.notify();
                        }
                    },
                )
                .text_color(p.danger),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Project, neighbor};
    #[test]
    fn moving_projects_stays_in_their_pin_group_and_uses_the_saved_position() {
        let projects = (0..4)
            .map(|i| Project {
                id: i.to_string(),
                name: i.to_string(),
                position: i,
                root: String::new(),
                pinned: i % 2 == 1,
            })
            .collect::<Vec<_>>();
        assert_eq!(neighbor(&projects, &projects[0], false), Some(&projects[2]));
        assert_eq!(neighbor(&projects, &projects[3], true), Some(&projects[1]));
        assert_eq!(neighbor(&projects, &projects[1], true), None);
        assert_eq!(neighbor(&projects, &projects[2], false), None);
    }
}
