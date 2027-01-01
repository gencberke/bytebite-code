//! Public sidePanels setting shared with the desktop app. Only ordered tab
//! identities and link positions cross this boundary, never a live Screen.
use super::LocalSettings;
use crate::connection::Model;
use bytebite_code_contracts::{Command, Setting};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};

pub const SETTING: &str = "sidePanels";
pub const SIDE: &str = "side-chat";

pub const MAX_FILES: usize = 32;

fn fingerprint(workspace: &str) -> String {
    format!("{:x}", Sha256::digest(workspace.as_bytes()))
}
fn number(value: &Value) -> Option<u32> {
    value.as_u64()?.try_into().ok().filter(|n| *n > 0)
}
// Persist only canonical relative paths. Reject both platform separators
// at the root, drive prefixes, URLs, control characters and traversal.
fn safe(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 4096
        && !path.contains('\\')
        && !path.contains(':')
        && !path.chars().any(char::is_control)
        && path.split('/').all(|p| !matches!(p, "" | "." | ".."))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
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
    /// The next file that opens takes this tab. The beta reads it as a tab to keep.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    preview: bool,
}

#[derive(Clone, Copy)]
pub enum PanelTool {
    New,
    Changes,
    Files,
    Subagents,
    SideChat,
}

impl Entry {
    pub fn for_tool(tool: PanelTool) -> Self {
        Self::tool(match tool {
            PanelTool::New => "new",
            PanelTool::Changes => "changes",
            PanelTool::Files => "files",
            PanelTool::Subagents => "subagents",
            PanelTool::SideChat => SIDE,
        })
    }

    pub fn kind(&self) -> &'static str {
        self.kind
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    pub fn position(&self) -> (Option<u32>, Option<u32>, Option<u32>) {
        (self.line, self.column, self.end_line)
    }

    fn tool(kind: &'static str) -> Self {
        Self {
            kind,
            id: kind.into(),
            path: None,
            line: None,
            column: None,
            end_line: None,
            preview: false,
        }
    }
    pub fn preview(&self) -> bool {
        self.preview
    }
    pub fn with_preview(mut self, preview: bool) -> Self {
        self.preview = preview && self.kind == "file";
        self
    }
    pub fn file(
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
            preview: false,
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
            )
            .map(|file| file.with_preview(v["preview"] == true)),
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
    pub fn for_workspace(tabs: Vec<Entry>, active: &str, workspace: &str) -> Self {
        Self::normalized(true, tabs, active, Some(fingerprint(workspace)))
    }

    pub fn matches_workspace(&self, workspace: &str) -> bool {
        self.workspace_hash.as_deref() == Some(fingerprint(workspace).as_str())
    }

    pub fn tabs(&self) -> &[Entry] {
        &self.tabs
    }

    pub fn active(&self) -> Option<&Entry> {
        self.tabs
            .iter()
            .find(|entry| entry.id == self.active_tab_id)
    }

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
    pub fn parse(v: &Value) -> Option<Self> {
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
    pub fn bind(&mut self, workspace: &str) -> bool {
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
    pub fn has_side(&self) -> bool {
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
        if self.active_tab_id == "new"
            && let Some(i) = self.tabs.iter().position(|t| t.kind == "new")
        {
            self.tabs.remove(i);
            if !self.tabs.iter().any(|t| t.kind == SIDE) {
                self.tabs.insert(i, Entry::tool(SIDE));
            }
        }
        if !self.tabs.iter().any(|t| t.kind == SIDE) {
            self.tabs.push(Entry::tool(SIDE));
        }
        self.active_tab_id = SIDE.into();
    }
}

#[derive(Default)]
pub struct PanelStore {
    panels: BTreeMap<String, SavedPanel>,
    gone: HashSet<String>,
    sequence: u32,
    pending: Option<String>,
    changed: bool,
}

impl PanelStore {
    pub fn connect(&mut self, model: &Model) {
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
            .filter(|id| model.session(id).is_none())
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
    pub fn unsaved(&self) -> bool {
        self.changed || self.saving()
    }
    fn start(&mut self) -> Option<Command> {
        if self.pending.is_some() || !self.changed {
            return None;
        }
        let value = serde_json::to_value(&self.panels).ok()?;
        let command_id = super::id();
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
    fn finish(&mut self, token: &str, through: Option<u32>) -> bool {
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

/// Only this worker can supply a revision. A failed join must release the
/// matching pending slot just like an unconfirmed or rejected write.
pub struct PanelResult {
    pending: String,
    through: Option<u32>,
}

impl PanelResult {
    pub fn failed(&self) -> bool {
        self.through.is_none()
    }
}

impl LocalSettings {
    pub fn save_panels(
        &self,
        store: &mut PanelStore,
    ) -> Option<impl Future<Output = PanelResult> + Send + 'static + use<>> {
        let command = store.start()?;
        let pending = command.id().to_owned();
        let token = pending.clone();
        let engine = self.engine.clone();
        // Start immediately, before the window schedules its continuation.
        let job = tokio::task::spawn_blocking(move || {
            let receipt = engine.dispatch(command);
            if receipt.accepted && receipt.command_id == token {
                engine.event_sequence().ok()
            } else {
                None
            }
        });
        Some(async move {
            PanelResult {
                pending,
                through: job.await.ok().flatten(),
            }
        })
    }
}

impl PanelStore {
    pub fn complete(&mut self, result: PanelResult) -> bool {
        self.finish(&result.pending, result.through)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_result_from_another_store_cannot_complete_the_in_flight_change() {
        let mut first = PanelStore::default();
        let mut second = PanelStore::default();
        first.visibility("a", "/one", true, false);
        second.visibility("a", "/one", true, false);
        let pending = first.start().unwrap();
        let other = second.start().unwrap();
        assert!(!first.complete(PanelResult {
            pending: other.id().into(),
            through: Some(99),
        }));
        assert!(first.saving());
        first.visibility("a", "/one", false, false);
        assert!(first.complete(PanelResult {
            pending: pending.id().into(),
            through: Some(21),
        }));
        let Command::SaveSetting { setting, .. } = first.start().unwrap() else {
            panic!()
        };
        assert_eq!(setting.value["a"]["open"], false);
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
    fn closing_selected_side_preserves_visibility_and_chooses_a_neighbour_or_new() {
        for open in [true, false] {
            for (tabs, expected) in [
                (vec!["files", SIDE, "changes"], "changes"),
                (vec!["files", SIDE], "files"),
                (vec![SIDE], "new"),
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
                assert_eq!(saved.active().unwrap().id(), expected);
                assert!(!saved.has_side());
                assert_eq!(store.get("other"), Some(&panel));
            }
        }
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
            saved.tabs().iter().map(Entry::id).collect::<Vec<_>>(),
            ["files", "file:a", SIDE]
        );
        assert!(!saved.open);
        assert!(saved.side());
    }
}
