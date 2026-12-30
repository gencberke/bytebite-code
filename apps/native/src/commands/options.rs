use super::Choice;
use bytebite_code_contracts::{
    CommandCatalog, CommandCatalogState, ProviderCommandKind, WorkspaceMentionIndex,
};

pub(super) fn slash(catalog: &CommandCatalog, query: &str, at_head: bool) -> Vec<Choice> {
    let needle = query.to_lowercase();
    let mut buckets: [Vec<Choice>; 4] = Default::default();
    for entry in &catalog.entries {
        let kind = match entry.kind {
            ProviderCommandKind::Command if !at_head => continue,
            ProviderCommandKind::Command => 0,
            ProviderCommandKind::Skill => 2,
        };
        let name = entry.name.to_lowercase();
        let offset = if name.starts_with(&needle) {
            0
        } else if name.contains(&needle) {
            1
        } else {
            continue;
        };
        buckets[kind + offset].push(Choice::Entry(entry.clone()));
    }
    buckets.into_iter().flatten().collect()
}

pub(super) fn status(catalog: &CommandCatalog, provider: &str) -> (String, bool) {
    match &catalog.state {
        CommandCatalogState::Loading => ("Loading commands…".into(), false),
        CommandCatalogState::Ready => (
            format!("{provider} lists no commands or Skills in this folder."),
            false,
        ),
        CommandCatalogState::Failed { .. } => (
            format!("{provider} could not list its commands."),
            !catalog.refreshing,
        ),
        CommandCatalogState::Unsupported => (format!("{provider} does not list commands."), false),
        CommandCatalogState::Unavailable { reason } => (reason.clone(), false),
    }
}

pub(crate) struct Files {
    paths: Vec<(String, String)>,
    file_count: usize,
    pub partial: bool,
}

impl Files {
    pub fn new(index: WorkspaceMentionIndex) -> Self {
        let file_count = index.files.len();
        Self {
            file_count,
            partial: index.partial,
            paths: index
                .files
                .into_iter()
                .chain(index.folders)
                .map(|path| {
                    let lower = path.to_lowercase();
                    (path, lower)
                })
                .collect(),
        }
    }

    pub(super) fn matches(&self, query: &str) -> Vec<Choice> {
        self.matching_paths(query)
            .map(|(path, folder)| Choice::File { path, folder })
            .collect()
    }

    pub(crate) fn matching_paths(&self, query: &str) -> impl Iterator<Item = (String, bool)> + '_ {
        const LIMIT: usize = 80;
        let needle = query.to_lowercase();
        let mut groups: [Vec<usize>; 4] = Default::default();
        for (index, (_, path)) in self.paths.iter().enumerate() {
            let rank = if needle.is_empty() || path == &needle {
                0
            } else {
                if !path.contains(&needle) {
                    continue;
                }
                let leaf = path.rsplit('/').next().unwrap_or_default();
                if leaf == needle {
                    0
                } else if leaf.starts_with(&needle) {
                    1
                } else if leaf.contains(&needle) {
                    2
                } else {
                    3
                }
            };
            if groups[rank].len() < LIMIT {
                groups[rank].push(index);
            }
            if groups[0].len() == LIMIT {
                break;
            }
        }
        groups
            .into_iter()
            .flatten()
            .take(LIMIT)
            .map(|i| (self.paths[i].0.clone(), i >= self.file_count))
    }
}
