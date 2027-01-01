//! Map the client's saved tab identities and positions to live inspector screens.
use super::*;
use bytebite_code_native_client::local_settings::panels::{Entry, PanelTool, SIDE};
pub use bytebite_code_native_client::local_settings::panels::{PanelStore, SETTING, SavedPanel};

const CHANGES: &str = "changes";

fn entry_key(entry: &Entry) -> Option<Key> {
    match entry.kind() {
        SIDE => Some(Key::SideChat),
        "new" => Some(NEW),
        // Changes was a tab of its own. Files holds it now, narrowed.
        "files" | CHANGES => Some(Key::Tool(Tab::Files)),
        "subagents" => Some(Key::Tool(Tab::Session)),
        "file" => Some(Key::file(entry.path()?)),
        _ => None,
    }
}

trait PanelDeck {
    fn deck(&self) -> Deck;
    fn from_deck(deck: &Deck, workspace: &str) -> Self;
}

impl PanelDeck for SavedPanel {
    fn deck(&self) -> Deck {
        let mut deck = Deck::default();
        deck.order.clear();
        for entry in self.tabs() {
            let Some(key) = entry_key(entry) else {
                continue;
            };
            let (line, column, end_line) = entry.position();
            if let Some(line) = line
                && let Key::File(path) = &key
            {
                deck.links.insert(
                    key.clone(),
                    FileLink {
                        line,
                        column,
                        end_line,
                    },
                );
                let mut screen = Screen::new(Location::File {
                    path: path.clone(),
                    line: Some(line),
                    column,
                    end_line,
                });
                screen.reveal = true;
                screen.table_source = true;
                screen.read_markdown = false;
                deck.positions.insert(
                    key.clone(),
                    Position {
                        screen,
                        back: Vec::new(),
                    },
                );
            }
            // A panel from before can hold both.
            deck.only_changed |= entry.kind() == CHANGES;
            if !deck.order.contains(&key) {
                if entry.preview() {
                    deck.preview = Some(key.clone());
                }
                deck.order.push(key);
            }
        }
        if deck.order.is_empty() {
            deck.order.push(NEW);
        }
        deck.arrange();
        deck.current = self
            .active()
            .and_then(entry_key)
            .unwrap_or_else(|| deck.order[0].clone());
        if self.active().is_some_and(|entry| entry.kind() == "files") {
            deck.only_changed = false;
        }
        deck
    }

    fn from_deck(deck: &Deck, workspace: &str) -> Self {
        let mut active = String::new();
        let mut tabs = Vec::new();
        for key in &deck.order {
            let entry = match key {
                Key::SideChat => Entry::for_tool(PanelTool::SideChat),
                Key::Tool(Tab::New) => Entry::for_tool(PanelTool::New),
                Key::Tool(Tab::Files) if deck.only_changed => Entry::for_tool(PanelTool::Changes),
                Key::Tool(Tab::Files) => Entry::for_tool(PanelTool::Files),
                Key::Tool(Tab::Session) => Entry::for_tool(PanelTool::Subagents),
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
                    file.with_preview(deck.preview.as_ref() == Some(key))
                }
            };
            if key == &deck.current {
                active = entry.id().to_owned();
            }
            tabs.push(entry);
        }
        if active.is_empty() && tabs.first().is_some_and(|t| t.kind() == SIDE) {
            // A transient file must not activate a conversation on restore.
            if let Some(entry) = tabs.iter().find(|t| t.kind() != SIDE) {
                active = entry.id().to_owned();
            } else {
                tabs.push(Entry::for_tool(PanelTool::New));
                active = "new".into();
            }
        }
        Self::for_workspace(tabs, &active, workspace)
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
                let index = saved.tabs().iter().position(|t| t.kind() == SIDE).unwrap();
                deck.order
                    .insert(index.min(deck.order.len()), Key::SideChat);
                deck.arrange();
            }
            if let Some(key) = saved.active().and_then(entry_key) {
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
        if !saved.matches_workspace(&session.workspace) {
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
            && deck.preview.as_ref().filter(|key| !key.temporary()) == restored.preview.as_ref()
            && deck.only_changed == restored.only_changed
            && (deck.current == restored.current || deck.current.temporary())
        {
            return;
        }
        *deck = restored;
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
        let deck = changes.deck();
        assert_eq!(deck.order, [Key::Tool(Tab::Files)]);
        assert!(deck.only_changed);
        // It is saved as it was, and an older app still opens its own Changes.
        let saved = SavedPanel::from_deck(&deck, "/root");
        assert_eq!(saved.tabs()[0].kind(), "changes");
        let both = SavedPanel::parse(&json!({"open":true,"activeTabId":"files","tabs":[
            {"kind":"changes"},{"kind":"files"},{"kind":"file","path":"a"}]}))
        .unwrap()
        .deck();
        assert_eq!(both.order, [Key::Tool(Tab::Files), Key::file("a")]);
        assert!(!both.only_changed);
        let unknown = SavedPanel::parse(&json!({"open":false,"tool":"console"})).unwrap();
        assert!(!unknown.open);
        assert_eq!(unknown.deck().current, NEW);
        let page = SavedPanel::parse(
            &json!({"open":true,"tabs":[{"kind":"new"},{"kind":"files"}],"activeTabId":"new"}),
        )
        .unwrap();
        assert_eq!(page.deck().order, [Key::Tool(Tab::Files), NEW]);
    }

    #[test]
    fn a_preview_is_still_one_after_a_restart() {
        let mut deck = Deck::default();
        deck.show(Key::file("kept"));
        deck.keep(&Key::file("kept"));
        deck.show(Key::file("glance"));
        let saved = serde_json::to_value(SavedPanel::from_deck(&deck, "/root")).unwrap();
        assert_eq!(saved["tabs"][0].get("preview"), None);
        let mut deck = SavedPanel::parse(&saved).unwrap().deck();
        deck.show(Key::file("next"));
        assert_eq!(deck.order, [Key::file("kept"), Key::file("next")]);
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
            [Key::Tool(Tab::Session), Key::file("src/main.rs")]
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
        assert_eq!(restored.tabs()[1].position().2, Some(18));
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
        assert_eq!(saved.tabs()[0].position().2, Some(9));
        assert!(!saved.has_side());
    }
}
