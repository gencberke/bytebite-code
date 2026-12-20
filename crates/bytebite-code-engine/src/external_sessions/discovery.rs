//! Discover metadata only. A later read must reopen the relative path in
//! the same pinned home and compare revisions before using its contents.
use bytebite_code_checkpoint::workspace_tree::{
    EntryRevision, OpenWorkspace, OpenWorkspaceEntry, WorkspaceEntryError,
};
use bytebite_code_contracts::WorkspaceDirectoryEntryKind as Kind;
use bytebite_code_provider::external_history::TranscriptLayout;
use std::{
    cmp::Reverse,
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Instant, UNIX_EPOCH},
};

const MAX_OPERATIONS: usize = 20_000;
const MAX_PATHS: usize = 5_000;
const RECENT_MS: u64 = 30 * 24 * 60 * 60 * 1000;

pub(super) struct Discovery {
    pub entries: Vec<Candidate>,
    pub partial: bool,
    pub skipped: usize,
}

pub(super) struct Candidate {
    pub path: PathBuf,
    pub revision: EntryRevision,
    pub size: u64,
    pub modified_ms: i64,
}

pub(super) fn discover(
    home: &OpenWorkspace,
    layout: TranscriptLayout,
    now_ms: u64,
    deadline: Instant,
) -> Result<Discovery, WorkspaceEntryError> {
    let (root, level) = match layout {
        TranscriptLayout::Claude => ("projects", Level::Projects),
        TranscriptLayout::Codex => ("sessions", Level::Years),
    };
    let mut scan = Scan {
        home,
        now_ms,
        deadline,
        remaining: MAX_OPERATIONS,
        newest: BTreeMap::new(),
        partial: false,
        skipped: 0,
    };
    if scan.begin() {
        let path = Path::new(root);
        match home.entry(path, true) {
            Ok(directory) => scan.directory(path, directory, level)?,
            Err(WorkspaceEntryError::Missing) => (),
            Err(error) => return Err(error),
        }
        home.verify()?;
    }
    Ok(Discovery {
        entries: scan.newest.into_values().collect(),
        partial: scan.partial,
        skipped: scan.skipped,
    })
}

// The only transitions end at a file after one or three directory levels.
// The date is a layout check, not an age filter: an old rollout can be active.
#[derive(Clone, Copy)]
enum Level {
    Projects,
    Years,
    Months(i32),
    Days(i32, u32),
    ClaudeFiles,
    CodexFiles,
}

impl Level {
    fn child(self, name: &str) -> Option<Self> {
        let digits = |len| name.len() == len && name.bytes().all(|b| b.is_ascii_digit());
        match self {
            Self::Projects => Some(Self::ClaudeFiles),
            Self::Years if digits(4) => Some(Self::Months(name.parse().ok()?)),
            Self::Months(year) if digits(2) => {
                let month = name.parse().ok()?;
                (1..=12).contains(&month).then_some(Self::Days(year, month))
            }
            Self::Days(year, month) if digits(2) => {
                chrono::NaiveDate::from_ymd_opt(year, month, name.parse().ok()?)?;
                Some(Self::CodexFiles)
            }
            _ => None,
        }
    }

    fn transcript(self, name: &str) -> bool {
        let Some(stem) = name.strip_suffix(".jsonl") else {
            return false;
        };
        match self {
            Self::CodexFiles => stem.starts_with("rollout-"),
            Self::ClaudeFiles => stem.len() == 36 && uuid::Uuid::parse_str(stem).is_ok(),
            _ => false,
        }
    }
}

struct Scan<'a> {
    home: &'a OpenWorkspace,
    now_ms: u64,
    deadline: Instant,
    remaining: usize,
    newest: BTreeMap<(Reverse<i64>, PathBuf), Candidate>,
    partial: bool,
    skipped: usize,
}

impl Scan<'_> {
    // As in AgentSessionScanner, charge one operation per directory listing
    // or transcript metadata lookup, including unsuccessful attempts.
    fn begin(&mut self) -> bool {
        if self.remaining == 0 || Instant::now() >= self.deadline {
            self.partial = true;
            return false;
        }
        self.remaining -= 1;
        true
    }

    fn directory(
        &mut self,
        path: &Path,
        directory: OpenWorkspaceEntry,
        level: Level,
    ) -> Result<(), WorkspaceEntryError> {
        let mut children = BTreeMap::new();
        let walked = directory.walk_directory_entries(self.deadline, |item| {
            let Some((name, kind)) = item else {
                self.skipped += 1;
                return Ok(());
            };
            let child = level.child(name);
            if child.is_none() && !level.transcript(name) {
                return Ok(());
            }
            if matches!(
                (kind, child),
                (Kind::Directory, Some(_)) | (Kind::File, None)
            ) {
                // Keep the same descending selection regardless of filesystem order.
                children.insert(name.to_owned(), child);
                if children.len() > self.remaining {
                    children.pop_first();
                    self.partial = true;
                }
            } else if kind == Kind::Symlink || child.is_none() {
                self.skipped += 1;
            }
            Ok(())
        });
        match walked {
            Err(WorkspaceEntryError::Limit | WorkspaceEntryError::TimedOut) => self.partial = true,
            other => other?,
        }
        self.home.verify_entry(path, true, &directory)?;
        for (name, child) in children.into_iter().rev() {
            if !self.begin() {
                break;
            }
            let next = path.join(name);
            if let Some(level) = child {
                let result = self
                    .home
                    .entry(&next, true)
                    .and_then(|entry| self.directory(&next, entry, level));
                if result.is_err() {
                    self.partial = true;
                    self.skipped += 1;
                }
            } else if self.file(next).is_err() {
                self.skipped += 1;
            }
        }
        // Reject the subtree if its directory changed while inspecting children.
        self.home
            .verify_entry(path, true, &directory)
            .inspect_err(|_| {
                self.newest
                    .retain(|_, candidate| !candidate.path.starts_with(path));
            })
    }

    fn file(&mut self, path: PathBuf) -> Result<(), WorkspaceEntryError> {
        let entry = self.home.entry(&path, false)?;
        let modified = entry
            .file
            .metadata()
            .and_then(|m| m.modified())
            .map_err(|_| WorkspaceEntryError::Io)?;
        let Ok(timestamp) = modified.duration_since(UNIX_EPOCH) else {
            return Ok(());
        };
        let millis = timestamp.as_millis();
        if !(u128::from(self.now_ms.saturating_sub(RECENT_MS))..=u128::from(self.now_ms))
            .contains(&millis)
        {
            return Ok(());
        }
        let modified_ms = i64::try_from(millis).map_err(|_| WorkspaceEntryError::Io)?;
        self.home.verify_entry(&path, false, &entry)?;
        self.newest.insert(
            (Reverse(modified_ms), path.clone()),
            Candidate {
                path,
                revision: entry.revision,
                size: entry.size,
                modified_ms,
            },
        );
        if self.newest.len() > MAX_PATHS {
            self.newest.pop_last();
            self.partial = true;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
