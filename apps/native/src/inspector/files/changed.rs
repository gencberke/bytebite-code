//! Files narrowed to what is not committed, folder by folder. Only the rows in
//! sight are built.
use crate::{
    inspector::{
        Inspector,
        changes::{ChangedFile, Listing, Staged, change_counts},
        names,
        tabs::strip::{control, glyph},
        viewer::{message, pending, scroll_area},
    },
    theme::Palette,
    tooltip::Tooltip,
};
use bytebite_code_contracts::WorkspaceChangeKind as Kind;
use gpui::{
    AnyElement, Context, Div, FontWeight, KeyDownEvent, ListAlignment, ListOffset, ListState, Role,
    Stateful, Window, accesskit::Toggled, div, prelude::*, px,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    /// The folder of the file with this index.
    Folder(usize),
    File(usize),
    Total,
}

fn items(listing: &Listing) -> Vec<Item> {
    let mut items = Vec::with_capacity(listing.files.len() * 2 + 1);
    let mut last = None;
    for (at, file) in listing.files.iter().enumerate() {
        let folder = names::split_path(&file.path).0;
        if last != Some(folder) {
            items.push(Item::Folder(at));
            last = Some(folder);
        }
        items.push(Item::File(at));
    }
    items.push(Item::Total);
    items
}

/// The list on screen and the row that the keys are on.
pub(in crate::inspector) struct ChangedList {
    items: Vec<Item>,
    list: ListState,
    focused: Option<String>,
}

impl Default for ChangedList {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(80.)),
            focused: None,
        }
    }
}

impl ChangedList {
    /// A new read keeps the place and the focused file.
    pub fn show(&mut self, listing: &Listing) {
        let items = items(listing);
        if items == self.items {
            return;
        }
        let top = self.list.logical_scroll_top();
        // With a height for every row the keys can reach those not drawn yet.
        self.list.reset_with_uniform_height(items.len(), px(28.));
        self.list.scroll_to(ListOffset {
            item_ix: top.item_ix.min(items.len() - 1),
            ..top
        });
        self.items = items;
    }

    #[cfg(all(test, target_os = "macos"))]
    pub fn focused_in_sight(&self) -> bool {
        // The last row is the total, right below the last file.
        let row = self.list.bounds_for_item(self.items.len() - 2);
        let view = self.list.viewport_bounds();
        row.is_some_and(|row| row.top() >= view.top() && row.bottom() <= view.bottom())
    }

    fn row(&self, file: usize) -> Option<usize> {
        self.items.iter().position(|item| *item == Item::File(file))
    }
}

/// "Modified, partly staged" and what else the row has no room for.
fn about(file: &ChangedFile) -> String {
    let staged = match file.staged {
        Staged::No => "",
        Staged::Partly => ", partly staged",
        Staged::Yes => ", staged",
    };
    let reason = file.reason.as_ref().map_or("", |(_, reason)| reason);
    let more = if reason.is_empty() { "" } else { "\n" };
    format!("{}\n{}{staged}{more}{reason}", file.path, file.word())
}

impl Inspector {
    /// Narrows the tree to what is not committed. A folder without Git has none.
    pub(super) fn changed_button(&self, p: Palette, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let on = self.tabs.only_changed();
        let listing = self.listing().filter(|listing| listing.missing.is_none());
        if listing.is_none() && !on {
            return None;
        }
        let count = listing.map(|listing| {
            let more = if listing.truncated { "+" } else { "" };
            format!("{}{more}", listing.files.len())
        });
        let label = match &count {
            Some(count) => format!("Changed, {count} files not committed"),
            None => "Changed".to_owned(),
        };
        let tip = if on {
            "Show all files"
        } else {
            "Show only files that are not committed"
        };
        let button = control("only-changed", label, p, cx, move |_, this, w, cx| {
            this.narrow_files(!on, w, cx);
        })
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .h(px(28.))
        .px(px(10.))
        .gap(px(6.))
        .text_size(px(p.ui_size))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if on { p.foreground } else { p.muted })
        .when(on, |button| button.bg(p.hover))
        .active(move |button| button.bg(p.pressed))
        .child(glyph(
            "compare",
            16.,
            if on { p.foreground } else { p.muted },
        ))
        .child("Changed")
        .children(count.map(|count| {
            div()
                .text_size(px((p.ui_size - 2.).max(10.)))
                .font_weight(FontWeight::NORMAL)
                .text_color(p.muted)
                .child(count)
        }))
        .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx));
        #[cfg(feature = "driver")]
        let button = button.key_context("DriverOnlyChanged");
        Some(button)
    }

    pub(in crate::inspector) fn narrow_files(
        &mut self,
        only: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tabs.set_only_changed(only);
        self.search_changed(window, cx);
        self.panel_changed(cx);
        cx.notify();
    }

    pub(in crate::inspector) fn changed_body(&self, p: Palette, cx: &mut Context<Self>) -> Div {
        let body = div().flex().flex_col().flex_1().min_h_0().w_full();
        let Some(listing) = self.listing() else {
            return body.child(match self.changes_error.as_ref().or(self.error.as_ref()) {
                Some(error) => self.failed(error.clone(), p, cx),
                None => pending("Loading changes…", p),
            });
        };
        let note = |text: String, color| {
            div()
                .flex_none()
                .px(px(12.))
                .py(px(8.))
                .text_size(px((p.ui_size - 2.).max(10.)))
                .line_height(px(16.))
                .text_color(color)
                .child(text)
        };
        // A failed read says so above whatever the one before it found.
        let failed = (self.changes_error.as_ref()).map(|error| note(error.clone(), p.danger));
        let body = body.children(failed);
        if let Some((_, reason)) = &listing.missing {
            return body.child(message(p).child(reason.clone()));
        }
        if listing.files.is_empty() {
            return body.child(message(p).child(if listing.truncated {
                "There are more changes than this list takes."
            } else {
                "Everything is committed."
            }));
        }
        let list = &self.tabs.changed.list;
        let rows = gpui::list(
            list.clone(),
            cx.processor(move |this, index: usize, _, cx| this.changed_item(index, p, cx)),
        );
        let tree = div()
            .id("changed-files")
            .role(Role::List)
            .aria_label("Files that are not committed")
            .track_focus(&self.changed_focus)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .on_key_down(cx.listener(Self::changed_key))
            .child(scroll_area(rows.size_full().px(px(4.)).pb(px(16.)), list));
        #[cfg(feature = "driver")]
        let tree = tree.key_context("DriverFileTree");
        body.when(listing.truncated, |body| {
            body.child(note(
                format!(
                    "Showing the first {}. There are more changes than this list takes.",
                    listing.files.len()
                ),
                p.muted,
            ))
        })
        .child(tree)
    }

    fn changed_item(&self, index: usize, p: Palette, cx: &Context<Self>) -> AnyElement {
        let Some((item, listing)) = self.tabs.changed.items.get(index).zip(self.listing()) else {
            return div().into_any_element();
        };
        let small = px((p.ui_size - 2.).max(10.));
        match *item {
            Item::Folder(file) => {
                let path = listing.files.get(file).map_or("", |file| &file.path);
                let folder = names::split_path(path).0.trim_end_matches('/');
                let folder = if folder.is_empty() {
                    "Workspace root"
                } else {
                    folder
                };
                div()
                    .w_full()
                    .pt(px(12.))
                    .pb(px(4.))
                    .px(px(8.))
                    .truncate()
                    .text_size(small)
                    .line_height(px(16.))
                    .text_color(p.muted)
                    .child(folder.to_owned())
                    .into_any_element()
            }
            Item::File(at) => match listing.files.get(at) {
                Some(file) => self.changed_row(at, file, p, cx).into_any_element(),
                None => div().into_any_element(),
            },
            Item::Total => div()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(8.))
                .pt(px(16.))
                .text_size(small)
                .line_height(px(16.))
                .text_color(p.muted)
                .child(format!("{} not committed", listing.label()))
                .children(
                    listing
                        .totals()
                        .map(|(added, removed)| change_counts(added, removed, p)),
                )
                .into_any_element(),
        }
    }

    fn changed_row(
        &self,
        at: usize,
        file: &ChangedFile,
        p: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let name = names::split_path(&file.path).1;
        let counts = match file.lines {
            Some((added, removed)) => format!(", {added} added, {removed} removed"),
            None => String::new(),
        };
        let tip = about(file);
        let path = file.path.clone();
        let tone = match file.change {
            Kind::Added => p.git_added(),
            Kind::Modified => p.git_modified(),
            Kind::Deleted => p.git_deleted(),
        };
        div()
            .id(("changed-file", at))
            .role(Role::Button)
            .aria_label(format!("{}{counts}", tip.replace('\n', ", ")))
            .flex()
            .items_center()
            .w_full()
            .h(px(28.))
            .gap(px(6.))
            .px(px(8.))
            .rounded(px(8.))
            .text_size(px(p.ui_size))
            .line_height(px(20.))
            .when(
                self.tabs.changed.focused.as_ref() == Some(&file.path),
                |row| row.bg(p.hover),
            )
            .child(glyph(names::file_glyph(name), 16., p.muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(p.foreground)
                    .when(file.change == Kind::Deleted, |name| name.line_through())
                    .child(names::file_name(name)),
            )
            .children(
                file.lines
                    .map(|(added, removed)| change_counts(added.into(), removed.into(), p)),
            )
            .children(file.reason.as_ref().map(|(word, _)| {
                div()
                    .flex_none()
                    .text_size(px((p.ui_size - 2.).max(10.)))
                    .text_color(p.muted)
                    .child(*word)
            }))
            .child(
                div()
                    .flex_none()
                    .w(px(16.))
                    .text_center()
                    .font_family(crate::scene::mono_font_family(cx))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tone)
                    .child(file.letter()),
            )
            .cursor_default()
            .hover(move |row| row.bg(p.hover))
            .active(move |row| row.bg(p.pressed))
            .on_click(cx.listener(move |this, _, window, cx| {
                // A read can move the row that was pressed.
                let now = this.listing().and_then(|listing| listing.place(&path));
                if let Some(at) = now {
                    this.tabs.changed.focused = Some(path.clone());
                    this.open_changed(at, window, cx);
                }
            }))
            .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
    }

    fn changed_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mods = event.keystroke.modifiers;
        if mods.modified() {
            return;
        }
        let Some(listing) = self.listing().filter(|listing| !listing.files.is_empty()) else {
            return;
        };
        let last = listing.files.len() - 1;
        let focused = &self.tabs.changed.focused;
        let now = focused.as_ref().and_then(|path| listing.place(path));
        let next = match event.keystroke.key.as_str() {
            "up" => now.map_or(0, |at| at.saturating_sub(1)),
            "down" => now.map_or(0, |at| (at + 1).min(last)),
            "home" => 0,
            "end" => last,
            "enter" | "space" => {
                window.prevent_default();
                cx.stop_propagation();
                if let Some(at) = now.filter(|_| !event.is_held) {
                    self.open_changed(at, window, cx);
                    self.focus_current_tab(window, cx);
                }
                return;
            }
            "/" => {
                window.prevent_default();
                cx.stop_propagation();
                self.focus_file_search(window, cx);
                return;
            }
            _ => return,
        };
        window.prevent_default();
        cx.stop_propagation();
        let path = listing.files[next].path.clone();
        let changed = &mut self.tabs.changed;
        changed.focused = Some(path);
        if let Some(row) = changed.row(next) {
            // The first file shows with its folder, the last with the total.
            match next {
                0 => changed.list.scroll_to_reveal_item(0),
                _ if next == last => changed.list.scroll_to_end(),
                _ => changed.list.scroll_to_reveal_item(row),
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{
        WorkspaceChangeLayer as Layer, WorkspaceFileChange, WorkspacePatchAvailability,
    };

    #[test]
    fn each_folder_is_named_once_above_its_files() {
        let file = |path: &str| WorkspaceFileChange {
            path: path.into(),
            change: Kind::Modified,
            layer: Layer::Unstaged,
            additions: 1,
            deletions: 0,
            availability: WorkspacePatchAvailability::Ready,
            patch: None,
            message: None,
        };
        let files = ["a/x", "b", "a/y"].map(file).to_vec();
        let listing = Listing::new(files, Default::default(), false);
        assert_eq!(
            items(&listing),
            [
                Item::Folder(0),
                Item::File(0),
                Item::File(1),
                Item::Folder(2),
                Item::File(2),
                Item::Total
            ]
        );
    }
}
