//! Pane membership is independent of the lifetime of a tab's editor and history.
//! A slot identifies a pane even when a drop changes its position on screen.
use super::{ScrollHandle, TabId};

#[derive(Default, Clone)]
pub(in crate::desktop) struct Layout {
    pub(in crate::desktop) panes: Vec<Pane>,
    pub(in crate::desktop) vertical: bool,
    pub(in crate::desktop) preview: Option<(usize, Placement)>,
}

#[derive(Clone)]
pub(in crate::desktop) struct Pane {
    pub(in crate::desktop) slot: usize,
    pub(in crate::desktop) tabs: Vec<TabId>,
    pub(in crate::desktop) current: TabId,
    pub(in crate::desktop) strip: ScrollHandle,
    pub(in crate::desktop) body: ScrollHandle,
    pub(in crate::desktop) panel_width: Option<f32>,
}

impl Pane {
    fn new(slot: usize, key: TabId) -> Self {
        Self {
            slot,
            tabs: vec![key],
            current: key,
            strip: ScrollHandle::new(),
            body: ScrollHandle::new(),
            panel_width: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum Placement {
    Strip(Option<TabId>),
    Left,
    Right,
    Top,
    Bottom,
}

impl Placement {
    pub(in crate::desktop) fn edge(x: f32, y: f32) -> Self {
        if x.min(1. - x) < y.min(1. - y) {
            if x < 0.5 { Self::Left } else { Self::Right }
        } else if y < 0.5 {
            Self::Top
        } else {
            Self::Bottom
        }
    }
}

impl Layout {
    pub(in crate::desktop) fn split(&self) -> bool {
        self.panes.len() == 2
    }

    pub(in crate::desktop) fn keys(&self) -> Vec<TabId> {
        self.panes
            .iter()
            .flat_map(|p| p.tabs.iter().copied())
            .collect()
    }

    pub(in crate::desktop) fn pane(&self, key: TabId) -> Option<&Pane> {
        self.panes.iter().find(|p| p.tabs.contains(&key))
    }

    pub(super) fn select(&mut self, key: TabId) -> Option<usize> {
        let pane = self.panes.iter_mut().find(|p| p.tabs.contains(&key))?;
        pane.current = key;
        for group in &self.panes {
            if let Some(index) = group.tabs.iter().position(|k| *k == group.current) {
                group.strip.scroll_to_item(index);
            }
        }
        self.pane(key).map(|pane| pane.slot)
    }

    pub(super) fn open(&mut self, anchor: TabId, key: TabId, replace: bool) {
        if let Some(pane) = self.panes.iter_mut().find(|p| p.current == anchor) {
            let index = pane.tabs.iter().position(|id| *id == anchor).unwrap();
            if replace {
                pane.tabs[index] = key;
            } else {
                pane.tabs.insert(index + 1, key);
            }
            pane.current = key;
        } else {
            debug_assert!(self.panes.is_empty());
            self.panes.push(Pane::new(0, key));
        }
    }

    /// The right neighbor slides into the closed tab's place, falling back to
    /// the one on the left. An empty pane disappears before picking a neighbor.
    pub(super) fn remove(&mut self, key: TabId) -> Option<TabId> {
        let pane = self.panes.iter_mut().find(|p| p.tabs.contains(&key))?;
        let index = pane.tabs.iter().position(|id| *id == key)?;
        pane.tabs.remove(index);
        if pane.tabs.is_empty() {
            self.panes.retain(|p| !p.tabs.is_empty());
            self.vertical = false;
            return self.panes.first().map(|p| p.current);
        }
        if pane.current == key {
            pane.current = pane.tabs[index.min(pane.tabs.len() - 1)];
        }
        Some(pane.current)
    }

    /// A keyboard toggle rejoins strips, preserving all tabs. Explicitly
    /// closing a pane is a different, guarded operation.
    pub(super) fn join(&mut self, active: TabId) {
        if self.split() {
            let tabs = self.keys();
            self.panes.retain(|p| p.current == active);
            self.panes[0].tabs = tabs;
            self.vertical = false;
        }
    }

    /// Compute the whole move before changing visible editors or selection.
    /// An edge drop can only create a pane if removing the source leaves one.
    pub(in crate::desktop) fn placed(
        &self,
        key: TabId,
        target: usize,
        drop: Placement,
        sidebar: bool,
        active: TabId,
    ) -> Option<(Self, TabId)> {
        let pane = self.panes.iter().find(|p| p.slot == target)?;
        let source = self.pane(key);
        if source.is_none() && !sidebar {
            return None;
        }
        let same = source.is_some_and(|p| p.slot == target);
        let mut next = self.clone();
        let before = match drop {
            Placement::Strip(before) => {
                if before.is_some_and(|id| id == key || !pane.tabs.contains(&id)) {
                    return None;
                }
                before
            }
            _ => {
                if same && (pane.tabs.len() == 1 || self.split()) {
                    if !sidebar || pane.current == key {
                        return None;
                    }
                    next.select(key)?;
                    return Some((next, key));
                }
                if !self.split() || source.is_some_and(|p| p.tabs.len() == 1) {
                    if source.is_some() {
                        next.remove(key);
                    }
                    next.vertical = matches!(drop, Placement::Top | Placement::Bottom);
                    let index = usize::from(matches!(drop, Placement::Right | Placement::Bottom));
                    next.panes.insert(index, Pane::new(1 - target, key));
                    return Some((next, key));
                }
                None
            }
        };
        if source.is_some() && !same {
            next.remove(key);
        }
        let dest = next.panes.iter_mut().find(|p| p.slot == target)?;
        dest.tabs.retain(|id| *id != key);
        let index = before
            .and_then(|id| dest.tabs.iter().position(|k| *k == id))
            .unwrap_or(dest.tabs.len());
        dest.tabs.insert(index, key);
        if same && !sidebar {
            return Some((next, active));
        }
        dest.current = key;
        Some((next, key))
    }
}

#[cfg(test)]
mod tests {
    use super::{Layout, Placement::*};

    fn tabs() -> Layout {
        let mut layout = Layout::default();
        layout.open(0, 1, false);
        layout.open(1, 2, false);
        layout.open(2, 3, false);
        layout
    }

    #[::core::prelude::v1::test]
    fn reorder_does_not_steal_focus_or_replace_the_visible_neighbor() {
        let (layout, _) = tabs().placed(3, 0, Top, false, 3).unwrap();
        assert!(layout.vertical);
        assert_eq!(layout.panes[0].current, 3);
        let (layout, focus) = layout.placed(2, 0, Strip(Some(1)), false, 3).unwrap();
        assert_eq!(layout.keys(), [3, 2, 1]);
        assert_eq!(focus, 3);
        assert_eq!(layout.pane(1).unwrap().current, 2);
    }

    #[::core::prelude::v1::test]
    fn only_the_last_tab_collapses_a_group_and_a_lone_tab_can_rotate_it() {
        let (layout, _) = tabs().placed(2, 0, Right, false, 3).unwrap();
        let (mut layout, _) = layout.placed(2, 0, Top, false, 2).unwrap();
        assert!(layout.vertical);
        assert_eq!(layout.keys(), [2, 1, 3]);
        assert_eq!(layout.remove(3), Some(1));
        assert!(layout.split());
        assert_eq!(layout.remove(1), Some(2));
        assert!(!layout.split());
        assert_eq!(layout.remove(2), None);
    }

    #[::core::prelude::v1::test]
    fn third_pane_is_impossible_and_sidebar_drops_reuse_open_tabs() {
        let (layout, _) = tabs().placed(4, 0, Left, true, 3).unwrap();
        let (layout, focus) = layout.placed(3, 1, Bottom, false, 4).unwrap();
        assert_eq!(focus, 3);
        assert_eq!(layout.keys(), [4, 3, 1, 2]);
        assert_eq!(layout.pane(1).unwrap().current, 2);
        let (layout, _) = layout.placed(4, 0, Strip(Some(2)), true, 3).unwrap();
        assert_eq!(layout.keys(), [3, 1, 4, 2]);
        assert_eq!(layout.pane(2).unwrap().current, 4);
        assert!(layout.placed(3, 1, Left, false, 4).is_none());
        assert!(layout.placed(5, 0, Right, false, 4).is_none());
    }

    #[::core::prelude::v1::test]
    fn new_tab_opens_beside_current_and_close_prefers_right() {
        let mut layout = tabs();
        layout.select(1);
        layout.open(1, 4, false);
        assert_eq!(layout.keys(), [1, 4, 2, 3]);
        assert_eq!(layout.remove(4), Some(2));
        layout.open(2, 5, true);
        assert_eq!(layout.keys(), [1, 5, 3]);
    }
}
