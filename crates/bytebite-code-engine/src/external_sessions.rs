//! Project-scoped import review and admission. The adapter, not the renderer,
//! determines where to look and how to decode one provider's history.
mod discovery;
mod refresh;

use super::{Engine, directory_identity, model_modes, now};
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

use bytebite_code_contracts::path_spelling::same_path as matches_project;
use bytebite_code_contracts::{CommandReceipt, ExternalOrigin, ExternalSession, ExternalSessions};
use bytebite_code_provider::external_history::ExternalHistory;
use sha2::{Digest, Sha256};
mod admission;

// A duplicate or partial scan can make an otherwise resumable transcript
// read-only. Retain existing resumable revisions for already imported sessions.
fn read_only_revision(revision: &str) -> String {
    format!("{:x}", Sha256::digest(format!("read-only:{revision}")))
}

#[derive(Default)]
struct Scan<'a> {
    scope: String,
    native: Option<String>,
    ambiguous: bool,
    wanted: Option<&'a str>,
    selected: Option<(ExternalHistory, Candidate)>,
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

impl Budget {
    fn probe(
        &mut self,
        file: &mut File,
        reader: &HistoryReader,
        project: &Path,
        stem: &str,
        native: Option<&str>,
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
        let mut identified = native.is_none();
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
            let Ok(header) = (reader.header)(&line, stem) else {
                break;
            };
            if let (Some(wanted), Some(id)) = (native, header.conversation_id) {
                if id.trim() != wanted {
                    result = Ok(false);
                    break;
                }
                identified = true;
            }
            if let Some(cwd) = header.workspace {
                // Never follow an arbitrary path provided by a transcript.
                let belongs = matches_project(Path::new(&cwd), project);
                result = Ok(belongs);
                if !belongs {
                    break;
                }
            }
            // A preview needs only the folder. Refresh also tries to
            // identify the conversation, falling back to a full read if
            // a matching folder has no ID within the header budget.
            if identified && result.is_ok() {
                break;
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
        candidate: &Candidate,
        scope: &str,
        native: Option<&str>,
    ) -> Result<Option<(ExternalSession, ExternalHistory)>, WorkspaceEntryError> {
        let mut entry = home.entry(&candidate.path, false)?;
        if entry.revision != candidate.revision {
            return Err(WorkspaceEntryError::Changed);
        }
        let stem = candidate
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or(WorkspaceEntryError::Io)?;
        if !self.probe(&mut entry.file, reader, project, stem, native)? {
            return Ok(None);
        }
        // A single oversized history does not exhaust the budget for
        // other candidates that could still fit.
        if candidate.size > self.remaining {
            return Err(WorkspaceEntryError::Limit);
        }
        self.files -= 1;
        self.remaining -= candidate.size;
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
        // A provider may keep its own transcript after ByteBite discards
        // the chat. Do not offer to re-import the private context.
        if history
            .messages
            .iter()
            .find(|m| m.author == Author::User)
            .is_some_and(|m| {
                m.text
                    .strip_prefix(super::side_chat::ROLE)
                    .is_some_and(|body| body.starts_with("\n\nRecent main messages (quoted JSON):"))
            })
        {
            return Ok(None);
        }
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
        let revision = format!(
            "{:x}",
            Sha256::digest(format!(
                "{scope}:{:?}:{:?}",
                candidate.path, candidate.revision
            ))
        );
        Ok(Some((
            ExternalSession {
                revision,
                resumable: reader.layout
                    == bytebite_code_provider::external_history::TranscriptLayout::Codex
                    && history.settled
                    && uuid::Uuid::parse_str(&history.conversation_id).is_ok(),
                conversation_id: history.conversation_id.clone(),
                title: if title.is_empty() {
                    "Imported Session".into()
                } else {
                    title
                },
                modified_ms: candidate.modified_ms,
                messages: history.messages.len(),
                omitted: history.omitted,
            },
            history,
        )))
    }

    fn summarize(
        &mut self,
        home: &OpenWorkspace,
        project: &Path,
        reader: &HistoryReader,
        found: discovery::Discovery,
        scan: &mut Scan,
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
            match self.inspect(
                home,
                project,
                reader,
                &candidate,
                &scan.scope,
                scan.native.as_deref(),
            ) {
                Ok(None) => {}
                Ok(Some((entry, history))) if seen.insert(entry.conversation_id.clone()) => {
                    // Capture at most one candidate during the bounded scan. The
                    // final access mode is known only after the last file.
                    if scan.wanted.is_some_and(|wanted| {
                        wanted == entry.revision || wanted == read_only_revision(&entry.revision)
                    }) || scan.native.as_ref() == Some(&entry.conversation_id)
                    {
                        scan.selected = Some((history, candidate));
                    }
                    result.entries.push(entry)
                }
                Ok(Some((duplicate, _))) => {
                    scan.ambiguous |= scan.native.as_ref() == Some(&duplicate.conversation_id);
                    result.duplicates += 1;
                    if let Some(entry) = result
                        .entries
                        .iter_mut()
                        .find(|entry| entry.conversation_id == duplicate.conversation_id)
                    {
                        entry.resumable = false;
                    }
                }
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

struct Admission<'a> {
    command_id: &'a str,
    cancelled: &'a dyn Fn() -> bool,
}

pub(super) struct RemoteReview<'a> {
    pub session_id: &'a str,
    pub home: &'a Path,
    pub current: &'a dyn Fn(&super::State) -> bool,
    // A saved import remains replayable even after another Session was deleted.
    pub allow_create: &'a dyn Fn(&super::State) -> bool,
}

impl Engine {
    /// Called only by an explicit import review. Blocking filesystem reads
    /// run outside the engine lock. Never probes a CLI or sends a command.
    pub fn preview_external_sessions(
        &self,
        project_id: &str,
        instance: &str,
    ) -> Result<ExternalSessions, String> {
        self.preview_external_if(project_id, instance, None)
    }

    pub(super) fn preview_external_if(
        &self,
        project_id: &str,
        instance: &str,
        review: Option<&RemoteReview<'_>>,
    ) -> Result<ExternalSessions, String> {
        self.scan_external(project_id, instance, None, None, None, review)
            .map(|(preview, _)| preview)
    }

    fn scan_external(
        &self,
        project_id: &str,
        instance: &str,
        revision: Option<&str>,
        import: Option<Admission<'_>>,
        mut refresh: Option<&mut refresh::Refresh<'_>>,
        review: Option<&RemoteReview<'_>>,
    ) -> Result<(ExternalSessions, Option<std::path::PathBuf>), String> {
        let (epoch, project, adapter, binding, history_revision, saved_home) = {
            let state = self.0.lock_state()?;
            if review.is_some_and(|r| !(r.current)(&state)) {
                return Err(STALE.into());
            }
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
                state.providers.history_revisions.get(instance).cloned(),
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
        if review.is_some_and(|r| r.home != home_path)
            || saved_home.as_ref().is_some_and(|p| *p != home_path)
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
        let workspace_id = workspace.identity().map_err(|_| STALE)?;
        let home_id = home.identity().map_err(|_| STALE)?;
        let history_binding = history_revision.or_else(|| binding.clone());
        let mut scan = Scan {
            scope: format!(
                "{project_id:?}:{project:?}:{workspace_id:?}:{instance:?}:{history_binding:?}:{home_path:?}:{home_id:?}"
            ),
            native: refresh.as_ref().map(|target| target.native.clone()),
            ambiguous: false,
            wanted: revision,
            selected: None,
        };
        let mut result = budget.summarize(&home, project_root, &reader, found, &mut scan);
        for entry in &mut result.entries {
            entry.resumable &= !result.partial;
            if !entry.resumable {
                entry.revision = read_only_revision(&entry.revision);
            }
        }
        if let Some(revision) = revision
            && !result.entries.iter().any(|e| e.revision == revision)
        {
            return Err(STALE.into());
        }
        let updates = if let Some(target) = refresh.as_deref() {
            if result.partial || scan.ambiguous {
                return Err("Incomplete or ambiguous history. No messages were added.".into());
            }
            let (history, _) = scan
                .selected
                .as_mut()
                .ok_or("No matching local conversation in the last 30 days.")?;
            let entry = result
                .entries
                .iter()
                .find(|e| e.conversation_id == target.native)
                .ok_or(STALE)?;
            Some(target.prepare(entry, history, &home_path, &project, &family)?)
        } else {
            None
        };
        workspace.verify().map_err(|_| STALE)?;
        home.verify().map_err(|_| STALE)?;
        if adapter.configuration_directory(project_root).as_ref() != Some(&home_path)
            || saved_home
                .as_deref()
                .is_some_and(|p| !directory_identity::directory_unchanged(p))
        {
            return Err(STALE.into());
        }
        if revision.is_some() || refresh.is_some() {
            let (_, candidate) = scan.selected.as_ref().ok_or(STALE)?;
            if home
                .entry(&candidate.path, false)
                .map_err(|_| STALE)?
                .revision
                != candidate.revision
            {
                return Err(STALE.into());
            }
        }
        let mut state = self.0.lock_state()?;
        if review.is_some_and(|r| !(r.current)(&state))
            || state.epoch != epoch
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
        if let (Some(target), Some((changes, added))) = (refresh.as_mut(), updates) {
            target.check(&state)?;
            if !changes.is_empty() && !self.transition(&mut state, changes, None, true) {
                return Err("Could not save local messages.".into());
            }
            target.added = added;
            return Ok((result, None));
        }
        if revision.is_some() && import.is_none() {
            let (_, candidate) = scan.selected.ok_or(STALE)?;
            return Ok((result, Some(home_path.join(candidate.path))));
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
                summary
                    .provider_conversation_reference
                    .as_deref()
                    .or_else(|| {
                        summary
                            .external_origin
                            .as_ref()
                            .map(|origin| origin.conversation_id.as_str())
                    })
            })
            .collect();
        let count = result.entries.len();
        result
            .entries
            .retain(|item| !existing.contains(item.conversation_id.as_str()));
        result.duplicates += count - result.entries.len();
        if let Some(Admission {
            command_id,
            cancelled,
        }) = import
        {
            let (history, _) = scan.selected.ok_or(STALE)?;
            let entry = result
                .entries
                .iter()
                .find(|item| Some(item.revision.as_str()) == revision)
                .ok_or(STALE)?;
            let mut changes = admission::history_changes(
                entry, history, project_id, project, instance, family, home_path,
            )?;
            let Some(bytebite_code_contracts::EntityUpdate::SessionChanged { session }) =
                changes.first_mut()
            else {
                return Err(STALE.into());
            };
            if session.continuation_unavailable_reason.is_none() {
                if let Some(review) = review {
                    let source = &state.sessions.get(review.session_id).ok_or(STALE)?.summary;
                    session.next_work_modes = source.next_work_modes.clone();
                    session.next_model_selection = Some(model_modes::next_session(&state, source));
                } else {
                    session.next_model_selection = state
                        .draft
                        .as_ref()
                        .filter(|draft| {
                            draft.provider_instance == instance
                                && draft.project_id.as_deref() == Some(project_id)
                        })
                        .and_then(|draft| {
                            let selection = draft.selection.as_ref()?;
                            let listed = draft.availability.as_ref().and_then(|availability| {
                                availability.models.iter().find(|m| m.id == selection.model)
                            });
                            Some(model_modes::for_new_session(selection, listed))
                        });
                }
            }
            if state.closing || Self::storage_failed(&state) {
                return Err("History is unavailable".into());
            }
            let receipt = CommandReceipt {
                command_id: command_id.into(),
                session_id: Some(session.id.clone()),
                accepted: true,
                project_id: Some(project_id.into()),
                turn_id: None,
                error: None,
                provider_profile_id: None,
                archive_blocker: None,
                refusal: None,
            };
            if cancelled()
                || review.is_some_and(|r| !(r.allow_create)(&state) || !(r.current)(&state))
            {
                return Err(STALE.into());
            }
            if !self.transition(&mut state, changes, Some(&receipt), true) {
                return Err("Could not save the imported session".into());
            }
        }
        Ok((result, None))
    }

    pub fn import_external_session(
        &self,
        project_id: &str,
        instance: &str,
        revision: &str,
    ) -> Result<String, String> {
        self.import_external_session_until_cancelled(project_id, instance, revision, &|| false)
    }

    /// This predicate is polled while holding the admission lock. It must
    /// only read a cancellation flag or deadline and never call the engine.
    pub fn import_external_session_until_cancelled(
        &self,
        project_id: &str,
        instance: &str,
        revision: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        self.import_external_if(project_id, instance, revision, None, cancelled)
    }

    pub(super) fn import_external_if(
        &self,
        project_id: &str,
        instance: &str,
        revision: &str,
        review: Option<&RemoteReview<'_>>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        if revision.len() != 64 || !revision.bytes().all(|ch| ch.is_ascii_hexdigit()) {
            return Err(STALE.into());
        }
        let command_id = format!("import:{revision}");
        let saved = || -> Result<Option<String>, String> {
            let state = self.0.lock_state()?;
            if review.is_some_and(|r| !(r.current)(&state)) {
                return Err(STALE.into());
            }
            let receipt = state
                .store
                .as_ref()
                .ok_or("History is unavailable")?
                .receipt(&command_id)?;
            Ok(receipt.and_then(|r| r.session_id).filter(|id| {
                state.sessions.get(id).is_some_and(|s| {
                    s.summary.project_id.as_deref() == Some(project_id)
                        && s.summary.provider_instance == instance
                })
            }))
        };
        if let Some(id) = saved()? {
            return Ok(id);
        }
        if cancelled() {
            return Err(STALE.into());
        }
        let outcome = self.scan_external(
            project_id,
            instance,
            Some(revision),
            Some(Admission {
                command_id: &command_id,
                cancelled,
            }),
            None,
            review,
        );
        if let Some(id) = saved()? {
            return Ok(id);
        }
        outcome?;
        Err(STALE.into())
    }

    pub(super) fn verify_external(
        &self,
        project: &str,
        instance: &str,
        origin: &ExternalOrigin,
    ) -> Option<std::path::PathBuf> {
        if !origin.resumable {
            return None;
        }
        let (scan, path) = self
            .scan_external(project, instance, Some(&origin.revision), None, None, None)
            .ok()?;
        path.filter(|_| {
            scan.entries.iter().any(|entry| {
                entry.resumable
                    && entry.revision == origin.revision
                    && entry.conversation_id == origin.conversation_id
            })
        })
    }
}

#[cfg(test)]
mod tests;
