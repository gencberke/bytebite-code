//! The parked Files tab keeps its query, never its workspace snapshot.
use crate::tooltip::Tooltip;
use crate::{
    commands::Files,
    inspector::{
        Inspector, Location, names,
        tabs::strip::{control, glyph},
        viewer,
    },
    theme::Palette,
};
use gpui::{Context, Div, Entity, KeyDownEvent, ScrollHandle, Task, Window, div, prelude::*, px};
use gpui_component::input::{Input, InputEvent, InputState};
use std::sync::Arc;

pub(in crate::inspector) struct Search {
    input: Entity<InputState>,
    revision: u64,
    task: Option<Task<()>>,
    files: Option<Arc<Files>>,
    results: Results,
    scroll: ScrollHandle,
}

#[derive(Default)]
struct Results {
    paths: Vec<String>,
    selected: Option<String>,
    failed: bool,
}

impl Results {
    fn selected_index(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        self.paths.iter().position(|path| path == selected)
    }

    // Enter defaults to the first result only when the user has not
    // selected a path. A deleted selection must not open its replacement.
    fn enter_index(&self) -> Option<usize> {
        if self.selected.is_some() {
            self.selected_index()
        } else {
            (!self.paths.is_empty()).then_some(0)
        }
    }

    // Return false to coalesce an obsolete success or failure into one
    // read for the latest query. Never publish under a different filter.
    fn finish(&mut self, query: &str, current: &str, paths: Option<Vec<String>>) -> bool {
        if query != current.trim().replace('\\', "/") {
            return false;
        }
        // A read failure does not revoke the user's choice of a path.
        self.failed = paths.is_none();
        self.paths = paths.unwrap_or_default();
        true
    }
}

impl Inspector {
    #[cfg(feature = "driver")]
    pub(in crate::inspector) fn driver_file_match(&self) -> Option<&str> {
        let search = self.file_search.as_ref()?;
        if search.task.is_some() {
            return None;
        }
        search
            .results
            .paths
            .get(search.results.enter_index()?)
            .map(String::as_str)
    }

    pub(in crate::inspector) fn refresh_file_search(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.file_search.is_none() {
            let input = cx.new(|cx| {
                InputState::new(w, cx)
                    .placeholder("Find a file")
                    .default_value(self.screen.file_query.clone())
            });
            cx.subscribe_in(&input, w, |this, input, event: &InputEvent, w, cx| {
                if this.file_search.as_ref().is_none_or(|s| &s.input != input) {
                    return;
                }
                match event {
                    InputEvent::Change => {
                        // Enter may also emit Change without editing the filter.
                        // Keep a removed selection blocked until the user chooses again.
                        let query = input.read(cx).value();
                        if this.screen.file_query != query.as_str() {
                            this.screen.file_query = query.to_string();
                            this.find_files(false, w, cx);
                        }
                    }
                    InputEvent::PressEnter { shift: false, .. }
                        if !input.read(cx).is_composing() =>
                    {
                        if let Some(index) = this
                            .file_search
                            .as_ref()
                            .and_then(|s| s.results.enter_index())
                        {
                            this.open_match(index, w, cx);
                        }
                    }
                    _ => {}
                }
            })
            .detach();
            self.file_search = Some(Search {
                input,
                revision: 0,
                task: None,
                files: None,
                results: Results::default(),
                scroll: ScrollHandle::new(),
            });
        }
        self.find_files(true, w, cx);
    }

    fn find_files(&mut self, refresh: bool, w: &mut Window, cx: &mut Context<Self>) {
        let (Some(search), Some(session)) = (&mut self.file_search, &self.session) else {
            return;
        };
        let query = self.screen.file_query.trim().replace('\\', "/");
        if !refresh || query.is_empty() {
            // A failed workspace scan stays failed until Retry, refresh or
            // clearing the filter. Typing must not rescan on each keystroke.
            search.results.paths.clear();
            search.results.selected = None;
            search.scroll = ScrollHandle::new();
        }
        cx.notify();
        if self.tabs.only_changed() && !query.is_empty() {
            // The list is at hand, and it has the deleted files that no folder has.
            let needle = query.to_lowercase();
            let paths = (self
                .tabs
                .listing()
                .iter()
                .flat_map(|listing| &listing.files))
            .map(|file| &file.path)
            .filter(|path| path.to_lowercase().contains(&needle))
            .cloned()
            .collect();
            search.task = None;
            search.revision += 1;
            search.results.finish(&query, &query, Some(paths));
            return;
        }
        if refresh || query.is_empty() {
            search.task = None;
            search.files = None;
            search.results.failed = false;
            search.revision += 1;
        }
        if query.is_empty() || search.results.failed || search.task.is_some() {
            return;
        }
        // Coalesce typing during the directory read or a running filter. Only
        // the newest query can install results, and only on this input.
        let input = search.input.entity_id();
        let revision = search.revision;
        let files = search.files.clone();
        let engine = self.engine.clone();
        let id = session.id.clone();
        let workspace = session.workspace.clone();
        search.task = Some(cx.spawn_in(w, async move |this, cx| {
            let files = match files {
                Some(files) => Some(files),
                None => match engine.read_workspace_mentions(Some(id), workspace).await {
                    Some(mut index) => tokio::task::spawn_blocking(move || {
                        index.folders.clear();
                        Arc::new(Files::new(index))
                    })
                    .await
                    .ok(),
                    None => None,
                },
            };
            let paths = if let Some(index) = files.clone() {
                let needle = query.clone();
                tokio::task::spawn_blocking(move || {
                    index
                        .matching_paths(&needle)
                        .map(|(path, _)| path)
                        .collect::<Vec<_>>()
                })
                .await
                .ok()
            } else {
                None
            };
            let _ = this.update_in(cx, |view, w, cx| {
                let Some(search) = &mut view.file_search else {
                    return;
                };
                if search.input.entity_id() != input || search.revision != revision {
                    return;
                }
                search.task = None;
                search.files = files;
                if !search
                    .results
                    .finish(&query, &view.screen.file_query, paths)
                {
                    view.find_files(false, w, cx);
                    return;
                }
                cx.notify();
            });
        }));
    }

    /// The other list, or the same one after another read, for this filter.
    pub(in crate::inspector) fn search_changed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.screen.file_query.trim().is_empty() {
            self.find_files(false, w, cx);
        }
    }

    pub(super) fn focus_file_search(&self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(search) = &self.file_search {
            search.input.update(cx, |input, cx| input.focus(w, cx));
        }
    }

    fn clear_file_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(search) = &self.file_search else {
            return;
        };
        search.input.update(cx, |input, cx| {
            input.set_value("", w, cx);
            input.focus(w, cx);
        });
        self.screen.file_query.clear();
        self.find_files(false, w, cx);
    }

    fn open_match(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(search) = &self.file_search else {
            return;
        };
        if search.task.is_none()
            && search.input.read(cx).value().as_str() == self.screen.file_query
            && let Some(path) = search.results.paths.get(index)
        {
            let path = path.clone();
            let changed = self.listing().and_then(|listing| listing.place(&path));
            match changed.filter(|_| self.tabs.only_changed()) {
                Some(at) => self.open_changed(at, w, cx),
                None => self.open_file(path, w, cx),
            }
            if matches!(self.screen.location, Location::File { .. }) {
                self.focus_current_tab(w, cx);
            }
        }
    }

    fn file_search_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(search) = &mut self.file_search else {
            return;
        };
        let mods = event.keystroke.modifiers;
        if mods.alt || mods.control || mods.platform || search.input.read(cx).is_composing() {
            return;
        }
        match event.keystroke.key.as_str() {
            "escape" if !self.screen.file_query.is_empty() => self.clear_file_search(w, cx),
            key @ ("up" | "down") if search.task.is_none() && !search.results.paths.is_empty() => {
                let results = &mut search.results;
                let selected = results.selected_index();
                if key == "down" || selected.is_some() {
                    let next = if key == "up" {
                        selected.and_then(|i| i.checked_sub(1))
                    } else {
                        Some(selected.map_or(0, |i| (i + 1).min(results.paths.len() - 1)))
                    };
                    results.selected = next.map(|i| results.paths[i].clone());
                    search.scroll.scroll_to_item(next.unwrap_or(0));
                }
                cx.notify();
            }
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
    }

    /// The filter of the Files tab, or the tree's own buttons beside it.
    pub(in crate::inspector) fn file_toolbar(&self, cx: &mut Context<Self>) -> Div {
        let p = Palette::current(cx);
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .gap(px(4.))
            .px(px(8.))
            .py(px(4.));
        let Some(search) = &self.file_search else {
            return bar;
        };
        let generation = self.generation;
        let focus = search.input.clone();
        let field = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h(px(28.))
            .gap(px(6.))
            .px(px(8.))
            .rounded(px(8.))
            .bg(p.code)
            .cursor_text()
            .capture_key_down(cx.listener(Self::file_search_key))
            .on_mouse_down(gpui::MouseButton::Left, move |_, w, cx| {
                focus.update(cx, |input, cx| input.focus(w, cx))
            })
            .child(glyph("search", 14., p.muted))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&search.input)
                        .aria_label("Find a file")
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .w_full()
                        .p_0()
                        .text_size(px(p.ui_size)),
                ),
            )
            .when(!self.screen.file_query.is_empty(), |field| {
                field.child(
                    viewer::tool(
                        "clear-file-search",
                        "x",
                        "Clear file search",
                        None,
                        p,
                        cx,
                        move |this, w, cx| {
                            if generation == this.generation {
                                this.clear_file_search(w, cx);
                            }
                        },
                    )
                    .size(px(20.)),
                )
            });
        #[cfg(feature = "driver")]
        let field = field.key_context("DriverPanelSearch");
        let only = self.tabs.only_changed();
        let bar = bar.child(field).children(self.changed_button(p, cx));
        if !self.screen.file_query.trim().is_empty() {
            return bar;
        }
        // A busy refresh keeps its place and ignores another press.
        let refresh = viewer::tool(
            "refresh",
            if self.loading {
                "clock"
            } else {
                "arrow-rotate-cw"
            },
            "Refresh files",
            None,
            p,
            cx,
            move |this, w, cx| {
                if this.generation == generation && !this.loading {
                    this.reload(w, cx);
                }
            },
        )
        .size(px(28.));
        if only {
            return bar.child(refresh);
        }
        let expanded = self.screen.page.rows.iter().any(|row| row.depth > 0);
        let collapse = viewer::tool(
            "collapse-folders",
            "chevron-down-up",
            "Collapse all folders",
            None,
            p,
            cx,
            move |this, w, cx| {
                if generation != this.generation || !expanded || !this.screen.tree_interactive() {
                    return;
                }
                let refresh = this.tabs.refresh;
                this.invalidate(cx);
                this.screen.page.collapse_folders();
                if let Some(index) = this.screen.page.tree_focus {
                    this.screen
                        .scroll
                        .scroll_to_item(index, gpui::ScrollStrategy::Nearest);
                }
                if refresh {
                    this.reload(w, cx);
                }
                cx.notify();
            },
        )
        .size(px(28.))
        .when(!expanded, |collapse| {
            collapse
                .opacity(0.5)
                .tab_stop(false)
                .cursor_default()
                .hover(|collapse| collapse.bg(gpui::transparent_black()))
        });
        bar.child(refresh).child(collapse)
    }

    pub(in crate::inspector) fn file_results(&self, cx: &mut Context<Self>) -> Option<Div> {
        let search = self.file_search.as_ref()?;
        if self.screen.file_query.trim().is_empty() {
            return None;
        }
        let p = Palette::current(cx);
        let small = px((p.ui_size - 2.).max(10.));
        let generation = self.generation;
        let status = if search.results.failed {
            Some("Could not list workspace files.")
        } else if search.task.is_some() {
            Some("Finding workspace files…")
        } else if search.files.as_ref().is_some_and(|files| files.partial) {
            Some("Only part of the workspace was searched.")
        } else if search.results.paths.is_empty() {
            Some("No matching files.")
        } else if search.results.selected.is_some() && search.results.selected_index().is_none() {
            Some("The selected file is no longer listed. Choose another file.")
        } else {
            None
        };
        let mut list = div()
            .id("file-results")
            .aria_label("Matching files")
            .size_full()
            .px(px(4.))
            .overflow_y_scroll()
            .track_scroll(&search.scroll);
        for (i, path) in search.results.paths.iter().enumerate() {
            let expected = path.clone();
            let full = path.clone();
            let (folder, name) = names::split_path(path);
            let folder = folder.trim_end_matches(['/', '\\']);
            list = list.child(
                div()
                    .id(("file-result", i))
                    .aria_label(path.clone())
                    .flex()
                    .items_center()
                    .h(px(28.))
                    .gap(px(8.))
                    .px(px(8.))
                    .rounded(px(8.))
                    .text_size(px(p.ui_size))
                    .line_height(px(20.))
                    .when(search.results.selected.as_ref() == Some(path), |row| {
                        row.bg(p.hover)
                    })
                    .child(glyph(names::file_glyph(name), 16., p.muted))
                    .child(div().min_w_0().truncate().child(name.to_owned()))
                    .children((!folder.is_empty()).then(|| {
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(small)
                            .text_color(p.muted)
                            .child(folder.to_owned())
                    }))
                    .tooltip(move |w, cx| Tooltip::new(full.clone()).build(w, cx))
                    .when(search.task.is_none(), |row| {
                        row.cursor_pointer()
                            .hover(move |el| el.bg(p.hover))
                            .active(move |el| el.bg(p.pressed))
                            .on_click(cx.listener(move |this, _, w, cx| {
                                if generation == this.generation
                                    && this
                                        .file_search
                                        .as_ref()
                                        .and_then(|s| s.results.paths.get(i))
                                        == Some(&expected)
                                {
                                    this.open_match(i, w, cx);
                                }
                            }))
                    }),
            );
        }
        let retry = search.results.failed.then(|| {
            control(
                "retry-file-search",
                "Retry",
                p,
                cx,
                move |_, this, w, cx| {
                    if generation == this.generation
                        && this.file_search.as_ref().is_some_and(|s| s.results.failed)
                    {
                        this.find_files(true, w, cx);
                    }
                },
            )
            .h(px(24.))
            .px(px(8.))
            .text_color(p.foreground)
            .child("Retry")
        });
        let list = list.children(status.map(|status| {
            div()
                .flex()
                .items_center()
                .px(px(8.))
                .py(px(12.))
                .text_size(small)
                .line_height(px(16.))
                .text_color(p.muted)
                .child(status)
                .children(retry)
        }));
        Some(viewer::scroll_area(list, &search.scroll))
    }
}

#[cfg(test)]
mod tests {
    use super::Results;

    #[test]
    fn a_late_read_cannot_publish_results_or_block_the_new_filter() {
        let mut results = Results::default();
        assert!(!results.finish("old", "new", None));
        assert!(!results.failed);
        assert!(!results.finish("old", "new", Some(vec!["old.txt".into()])));
        assert!(results.paths.is_empty());
        assert!(results.finish("new", "new", Some(vec!["new.txt".into()])));
        assert_eq!(results.paths, ["new.txt"]);
    }

    #[test]
    fn enter_follows_the_selected_path_and_never_opens_its_replacement() {
        let mut results = Results {
            paths: vec!["b.rs".into(), "c.rs".into()],
            selected: Some("b.rs".into()),
            ..Default::default()
        };
        assert!(results.finish("rs", "rs", Some(vec!["a.rs".into(), "b.rs".into()])));
        assert_eq!(results.enter_index(), Some(1));
        assert!(results.finish("rs", "rs", Some(vec!["a.rs".into(), "c.rs".into()])));
        assert_eq!(results.enter_index(), None);
        assert!(results.finish("rs", "rs", None));
        assert!(results.failed && results.paths.is_empty());
        // Retrying a failed refresh must not turn a removed selection into the first match.
        assert!(results.finish("rs", "rs", Some(vec!["a.rs".into()])));
        assert_eq!(results.enter_index(), None);
    }
}
