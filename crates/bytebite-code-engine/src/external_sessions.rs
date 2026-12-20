//! Read-only Project-scoped import preview. The adapter, not the renderer,
//! determines where to look and how to decode one provider's history.
mod discovery;

use super::{Engine, directory_identity, now};
use bytebite_code_checkpoint::workspace_tree::{OpenWorkspace, WorkspaceEntryError};
use bytebite_code_provider::external_history::{Author, HistoryReader, Transcript};
use discovery::Candidate;
use std::{
    collections::HashSet,
    fs::File,
    io::{self, BufRead, BufReader, Read, Seek},
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

const STALE: &str = "The Project or profile changed. Review the available conversations again.";
const UNAVAILABLE: &str = "The provider history folder is unavailable.";
const MAX_FILES: usize = 100;
const READ_LIMIT: u64 = 4 * 1024 * 1024 * 1024;
const HEADER_LIMIT: u64 = 1024 * 1024;

/// Local summaries only. No filesystem paths or transcript bodies are returned.
#[derive(Default)]
pub struct ExternalSessions {
    pub entries: Vec<ExternalSession>,
    pub skipped: usize,
    pub duplicates: usize,
    pub partial: bool,
}

pub struct ExternalSession {
    pub conversation_id: String,
    pub title: String,
    pub modified_ms: i64,
    pub messages: usize,
    pub omitted: usize,
}

struct Budget {
    headers: u64,
    records: usize,
    files: usize,
    remaining: u64,
    deadline: Instant,
}

struct TimedFile<'a> {
    file: &'a mut File,
    deadline: Instant,
}

impl Read for TimedFile<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        if Instant::now() >= self.deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.file.read(bytes)
    }
}

// Compare only against the pinned canonical Project. Resolving a reported
// cwd could traverse links or contact a network share.
fn matches_project(cwd: &Path, project: &Path) -> bool {
    if cwd == project {
        return true;
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};

        // The app stores a plain path only when it round-trips to the
        // canonical verbatim path. Accept that exact spelling from a provider.
        let (Some(cwd), Some(plain)) = (cwd.to_str(), project.to_str()) else {
            return false;
        };
        let Some(Component::Prefix(prefix)) = project.components().next() else {
            return false;
        };
        match prefix.kind() {
            Prefix::Disk(_) if project.is_absolute() => cwd.strip_prefix(r"\\?\") == Some(plain),
            Prefix::UNC(_, _) => plain
                .strip_prefix(r"\\")
                .is_some_and(|share| cwd.strip_prefix(r"\\?\UNC\") == Some(share)),
            _ => false,
        }
    }
    #[cfg(not(windows))]
    false
}

impl Budget {
    fn probe(
        &mut self,
        file: &mut File,
        reader: &HistoryReader,
        project: &Path,
    ) -> Result<bool, WorkspaceEntryError> {
        let limit = self.headers.min(HEADER_LIMIT);
        let mut input = BufReader::new(
            TimedFile {
                file,
                deadline: self.deadline,
            }
            .take(limit),
        );
        let mut line = Vec::new();
        let mut result = Err(WorkspaceEntryError::Io);
        for _ in 0..1_000 {
            if self.records == 0 {
                result = Err(WorkspaceEntryError::Limit);
                break;
            }
            line.clear();
            let Ok(n) = input.read_until(b'\n', &mut line) else {
                break;
            };
            if n == 0 {
                break;
            }
            self.records -= 1;
            if line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            match (reader.workspace)(&line) {
                Ok(Some(cwd)) => {
                    // Never follow an arbitrary path provided by a transcript.
                    result = Ok(matches_project(Path::new(&cwd), project));
                    break;
                }
                Ok(None) => {}
                Err(_) => break,
            }
        }
        self.headers -= limit - input.into_inner().limit();
        result
    }

    fn inspect(
        &mut self,
        home: &OpenWorkspace,
        project: &Path,
        reader: &HistoryReader,
        candidate: Candidate,
    ) -> Result<Option<ExternalSession>, WorkspaceEntryError> {
        let mut entry = home.entry(&candidate.path, false)?;
        if entry.revision != candidate.revision {
            return Err(WorkspaceEntryError::Changed);
        }
        if !self.probe(&mut entry.file, reader, project)? {
            return Ok(None);
        }
        // A single oversized history does not exhaust the budget for
        // other candidates that could still fit.
        if candidate.size > self.remaining {
            return Err(WorkspaceEntryError::Limit);
        }
        self.files -= 1;
        self.remaining -= candidate.size;
        let stem = candidate
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or(WorkspaceEntryError::Io)?;
        entry.file.rewind().map_err(|_| WorkspaceEntryError::Io)?;
        let mut input = BufReader::new(
            TimedFile {
                file: &mut entry.file,
                deadline: self.deadline,
            }
            .take(candidate.size),
        );
        let history = (reader.decode)(Transcript {
            input: &mut input,
            file_stem: stem,
            modified_ms: candidate.modified_ms,
        })
        .map_err(|_| WorkspaceEntryError::Io)?;
        if input.into_inner().limit() != 0 || !matches_project(&history.workspace, project) {
            return Err(WorkspaceEntryError::Changed);
        }
        home.verify_entry(&candidate.path, false, &entry)?;
        let title = history
            .title
            .as_deref()
            .or_else(|| {
                history
                    .messages
                    .iter()
                    .find(|m| m.author == Author::User)
                    .map(|m| m.text.as_str())
            })
            .unwrap_or_default();
        let title: String = title
            .trim()
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .filter(|ch| !ch.is_control())
            .take(100)
            .collect();
        Ok(Some(ExternalSession {
            conversation_id: history.conversation_id,
            title: if title.is_empty() {
                "Imported Session".into()
            } else {
                title
            },
            modified_ms: candidate.modified_ms,
            messages: history.messages.len(),
            omitted: history.omitted,
        }))
    }

    fn summarize(
        &mut self,
        home: &OpenWorkspace,
        project: &Path,
        reader: &HistoryReader,
        found: discovery::Discovery,
    ) -> ExternalSessions {
        let mut result = ExternalSessions {
            partial: found.partial,
            skipped: found.skipped,
            ..Default::default()
        };
        let mut seen = HashSet::new();
        for candidate in found.entries {
            if Instant::now() >= self.deadline
                || self.headers == 0
                || self.records == 0
                || self.files == 0
                || self.remaining == 0
            {
                result.partial = true;
                break;
            }
            match self.inspect(home, project, reader, candidate) {
                Ok(None) => {}
                Ok(Some(entry)) if seen.insert(entry.conversation_id.clone()) => {
                    result.entries.push(entry)
                }
                Ok(Some(_)) => result.duplicates += 1,
                Err(WorkspaceEntryError::TimedOut) => {
                    result.partial = true;
                    break;
                }
                Err(_)
                    if Instant::now() >= self.deadline
                        || self.records == 0
                        || self.headers == 0 =>
                {
                    result.partial = true;
                    break;
                }
                Err(_) => result.skipped += 1,
            }
        }
        result
    }
}

impl Engine {
    /// Called only by an explicit import review. Blocking filesystem reads
    /// run outside the engine lock. Never probes a CLI or sends a command.
    pub fn preview_external_sessions(
        &self,
        project_id: &str,
        instance: &str,
    ) -> Result<ExternalSessions, String> {
        let (epoch, project, adapter, binding, saved_home) = {
            let state = self.0.lock_state()?;
            let project = state.projects.get(project_id).ok_or(STALE)?;
            let adapter = state.providers.adapter(instance).ok_or(STALE)?;
            (
                state.epoch.clone(),
                project.root.clone(),
                adapter,
                state
                    .providers
                    .binding_revision(instance)
                    .map(str::to_owned),
                state.providers.profile_home(instance),
            )
        };
        let reader = adapter
            .external_history_reader()
            .ok_or("This provider cannot import conversations.")?;
        let family = adapter.descriptor().name;
        let project_root = Path::new(&project);
        let workspace = OpenWorkspace::open(project_root).map_err(|_| STALE)?;
        // The adapter resolves symlinks. A named profile must still own its
        // *saved* folder, before resolving and again before publishing.
        if saved_home
            .as_deref()
            .is_some_and(|p| !directory_identity::directory_unchanged(p))
        {
            return Err(STALE.into());
        }
        let home_path = adapter
            .configuration_directory(project_root)
            .ok_or(UNAVAILABLE)?;
        if saved_home.as_ref().is_some_and(|p| *p != home_path)
            || !directory_identity::directory_unchanged(&home_path)
        {
            return Err(UNAVAILABLE.into());
        }
        let home = OpenWorkspace::open(&home_path).map_err(|_| UNAVAILABLE)?;
        let deadline = Instant::now() + Duration::from_secs(8);
        let found = discovery::discover(&home, reader.layout, now() as u64, deadline)
            .map_err(|_| UNAVAILABLE)?;
        let mut budget = Budget {
            headers: 64 * HEADER_LIMIT,
            records: 100_000,
            files: MAX_FILES,
            remaining: READ_LIMIT,
            deadline,
        };
        let mut result = budget.summarize(&home, project_root, &reader, found);
        workspace.verify().map_err(|_| STALE)?;
        home.verify().map_err(|_| STALE)?;
        if adapter.configuration_directory(project_root).as_ref() != Some(&home_path)
            || saved_home
                .as_deref()
                .is_some_and(|p| !directory_identity::directory_unchanged(p))
        {
            return Err(STALE.into());
        }
        let state = self.0.lock_state()?;
        if state.epoch != epoch
            || state
                .projects
                .get(project_id)
                .is_none_or(|p| p.root != project)
            || state.providers.binding_revision(instance) != binding.as_deref()
            || state.providers.profile_home(instance) != saved_home
            || state
                .providers
                .adapter(instance)
                .is_none_or(|current| !Arc::ptr_eq(&current, &adapter))
        {
            return Err(STALE.into());
        }
        // Include archived Sessions and other profiles pointing at the same native home.
        let existing: HashSet<_> = state
            .sessions
            .values()
            .filter_map(|session| {
                let summary = &session.summary;
                if summary.provider != family
                    || summary.provider_config_home.as_ref() != Some(&home_path)
                {
                    return None;
                }
                summary.provider_conversation_reference.as_deref()
            })
            .collect();
        let count = result.entries.len();
        result
            .entries
            .retain(|item| !existing.contains(item.conversation_id.as_str()));
        result.duplicates += count - result.entries.len();
        Ok(result)
    }
}

#[cfg(test)]
mod tests;
