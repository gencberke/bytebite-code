//! Public sidePanels setting shared with the desktop app. Only ordered tab
//! identities and link positions cross this boundary, never a live Screen.
use super::*;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const SETTING: &str = "sidePanels";
const SIDE: &str = "side-chat";

fn fingerprint(workspace: &str) -> String {
    format!("{:x}", Sha256::digest(workspace.as_bytes()))
}
fn number(value: &Value) -> Option<u32> {
    value.as_u64()?.try_into().ok().filter(|n| *n > 0)
}
fn safe(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 4096
        && !transient(path)
        && !path.contains('\\')
        && !path.contains(':')
        && !path.chars().any(char::is_control)
        && path.split('/').all(|p| !matches!(p, "" | "." | ".."))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    kind: &'static str,
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    column: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_line: Option<u32>,
}

impl Entry {
    fn tool(kind: &'static str) -> Self {
        Self {
            kind,
            id: kind.into(),
            path: None,
            line: None,
            column: None,
            end_line: None,
        }
    }
    fn file(
        path: &str,
        line: Option<u32>,
        column: Option<u32>,
        end_line: Option<u32>,
    ) -> Option<Self> {
        if !safe(path) {
            return None;
        }
        let line = line.filter(|n| *n > 0);
        Some(Self {
            kind: "file",
            id: format!("file:{path}"),
            path: Some(path.into()),
            line,
            column: column.filter(|n| *n > 0 && line.is_some()),
            end_line: end_line.filter(|n| line.is_some_and(|start| *n >= start)),
        })
    }
    fn parse(v: &Value) -> Option<Self> {
        match v["kind"].as_str()? {
            "new" => Some(Self::tool("new")),
            "changes" => Some(Self::tool("changes")),
            "files" => Some(Self::tool("files")),
            "subagents" => Some(Self::tool("subagents")),
            SIDE => Some(Self::tool(SIDE)),
            "file" if v["transient"] != true => Self::file(
                v["path"].as_str()?,
                number(&v["line"]),
                number(&v["column"]),
                number(&v["endLine"]),
            ),
            _ => None,
        }
    }
    fn key(&self) -> Option<Key> {
        match self.kind {
            SIDE => Some(Key::SideChat),
            "new" => Some(NEW),
            "files" => Some(Key::Tool(Tab::Files)),
            "changes" => Some(Key::Tool(Tab::Changes)),
            "subagents" => Some(Key::Tool(Tab::Session)),
            "file" => Some(Key::file(self.path.as_deref()?)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPanel {
    pub open: bool,
    tabs: Vec<Entry>,
    active_tab_id: String,
    // The beta decoder ignores additional fields. No absolute directory is saved.
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace_hash: Option<String>,
}

impl SavedPanel {
    fn normalized(
        open: bool,
        items: impl IntoIterator<Item = Entry>,
        active: &str,
        workspace_hash: Option<String>,
    ) -> Self {
        let mut tabs: Vec<Entry> = Vec::new();
        let mut files = 0;
        for entry in items {
            if tabs.iter().any(|t| t.id == entry.id) {
                continue;
            }
            if entry.kind == "file" {
                if files >= MAX_FILES {
                    continue;
                }
                files += 1;
            }
            tabs.push(entry);
        }
        if tabs.len() > 1 && active != "new" {
            tabs.retain(|t| t.kind != "new");
        }
        if tabs.is_empty() {
            tabs.push(Entry::tool("new"));
        }
        let active_tab_id = tabs
            .iter()
            .find(|t| t.id == active)
            .unwrap_or(&tabs[0])
            .id
            .clone();
        Self {
            open,
            tabs,
            active_tab_id,
            workspace_hash,
        }
    }
    fn parse(v: &Value) -> Option<Self> {
        let open = v["open"].as_bool()?;
        let hash = v.get("workspaceHash").map(|v| {
            v.as_str()
                .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
                .unwrap_or_default()
                .to_owned()
        });
        let active = v["activeTabId"].as_str().unwrap_or_default();
        Some(if let Some(tabs) = v["tabs"].as_array() {
            Self::normalized(open, tabs.iter().filter_map(Entry::parse), active, hash)
        } else {
            Self::normalized(
                open,
                [Entry::tool(if v["tool"] == "changes" {
                    "changes"
                } else {
                    "new"
                })],
                active,
                hash,
            )
        })
    }
    fn bind(&mut self, workspace: &str) -> bool {
        let hash = fingerprint(workspace);
        let changed = self.workspace_hash.as_ref().is_some_and(|h| h != &hash);
        if changed {
            self.tabs.retain(|t| t.kind != "file");
            if self.tabs.is_empty() {
                self.tabs.push(Entry::tool("new"));
            }
            if !self.tabs.iter().any(|t| t.id == self.active_tab_id) {
                self.active_tab_id = self.tabs[0].id.clone();
            }
        }
        self.workspace_hash = Some(hash);
        changed
    }
    pub fn side(&self) -> bool {
        self.active_tab_id == SIDE
    }
    fn has_side(&self) -> bool {
        self.tabs.iter().any(|entry| entry.kind == SIDE)
    }
    fn close_side(&mut self) -> bool {
        let Some(index) = self.tabs.iter().position(|t| t.kind == SIDE) else {
            return false;
        };
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.tabs.push(Entry::tool("new"));
        }
        if self.side() {
            self.active_tab_id = self.tabs[index.min(self.tabs.len() - 1)].id.clone();
        }
        true
    }
    fn show_side(&mut self) {
        if self.active_tab_id == "new" {
            if let Some(i) = self.tabs.iter().position(|t| t.kind == "new") {
                self.tabs.remove(i);
                if !self.tabs.iter().any(|t| t.kind == SIDE) {
                    self.tabs.insert(i, Entry::tool(SIDE));
                }
            }
        }
        if !self.tabs.iter().any(|t| t.kind == SIDE) {
            self.tabs.push(Entry::tool(SIDE));
        }
        self.active_tab_id = SIDE.into();
    }
    fn deck(&self) -> Deck {
        let mut deck = Deck::default();
        deck.order.clear();
        for entry in &self.tabs {
            let Some(key) = entry.key() else { continue };
            if let Some(line) = entry.line
                && let Key::File(path) = &key
            {
                deck.links.insert(
                    key.clone(),
                    FileLink {
                        line,
                        column: entry.column,
                        end_line: entry.end_line,
                    },
                );
                let mut screen = Screen::new(Location::File {
                    path: path.clone(),
                    line: Some(line),
                    column: entry.column,
                    end_line: entry.end_line,
                });
                screen.reveal = true;
                screen.table_source = true;
                deck.positions.insert(
                    key.clone(),
                    Position {
                        screen,
                        back: Vec::new(),
                    },
                );
            }
            deck.order.push(key);
        }
        if deck.order.is_empty() {
            deck.order.push(NEW);
        }
        deck.current = self
            .tabs
            .iter()
            .find(|t| t.id == self.active_tab_id)
            .and_then(Entry::key)
            .unwrap_or_else(|| deck.order[0].clone());
        deck
    }

    fn from_deck(deck: &Deck, workspace: &str) -> Self {
        let mut active = String::new();
        let mut tabs = Vec::new();
        for key in &deck.order {
            let entry = match key {
                Key::SideChat => Entry::tool(SIDE),
                Key::Tool(Tab::New) => Entry::tool("new"),
                Key::Tool(Tab::Files) => Entry::tool("files"),
                Key::Tool(Tab::Changes) => Entry::tool("changes"),
                Key::Tool(Tab::Session) => Entry::tool("subagents"),
                Key::File(path) => {
                    let link = deck.links.get(key);
                    let Some(file) = Entry::file(
                        path,
                        link.map(|p| p.line),
                        link.and_then(|p| p.column),
                        link.and_then(|p| p.end_line),
                    ) else {
                        continue;
                    };
                    file
                }
            };
            if key == &deck.current {
                active = entry.id.clone();
            }
            tabs.push(entry);
        }
        if active.is_empty() && tabs.first().is_some_and(|t| t.kind == SIDE) {
            // A transient file must not activate a conversation on restore.
            if let Some(entry) = tabs.iter().find(|t| t.kind != SIDE) {
                active = entry.id.clone();
            } else {
                tabs.push(Entry::tool("new"));
                active = "new".into();
            }
        }
        Self::normalized(true, tabs, &active, Some(fingerprint(workspace)))
    }
}

impl Inspector {
    pub(in crate::inspector) fn panel_changed(&self, cx: &mut Context<Self>) {
        let Some(s) = self
            .session
            .as_ref()
            .filter(|s| self.visible && !s.archived)
        else {
            return;
        };
        cx.emit(InspectorEvent::PanelChanged {
            id: s.id.clone(),
            workspace: s.workspace.clone(),
            panel: SavedPanel::from_deck(&self.tabs.deck, &s.workspace),
        });
    }

    // Desktop commits side chat opens and closes after its own checks. Apply
    // those changes without replacing the other tabs or their reading anchors.
    pub(in crate::inspector) fn sync_side(
        &mut self,
        saved: Option<&SavedPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(saved) = saved else { return false };
        let deck = &self.tabs.deck;
        let has_side = deck.order.contains(&Key::SideChat);
        let selected = self.side_selected();
        if saved.has_side() == has_side && selected == saved.side() {
            return false;
        }
        if !saved.has_side() && !selected {
            self.tabs.deck.close(&Key::SideChat);
            self.reveal_tab();
            cx.notify();
            return false;
        }
        self.park(cx);
        let deck = &mut self.tabs.deck;
        if !saved.has_side() {
            deck.close(&Key::SideChat);
        } else if saved.side() {
            deck.show(Key::SideChat);
        } else {
            if !has_side {
                let index = saved.tabs.iter().position(|t| t.kind == SIDE).unwrap();
                deck.order
                    .insert(index.min(deck.order.len()), Key::SideChat);
            }
            if let Some(key) = saved
                .tabs
                .iter()
                .find(|t| t.id == saved.active_tab_id)
                .and_then(Entry::key)
            {
                deck.show(key);
            }
        }
        self.resume_panel(window, cx);
        true
    }

    pub(in crate::inspector) fn restore_saved(
        &mut self,
        saved: Option<&SavedPanel>,
        session: &SessionSummary,
    ) {
        let Some(saved) = saved else {
            return;
        };
        if saved.workspace_hash.as_deref() != Some(fingerprint(&session.workspace).as_str()) {
            return;
        }
        let restored = saved.deck();
        let deck = &mut self.tabs.deck;
        let same = deck
            .order
            .iter()
            .filter(|k| !k.temporary() && (**k != NEW || deck.current == NEW))
            .eq(restored.order.iter());
        if same
            && deck.links == restored.links
            && (deck.current == restored.current || deck.current.temporary())
        {
            return;
        }
        *deck = restored;
    }
}

use crate::connection::Model;
use bytebite_code_contracts::{Command, Setting};
use std::collections::{BTreeMap, HashSet};

#[derive(Default)]
pub struct PanelStore {
    panels: BTreeMap<String, SavedPanel>,
    gone: HashSet<String>,
    sequence: u32,
    pending: Option<String>,
    changed: bool,
    pub connection: u64,
    pub archived: HashSet<String>,
}

impl PanelStore {
    pub fn connect(&mut self, model: &Model) {
        self.connection += 1;
        self.archived.clear();
        self.sequence = model.settings.sequence;
        if self.pending.is_none() && !self.changed {
            self.load(model);
        }
    }

    fn load(&mut self, model: &Model) {
        let mut panels = BTreeMap::new();
        if let Some(data) = model.setting(SETTING).and_then(Value::as_object) {
            for (id, value) in data {
                if id.is_empty() || id.len() > 512 || self.gone.contains(id) {
                    continue;
                }
                if let Some(mut panel) = SavedPanel::parse(value) {
                    if let Some(session) = model.session(id) {
                        if session.side_chat_parent_id.is_some() || session.remote_fork.is_some() {
                            continue;
                        }
                        self.changed |= panel.bind(&session.workspace);
                    }
                    panels.insert(id.clone(), panel);
                }
            }
        }
        self.panels = panels;
    }

    pub fn setting(&mut self, model: &Model) -> bool {
        if model.settings.sequence <= self.sequence {
            return false;
        }
        self.sequence = model.settings.sequence;
        if self.pending.is_some() || self.changed {
            return false;
        }
        let before = std::mem::take(&mut self.panels);
        self.load(model);
        self.panels != before
    }

    pub fn unknown(&self, model: &Model) -> Vec<String> {
        self.panels
            .keys()
            .filter(|id| model.session(id).is_none() && !self.archived.contains(*id))
            .cloned()
            .collect()
    }
    pub fn remove(&mut self, id: &str) {
        self.gone.insert(id.to_owned());
        self.changed |= self.panels.remove(id).is_some();
    }
    pub fn bind(&mut self, id: &str, workspace: &str) {
        if let Some(panel) = self.panels.get_mut(id) {
            self.changed |= panel.bind(workspace);
        }
    }
    pub fn get(&self, id: &str) -> Option<&SavedPanel> {
        self.panels.get(id)
    }
    pub fn update(&mut self, id: &str, panel: SavedPanel) {
        if self.gone.contains(id) {
            return;
        }
        if let Some(old) = self.panels.get(id) {
            // Only Desktop can add or discard the side conversation. Ignore
            // an inspector snapshot queued before that transition.
            if old.has_side() != panel.has_side() {
                return;
            }
            if old == &panel {
                return;
            }
        }
        self.panels.insert(id.to_owned(), panel);
        self.changed = true;
    }
    pub fn close_side(&mut self, id: &str) {
        if let Some(panel) = self.panels.get_mut(id) {
            self.changed |= panel.close_side();
        }
    }
    pub fn visibility(&mut self, id: &str, workspace: &str, open: bool, side: bool) {
        if self.gone.contains(id) {
            return;
        }
        let panel = self.panels.entry(id.into()).or_insert_with(|| {
            SavedPanel::normalized(false, [], "new", Some(fingerprint(workspace)))
        });
        if panel.open == open && (!open || panel.side() == side) {
            return;
        }
        panel.open = open;
        if side {
            panel.show_side();
        } else if open && panel.side() {
            if let Some(entry) = panel.tabs.iter().find(|t| t.kind != SIDE) {
                panel.active_tab_id = entry.id.clone();
            } else {
                panel.active_tab_id = "new".into();
                panel.tabs.push(Entry::tool("new"));
            }
        }
        self.changed = true;
    }
    pub fn saving(&self) -> bool {
        self.pending.is_some()
    }
    pub fn start(&mut self) -> Option<Command> {
        if self.pending.is_some() || !self.changed {
            return None;
        }
        let value = serde_json::to_value(&self.panels).ok()?;
        let command_id = uuid::Uuid::new_v4().to_string();
        self.pending = Some(command_id.clone());
        self.changed = false;
        Some(Command::SaveSetting {
            command_id,
            setting: Setting {
                key: SETTING.into(),
                value,
            },
        })
    }
    pub fn finish(&mut self, token: &str, through: Option<u32>) -> bool {
        if self.pending.as_deref() != Some(token) {
            return false;
        }
        self.pending = None;
        // The next write is a snapshot of all changes that arrived during
        // this save. Never replay a failed write in a tight loop.
        let newer = self.changed;
        if let Some(seq) = through {
            self.sequence = self.sequence.max(seq);
        } else {
            self.changed = true;
        }
        newer
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn legacy_changes_and_new_tab_restore_without_exposing_unknown_tools() {
        let changes = SavedPanel::parse(&json!({"open":true,"tool":"changes"})).unwrap();
        assert!(changes.open);
        assert_eq!(changes.deck().order, [Key::Tool(Tab::Changes)]);
        let unknown = SavedPanel::parse(&json!({"open":false,"tool":"console"})).unwrap();
        assert!(!unknown.open);
        assert_eq!(unknown.deck().current, NEW);
        let page = SavedPanel::parse(
            &json!({"open":true,"tabs":[{"kind":"new"},{"kind":"files"}],"activeTabId":"new"}),
        )
        .unwrap();
        assert_eq!(page.deck().order, [NEW, Key::Tool(Tab::Files)]);
    }

    #[test]
    fn restore_whitelists_local_paths_positions_and_fields() {
        let mut tabs = vec![
            json!({"kind":"new"}),
            json!({"kind":"file","path":"src/main.rs","line":14,"endLine":18,"column":3,"text":"private"}),
            json!({"kind":"file","path":"src/main.rs","line":2}),
            json!({"kind":"file","path":"temp","transient":true}),
            json!({"kind":"subagents","childId":"private"}),
        ];
        for path in [
            "../a",
            "src/../a",
            "C:/a",
            "D:relative",
            r"folder\..\x",
            "/private",
            "//share",
            "https://host/file",
            "a\0b",
            "./stale",
            "folder//name",
        ] {
            tabs.push(json!({"kind":"file","path":path}));
        }
        let panel = SavedPanel::parse(
            &json!({"open":false,"activeTabId":"file:src/main.rs","tabs":tabs,"query":"private"}),
        )
        .unwrap();
        let deck = panel.deck();
        assert_eq!(
            deck.order,
            [Key::file("src/main.rs"), Key::Tool(Tab::Session)]
        );
        assert!(matches!(
            deck.positions[&deck.current].screen.location,
            Location::File {
                line: Some(14),
                column: Some(3),
                end_line: Some(18),
                ..
            }
        ));
        let restored = SavedPanel::from_deck(&deck, "/root");
        assert_eq!(restored.tabs[0].end_line, Some(18));
        let written = serde_json::to_value(&panel).unwrap();
        assert_eq!(
            written,
            json!({"open":false,"activeTabId":"file:src/main.rs","tabs":[
                {"kind":"file","id":"file:src/main.rs","path":"src/main.rs","line":14,"endLine":18,"column":3},
                {"kind":"subagents","id":"subagents"}
            ]})
        );
    }

    #[test]
    fn workspace_rebinding_keeps_tools_and_discards_file_identifiers() {
        let mut panel=SavedPanel::parse(&json!({"open":true,"tabs":[{"kind":"file","path":"relative.txt"},{"kind":"files"}],"activeTabId":"file:relative.txt"})).unwrap();
        panel.bind("/old");
        let mut restored = SavedPanel::parse(&serde_json::to_value(&panel).unwrap()).unwrap();
        assert!(!restored.bind("/old"));
        assert_eq!(restored.deck().current, Key::file("relative.txt"));
        assert!(restored.bind("/new"));
        assert_eq!(restored.deck().order, [Key::Tool(Tab::Files)]);
        assert_eq!(restored.deck().current, Key::Tool(Tab::Files));
    }

    #[test]
    fn saves_serialize_and_the_last_visibility_wins_even_when_a_tab_is_deleted() {
        let mut state = PanelStore::default();
        state.visibility("a", "/one", true, false);
        let first = state.start().unwrap();
        state.visibility("b", "/two", true, false);
        state.visibility("a", "/one", false, false);
        state.remove("b");
        assert!(state.start().is_none());
        assert!(!state.finish("old", Some(13)));
        assert!(state.finish(first.id(), Some(20)));
        let Command::SaveSetting {
            command_id,
            setting,
        } = state.start().unwrap()
        else {
            panic!()
        };
        assert_eq!(setting.key, "sidePanels");
        assert_eq!(setting.value["a"]["open"], false);
        assert!(setting.value.get("b").is_none());
        assert!(!state.finish(first.id(), Some(21)));
        assert!(state.saving());
        assert!(!state.finish(&command_id, Some(23)));
        assert!(state.start().is_none());
    }

    #[test]
    fn side_tab_survives_file_selection_and_reordering_without_duplicating() {
        let mut store = PanelStore::default();
        store.visibility("s", "/root", true, true);
        let mut deck = store.get("s").unwrap().deck();
        assert_eq!(deck.current, Key::SideChat);
        assert!(deck.current.location().is_none());
        deck.show(Key::Tool(Tab::Files));
        deck.reorder(0, 1);
        store.update("s", SavedPanel::from_deck(&deck, "/root"));
        let saved = store.get("s").unwrap();
        assert_eq!(saved.deck().order, [Key::Tool(Tab::Files), Key::SideChat]);
        assert!(!saved.side());
        store.visibility("s", "/root", true, true);
        assert_eq!(store.get("s").unwrap().deck().order, deck.order);
    }

    #[test]
    fn closing_selected_side_preserves_visibility_and_chooses_a_neighbour_or_new() {
        for open in [true, false] {
            for (tabs, expected) in [
                (vec!["files", SIDE, "changes"], Key::Tool(Tab::Changes)),
                (vec!["files", SIDE], Key::Tool(Tab::Files)),
                (vec![SIDE], NEW),
            ] {
                let mut store = PanelStore::default();
                let panel =
                    SavedPanel::normalized(open, tabs.into_iter().map(Entry::tool), SIDE, None);
                store.update("s", panel.clone());
                store.update("other", panel.clone());
                let pending = store.start().unwrap();
                store.close_side("s");
                store.update("s", panel.clone());
                assert!(store.finish(pending.id(), Some(10)));
                let Command::SaveSetting { setting, .. } = store.start().unwrap() else {
                    panic!()
                };
                let saved = SavedPanel::parse(&setting.value["s"]).unwrap();
                assert_eq!(saved.open, open);
                assert_eq!(saved.deck().current, expected);
                assert!(!saved.has_side());
                assert_eq!(store.get("other"), Some(&panel));
            }
        }
    }

    #[test]
    fn closing_background_side_preserves_file_selection_and_range() {
        let mut store = PanelStore::default();
        let panel = SavedPanel::parse(&json!({
            "open":false, "activeTabId":"file:a", "tabs":[
                {"kind":"side-chat"}, {"kind":"file","path":"a","line":4,"endLine":9}
            ]
        }))
        .unwrap();
        store.update("s", panel);
        store.close_side("s");
        let saved = store.get("s").unwrap();
        assert!(!saved.open);
        assert_eq!(saved.deck().current, Key::file("a"));
        assert_eq!(saved.tabs[0].end_line, Some(9));
        assert!(!saved.has_side());
    }

    #[test]
    fn side_chat_keeps_file_order_and_no_failed_save_retries_itself() {
        let mut store = PanelStore::default();
        let panel=SavedPanel::parse(&json!({"open":true,"tabs":[{"kind":"files"},{"kind":"file","path":"a"},{"kind":"new"}],"activeTabId":"new"})).unwrap();
        store.update("s", panel);
        store.visibility("s", "/root", true, true);
        let first = store.start().unwrap();
        assert!(!store.finish(first.id(), None));
        assert!(!store.saving());
        store.visibility("s", "/root", false, false);
        let Command::SaveSetting { setting, .. } = store.start().unwrap() else {
            panic!()
        };
        let saved = SavedPanel::parse(&setting.value["s"]).unwrap();
        assert_eq!(
            saved.deck().order,
            [Key::Tool(Tab::Files), Key::file("a"), Key::SideChat]
        );
        assert!(!saved.open);
        assert!(saved.side());
    }
}
