//! Transport-independent review of one external conversation. Only the host
//! can decide whether the revision is still valid when the user confirms.
mod view;

use bytebite_code_contracts::{ExternalSession, ExternalSessions};
use gpui::FocusHandle;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub instance: String,
    pub label: String,
    pub revision: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub instance: String,
    pub revision: String,
}

struct Item {
    source: String,
    choice: Choice,
    entry: ExternalSession,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Choose(Choice),
    Preview,
    Back,
    Confirm(Choice),
    Refresh,
    Close,
}

#[derive(PartialEq)]
enum Phase {
    List,
    Confirm,
    Importing,
    Failed(String),
}

#[derive(PartialEq, Debug)]
pub enum Effect {
    Redraw,
    Close,
    Refresh,
    Import(Choice),
}

struct Review {
    phase: Phase,
    items: Vec<Item>,
    selected: Option<Choice>,
    notices: Vec<String>,
    readable: bool,
    checked: usize,
}

impl Default for Review {
    fn default() -> Self {
        Self {
            phase: Phase::List,
            items: vec![],
            selected: None,
            notices: vec![],
            readable: false,
            checked: 0,
        }
    }
}

impl Review {
    fn append(&mut self, source: &Source, result: Result<ExternalSessions, String>) {
        self.checked += 1;
        let label = &source.label;
        let Ok(result) = result else {
            self.notices.push(format!("Couldn’t read {label}."));
            return;
        };
        self.readable = true;
        if result.partial {
            self.notices.push(format!(
                "{label} · Only part of the history could be checked."
            ));
        }
        if result.duplicates != 0 {
            self.notices.push(format!(
                "{label} · {} already imported or duplicate.",
                result.duplicates
            ));
        }
        if result.skipped != 0 {
            self.notices
                .push(format!("{label} · {} skipped.", result.skipped));
        }
        self.items
            .extend(result.entries.into_iter().map(|entry| Item {
                source: label.clone(),
                choice: Choice {
                    instance: source.instance.clone(),
                    revision: entry.revision.clone(),
                },
                entry,
            }));
        self.items
            .sort_by_key(|i| std::cmp::Reverse(i.entry.modified_ms));
    }

    fn finish_incomplete_scan(&mut self, total: usize) {
        if self.phase == Phase::List && self.checked < total {
            self.checked = total;
            self.notices
                .push("History check timed out. Refresh to check the remaining profiles.".into());
        }
    }

    fn selected(&self) -> Option<&Item> {
        let selected = self.selected.as_ref()?;
        self.items.iter().find(|item| &item.choice == selected)
    }

    fn apply(&mut self, action: Action, scanning: bool) -> Option<Effect> {
        use Action::*;
        match (&self.phase, action) {
            (Phase::Importing, _) => return None,
            (_, Close) => return Some(Effect::Close),
            (Phase::List, Choose(value)) if self.items.iter().any(|i| i.choice == value) => {
                self.selected = (self.selected.as_ref() != Some(&value)).then_some(value)
            }
            (Phase::List, Preview) if !scanning && self.selected().is_some() => {
                self.phase = Phase::Confirm
            }
            (Phase::Confirm, Back) => self.phase = Phase::List,
            (Phase::Confirm, Confirm(choice))
                if !scanning && self.selected().is_some_and(|i| i.choice == choice) =>
            {
                self.phase = Phase::Importing;
                return Some(Effect::Import(choice));
            }
            (Phase::List | Phase::Failed(_), Refresh) if !scanning => {
                *self = Self::default();
                return Some(Effect::Refresh);
            }
            _ => return None,
        }
        Some(Effect::Redraw)
    }
}

pub struct Dialog {
    pub focus: FocusHandle,
    project: String,
    host: Option<String>,
    sources: Vec<Source>,
    review: Review,
}

impl Dialog {
    pub fn new(project: String, sources: Vec<Source>, focus: FocusHandle) -> Self {
        Self {
            project,
            host: None,
            sources,
            focus,
            review: Review::default(),
        }
    }

    pub fn on_host(mut self, label: String) -> Self {
        self.host = Some(label);
        self
    }

    #[cfg(feature = "driver")]
    pub fn observed(&self) -> (usize, bool, bool) {
        (
            self.review.items.len(),
            self.review.selected().is_some(),
            self.review.phase == Phase::Confirm,
        )
    }

    pub fn next_source(&self) -> Option<&Source> {
        self.sources.get(self.review.checked)
    }

    pub fn append(&mut self, source: &Source, result: Result<ExternalSessions, String>) {
        if self.next_source() == Some(source) {
            self.review.append(source, result);
        }
    }

    pub fn finish_incomplete_scan(&mut self) {
        self.review.finish_incomplete_scan(self.sources.len());
    }

    pub fn busy(&self) -> bool {
        self.review.phase == Phase::Importing
    }

    pub fn fail(&mut self, error: String) {
        self.review.checked = self.sources.len();
        self.review.phase = Phase::Failed(error);
    }

    pub fn apply(&mut self, action: Action) -> Option<Effect> {
        let scanning = self.next_source().is_some();
        self.review.apply(action, scanning)
    }
}

#[cfg(test)]
mod tests;
