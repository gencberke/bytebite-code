//! Copy a beta profile into a new native one. The beta's files are only read, so
//! it can be used again as it was. What is done in the copy stays there,
//! including its worktrees, Skills and sign-ins, so move it aside instead of
//! deleting it. No engine, provider or Git runs here.
use super::store;
use crate::{
    app_updates::CHANNEL,
    drafts::{DraftStore, attachments},
};
use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::path_spelling::canonical;
use bytebite_code_engine::{ProviderRegistry, profile_copy};
use bytebite_code_runtime::ExecutableSearch;
use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Value, json};
use std::{
    ffi::OsString,
    fs::{self, File},
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

/// Files that the history refers to by name. Provider profiles and the folders
/// of Sessions without a Project stay where they are, because the history and
/// the providers' own records name them by full path. The Skill library is
/// linked for the same reason. The old folder must therefore be kept. Remote
/// identity is bound to one app and is set up again.
const FOLDERS: [&str; 2] = ["attachments", "turn-checkpoints"];

/// Marks a stage as made by this command and is locked while one uses it.
const LEASE: &str = ".lease";

pub struct Source<'a> {
    /// The beta's application data folder.
    pub profile: &'a Path,
    /// WebKit's `localstorage.sqlite3`.
    pub interface: &'a Path,
}

#[derive(Debug, PartialEq)]
pub struct Copied {
    pub sessions: u32,
    pub turns: u32,
    /// Unsent drafts and messages whose delivery was never confirmed.
    pub drafts: usize,
    pub pending: usize,
    /// Interface records of paired computers. They need a new pairing.
    pub left_remote: usize,
    /// Those among them that hold a draft or an unconfirmed message.
    pub left_remote_drafts: usize,
    /// Attachments whose file the beta no longer has.
    pub missing_attachments: usize,
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn at(path: &Path) -> impl Fn(std::io::Error) -> String {
    move |error| format!("Cannot copy {}. {error}", path.display())
}

/// A private folder beside the destination. Its name is fixed, so the next run
/// finds what an interrupted one left and removes it before copying again.
struct Stage {
    path: PathBuf,
    held: Option<(File, File)>,
}

impl Stage {
    fn claim(parent: &Path) -> Result<Self, String> {
        let path = parent.join(format!(".{}.transfer", store::NAME));
        // Nothing may be readable by other users, not even for a moment.
        let folder = store::private_directory(&path)?;
        let marker = path.join(LEASE);
        let empty = fs::read_dir(&path).map_err(text)?.next().is_none();
        if !empty && !marker.symlink_metadata().is_ok_and(|entry| entry.is_file()) {
            return Err(format!(
                "{} holds files this command did not make. Move it away and try again.",
                path.display()
            ));
        }
        let lease = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&marker)
            .map_err(text)?;
        // A run that just ended may have removed the file this one opened.
        if lease.try_lock().is_err() || marker.symlink_metadata().is_err() {
            return Err("Another copy is still running. Try again when it ends.".into());
        }
        let stage = Self {
            path,
            held: Some((lease, folder)),
        };
        stage.clear().map_err(at(&stage.path))?;
        Ok(stage)
    }

    fn clear(&self) -> std::io::Result<()> {
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            if entry.file_name() == LEASE {
                continue;
            }
            if entry.file_type()?.is_dir() {
                fs::remove_dir_all(entry.path())?;
            } else {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // What cannot be removed now is removed by the next run.
        if self.held.is_some() && self.clear().is_ok() {
            let _ = fs::remove_file(self.path.join(LEASE));
            // An open folder cannot be removed on Windows.
            self.held = None;
            let _ = fs::remove_dir(&self.path);
        }
    }
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}

/// The files that make up one SQLite database, with what a write would change.
/// The shared memory file is rebuilt from the log and never needed.
fn database_files(path: &Path) -> Result<Vec<(&'static str, u64, SystemTime)>, String> {
    let mut files = Vec::new();
    for suffix in ["", "-wal", "-journal"] {
        let file = beside(path, suffix);
        match fs::symlink_metadata(&file) {
            Ok(entry) if entry.is_file() => {
                files.push((suffix, entry.len(), entry.modified().map_err(text)?));
            }
            Ok(_) => return Err(format!("{} is not a file.", file.display())),
            Err(error) if error.kind() == ErrorKind::NotFound && !suffix.is_empty() => {}
            Err(error) => return Err(at(&file)(error)),
        }
    }
    // SQLite deletes the log of an empty database, and it may be all that is left.
    if files[0].1 == 0 {
        return Err(format!("{} is empty. Nothing was changed.", path.display()));
    }
    Ok(files)
}

/// SQLite can write to a database it only reads, for example to recover it. It
/// therefore never opens the source, only this copy with its log.
fn copy_database(from: &Path, to: &Path) -> Result<Connection, String> {
    for (suffix, ..) in database_files(from)? {
        let file = beside(from, suffix);
        fs::copy(&file, beside(to, suffix)).map_err(at(&file))?;
    }
    let copy = Connection::open_with_flags(
        to,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(text)?;
    let state: String = copy
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(|error| format!("{} is damaged. {error}", from.display()))?;
    if state != "ok" {
        return Err(format!("{} is damaged. {state}", from.display()));
    }
    Ok(copy)
}

/// Whether the folder itself is there. A link could lead to any other files,
/// such as a provider's sign-in, and is refused.
fn own_folder(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(entry) if entry.is_dir() => Ok(true),
        Ok(_) => Err(format!(
            "{} is a link or a file. Put the folder itself there and try again.",
            path.display()
        )),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(at(path)(error)),
    }
}

fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    if !own_folder(from)? {
        return Ok(());
    }
    fs::create_dir(to).map_err(at(to))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // The copy must stay writable, or its own files could not be added or removed.
        let mode = fs::metadata(from).map_err(at(from))?.permissions().mode();
        fs::set_permissions(to, fs::Permissions::from_mode(mode | 0o700)).map_err(at(to))?;
    }
    for entry in fs::read_dir(from).map_err(at(from))? {
        let entry = entry.map_err(at(from))?;
        let path = entry.path();
        let kind = entry.file_type().map_err(at(&path))?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_folder(&path, &target)?;
        } else if kind.is_file() {
            fs::copy(&path, target).map_err(at(&path))?;
        } else {
            return Err(format!(
                "{} is neither a file nor a folder.",
                path.display()
            ));
        }
    }
    Ok(())
}

/// Only the files the app reads as scenes. It passes over everything else.
fn copy_scenes(from: &Path, to: &Path) -> Result<(), String> {
    if !own_folder(from)? {
        return Ok(());
    }
    fs::create_dir(to).map_err(at(to))?;
    for entry in fs::read_dir(from).map_err(at(from))? {
        let entry = entry.map_err(at(from))?;
        let path = entry.path();
        let name = entry.file_name();
        let scene = name
            .to_str()
            .is_some_and(|name| !name.starts_with('.') && name.ends_with(".json"));
        if scene && entry.file_type().map_err(at(&path))?.is_file() {
            fs::copy(&path, to.join(name)).map_err(at(&path))?;
        }
    }
    Ok(())
}

/// What the beta's web view kept.
#[derive(Default)]
struct Interface {
    /// The export that the composer import reads, without paired computers.
    items: Map<String, Value>,
    left_remote: usize,
    left_remote_drafts: usize,
}

fn interface(path: &Path, stage: &Path) -> Result<Interface, String> {
    let file = stage.join("interface.sqlite3");
    let read = read_interface(path, &file);
    // It holds everything the web view kept, also what is left out.
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let _ = fs::remove_file(beside(&file, suffix));
    }
    let read = read?;
    // The beta saves this at every start. Another origin has its own file.
    if !read.items.contains_key("sphyrna.windowLayout.v1.sidebar") {
        return Err(format!(
            "{} does not belong to ByteBite Code. Nothing was copied.",
            path.display()
        ));
    }
    Ok(read)
}

fn read_interface(path: &Path, file: &Path) -> Result<Interface, String> {
    let copy = copy_database(path, file)?;
    let mut rows = copy
        .prepare("SELECT key,value FROM ItemTable")
        .map_err(text)?;
    let mut found = Interface::default();
    let mut rows = rows.query([]).map_err(text)?;
    while let Some(row) = rows.next().map_err(text)? {
        let key: String = row.get(0).map_err(text)?;
        if key.starts_with("bytebite.remote.") {
            found.left_remote += 1;
            let unsent = [
                "composerDraft.v",
                "composerDrafts.v",
                "composerPending.v",
                "composerReviewComments.v",
            ];
            found.left_remote_drafts += usize::from(unsent.iter().any(|k| key.contains(k)));
            continue;
        }
        let value: Vec<u8> = row.get(1).map_err(text)?;
        let units: Vec<u16> = value
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        let value = String::from_utf16(&units).map_err(text)?;
        found.items.insert(key, value.into());
    }
    Ok(found)
}

/// Saved attachments without a file. Each file is named after its attachment.
fn missing_attachments(history: &Connection, folder: &Path) -> Result<usize, String> {
    let mut names = Vec::new();
    if folder.is_dir() {
        for entry in fs::read_dir(folder).map_err(at(folder))? {
            names.push(entry.map_err(at(folder))?.file_name());
        }
    }
    let mut ids = history
        .prepare("SELECT id FROM message_attachments")
        .map_err(text)?;
    let mut missing = 0;
    for id in ids
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(text)?
    {
        let id = id.map_err(text)?;
        let saved = |name: &OsString| name.as_encoded_bytes().starts_with(id.as_bytes());
        missing += usize::from(!names.iter().any(saved));
    }
    Ok(missing)
}

/// Write the copy out before its name appears, so a power loss cannot leave a
/// published profile with missing contents.
#[cfg(target_os = "linux")]
fn settle(directory: &Path) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    let folder = File::open(directory)?;
    // SAFETY: the descriptor belongs to the open folder for the whole call.
    if unsafe { libc::syncfs(folder.as_raw_fd()) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(not(target_os = "linux"))]
fn settle(directory: &Path) -> std::io::Result<()> {
    hand_over(directory)?;
    // On macOS the files have only reached the drive. This empties its cache once.
    File::options()
        .write(true)
        .open(directory.join("history.sqlite3"))?
        .sync_all()
}

#[cfg(not(target_os = "linux"))]
fn hand_over(directory: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            hand_over(&entry.path())?;
        } else if kind.is_file() {
            #[cfg(unix)]
            hand_over_file(&File::open(entry.path())?)?;
            // Windows needs a writable handle, which a read-only file refuses.
            #[cfg(windows)]
            if !entry.metadata()?.permissions().readonly() {
                File::options().write(true).open(entry.path())?.sync_all()?;
            }
        }
    }
    #[cfg(unix)]
    hand_over_file(&File::open(directory)?)?;
    Ok(())
}

#[cfg(all(unix, not(target_os = "linux")))]
fn hand_over_file(file: &File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    // SAFETY: the descriptor belongs to the open file for the whole call.
    if unsafe { libc::fsync(file.as_raw_fd()) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// Build the whole profile aside and publish it in one rename. `destination`
/// must not exist yet. With `beside`, the beta stays in use, so nothing in the
/// copy may act on shared work by itself.
pub fn copy(source: &Source, destination: &Path, beside: bool) -> Result<Copied, String> {
    let destination = std::path::absolute(destination).map_err(text)?;
    if destination.file_name() != Some(store::NAME.as_ref()) {
        return Err(format!("The new folder must be named {}.", store::NAME));
    }
    let parent = destination.parent().ok_or("Missing destination parent.")?;
    let parent = canonical(parent).map_err(at(parent))?;
    let profile = canonical(source.profile).map_err(at(source.profile))?;
    if parent.starts_with(&profile) {
        return Err("The new folder cannot be inside the old one.".into());
    }
    let destination = parent.join(store::NAME);
    let free = || {
        if destination.symlink_metadata().is_ok() {
            return Err(format!("{} already exists.", destination.display()));
        }
        Ok(())
    };
    // Claimed first, so a run also removes what a killed one left behind after
    // it had published its copy.
    let stage = Stage::claim(&parent)?;
    free()?;
    // From here on the beta cannot start, so all its files are from one moment.
    let _source = profile_copy::lock_source(&profile)?;
    let interface_files = database_files(source.interface)?;
    let staged = stage.path.join(store::NAME);
    let copied = {
        let (directory, _owner) = store::acquire(&staged)?;
        let history = copy_database(
            &profile.join("history.sqlite3"),
            &directory.join("history.sqlite3"),
        )?;
        let count = |query: &str| {
            history
                .query_row(query, [], |row| row.get::<_, u32>(0))
                .map_err(text)
        };
        if count("SELECT count(*) FROM owned_runtimes")? > 0 {
            return Err(
                "An agent was not closed. Open ByteBite Code, quit it and try again.".into(),
            );
        }
        let saved = (
            count("SELECT count(*) FROM sessions")?,
            count("SELECT count(*) FROM paging_turns")?,
        );
        for name in FOLDERS {
            copy_folder(&profile.join(name), &directory.join(name))?;
        }
        let missing_attachments = missing_attachments(&history, &directory.join("attachments"))?;
        copy_scenes(&profile.join("scenes"), &directory.join("scenes"))?;
        profile_copy::link_skills(&profile, &directory)?;
        let interface = interface(source.interface, &stage.path)?;
        // The beta keeps this choice in its web view, this app in the history.
        if let Some(channel) = interface.items.get(CHANNEL) {
            history
                .execute(
                    "INSERT OR IGNORE INTO settings(key,value) VALUES(?1,?2)",
                    [CHANNEL, &channel.to_string()],
                )
                .map_err(text)?;
        }
        drop(history);
        let export =
            json!({"version":1,"transferId":"beta-profile","localStorage":interface.items});
        let drafts = DraftStore::open(&directory)?;
        drafts.import_beta_profile(&export.to_string(), &[])?;
        drafts.seed_local_preferences(&directory)?;
        // One record can hold several drafts or messages. Count what arrived.
        let (unsent, pending) = drafts.unsent()?;
        drop(drafts);
        // Only the names of built-in providers are compared here.
        let providers = ProviderRegistry::new(
            "default",
            Arc::new(CodexProvider::installed(ExecutableSearch::environment())),
        )?;
        let opened = profile_copy::open(
            &directory,
            &attachments::retained(&directory)?,
            &providers,
            beside,
        )
        .map_err(|error| format!("The copy could not be opened. {error}"))?;
        if opened != saved {
            return Err("The copy does not have all Sessions and Turns.".into());
        }
        Copied {
            sessions: opened.0,
            turns: opened.1,
            drafts: unsent,
            pending,
            left_remote: interface.left_remote,
            left_remote_drafts: interface.left_remote_drafts,
            missing_attachments,
        }
    };
    // The web view is a separate process and has no lock to hold.
    if database_files(source.interface)? != interface_files {
        return Err("ByteBite Code was still saving. Wait a moment and try again.".into());
    }
    settle(&staged).map_err(at(&staged))?;
    free()?;
    fs::rename(&staged, &destination).map_err(text)?;
    // The copy is complete either way. This only keeps its new name after a power loss.
    #[cfg(unix)]
    let _ = File::open(&parent).and_then(|folder| folder.sync_all());
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use bytebite_code_contracts::Command;
    use bytebite_code_engine::Engine;
    use bytebite_code_provider::{
        Provider, ProviderDescriptor, ProviderRuntime, RuntimeLaunch,
        protocol::{Outcome, ProviderEvent},
    };
    use bytebite_code_provider_test_support::execution::scripted_runtime;
    use std::collections::HashSet;
    use tokio::sync::mpsc::UnboundedSender;

    struct Peer;

    #[async_trait]
    impl Provider for Peer {
        fn for_turn(&self) -> Arc<dyn Provider> {
            Arc::new(Peer)
        }

        fn descriptor(&self) -> ProviderDescriptor {
            ProviderDescriptor {
                name: "Local peer".into(),
                requires_setup: false,
                runtime_mode: "manual".into(),
                capabilities: Default::default(),
            }
        }

        async fn open_runtime(
            &self,
            launch: RuntimeLaunch,
            _: &UnboundedSender<ProviderEvent>,
        ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
            Ok(scripted_runtime(launch, |_, _, events| async move {
                events
                    .send(ProviderEvent::Terminal {
                        outcome: Outcome::Completed,
                    })
                    .map_err(text)
            }))
        }
    }

    fn start(profile: &Path) -> Engine {
        Engine::open_with_managed_drafts(
            profile.parent().unwrap().into(),
            ProviderRegistry::new("default", Arc::new(Peer)).unwrap(),
            profile.into(),
            None,
            &HashSet::new(),
        )
    }

    fn source<'a>((profile, interface): &'a (PathBuf, PathBuf)) -> Source<'a> {
        Source { profile, interface }
    }

    /// A profile the engine made itself: one Session stopped at a limit that is
    /// armed to resume, and one whose worktree was still being made.
    fn beta(root: &Path) -> (PathBuf, PathBuf) {
        let profile = canonical(root).unwrap().join("dev.bytebite.code");
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let ids: Vec<String> = runtime.block_on(async {
            let engine = start(&profile);
            let ids = ["one", "two"].map(|name| {
                let receipt = engine.dispatch(Command::StartSession {
                    command_id: name.into(),
                    text: name.into(),
                    expected_draft_revision: None,
                });
                assert!(receipt.accepted, "{:?}", receipt.error);
                receipt.session_id.unwrap()
            });
            engine.shutdown().await;
            ids.into()
        });
        // Also joins the workers that still hold the history.
        drop(runtime);
        fs::create_dir_all(profile.join("attachments/one")).unwrap();
        fs::write(profile.join("attachments/one/file"), b"kept").unwrap();
        fs::write(profile.join("remote-host.json"), b"identity").unwrap();
        fs::create_dir(profile.join("scenes")).unwrap();
        fs::write(profile.join("scenes/mine.json"), b"{}").unwrap();
        fs::write(profile.join("scenes/notes.txt"), b"no").unwrap();
        fs::create_dir_all(profile.join("skills/tidy")).unwrap();
        fs::write(profile.join("skills/tidy/SKILL.md"), b"# Tidy").unwrap();
        let db = Connection::open(profile.join("history.sqlite3")).unwrap();
        db.execute_batch(
            "INSERT INTO settings VALUES('appearance','{}'),('general.autoResumeLimited','true'),
              ('general.autoContinue','true'),('general.archiveAfterInactiveDays','14'),('general.deleteAfterArchivedDays','3');",
        )
        .unwrap();
        for (id, field, value) in [
            (
                &ids[0],
                "$.limit",
                json!({"turnId":"t","resetsAtMs":9e15,"autoResumeAtMs":9e15}),
            ),
            (
                &ids[1],
                "$.worktree",
                json!({"path":"/nowhere/tree","name":"tree","commonDir":"/nowhere/.git",
                    "checkoutFolder":"/nowhere","state":"provisioning",
                    "provenance":{"kind":"created","base":"main","baseCommit":"0","branch":"b"}}),
            ),
        ] {
            let changed = db
                .execute(
                    "UPDATE sessions SET payload=json_set(payload,?2,json(?3)) WHERE id=?1",
                    [id.as_str(), field, &value.to_string()],
                )
                .unwrap();
            assert_eq!(changed, 1);
        }
        let interface = root.join("localstorage.sqlite3");
        let web = Connection::open(&interface).unwrap();
        web.execute_batch("CREATE TABLE ItemTable(key TEXT UNIQUE,value BLOB NOT NULL)")
            .unwrap();
        let draft = format!(
            "sphyrna.composerDraft.v2:{}",
            crate::drafts::session_key("a")
        );
        for (key, value) in [
            (draft.as_str(), "yarım kalan taslak"),
            ("sphyrna.windowLayout.v1.sidebar", "300"),
            ("bytebite.remote.sidebar.other", "{}"),
        ] {
            let blob: Vec<u8> = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
            web.execute(
                "INSERT INTO ItemTable VALUES(?,?)",
                rusqlite::params![key, blob],
            )
            .unwrap();
        }
        (profile, interface)
    }

    /// Every file of a profile with its contents.
    fn contents(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut files = Vec::new();
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files.extend(contents(&path));
            } else {
                files.push((path.clone(), fs::read(path).unwrap()));
            }
        }
        files.sort();
        files
    }

    fn one(history: &Connection, query: &str) -> Option<String> {
        history.query_row(query, [], |row| row.get(0)).unwrap()
    }

    #[test]
    fn a_beta_profile_is_copied_whole_and_only_read() {
        let root = tempfile::tempdir().unwrap();
        let beta = beta(root.path());
        let before = contents(&beta.0);
        for (name, beside) in [("beside", true), ("replacing", false)] {
            let destination = root.path().join(name).join(store::NAME);
            fs::create_dir(destination.parent().unwrap()).unwrap();
            let copied = copy(&source(&beta), &destination, beside).unwrap();
            assert_eq!(
                (copied.sessions, copied.turns, copied.drafts, copied.pending),
                (2, 2, 1, 0)
            );
            assert_eq!((copied.left_remote, copied.left_remote_drafts), (1, 0));
            let read = |file: &str| fs::read(destination.join(file)).unwrap();
            assert_eq!(read("attachments/one/file"), b"kept");
            assert_eq!(read("scenes/mine.json"), b"{}");
            assert_eq!(read("skills/tidy/SKILL.md"), b"# Tidy");
            assert!(!destination.join("scenes/notes.txt").exists());
            assert!(!destination.join("remote-host.json").exists());
            // The harnesses name this folder, so both apps must show one Skill.
            assert_eq!(
                canonical(destination.join("skills/tidy")).unwrap(),
                beta.0.join("skills/tidy")
            );

            let history = Connection::open(destination.join("history.sqlite3")).unwrap();
            let automatic = "SELECT count(*)||'' FROM settings WHERE key IN
                ('general.autoResumeLimited','general.autoContinue','general.archiveAfterInactiveDays',
                 'general.deleteAfterArchivedDays')";
            let kept = if beside { "0" } else { "4" };
            assert_eq!(one(&history, automatic).unwrap(), kept);
            let limit = |field: &str| {
                one(
                    &history,
                    &format!(
                        "SELECT json_extract(payload,'$.limit.{field}')||'' FROM sessions
                         WHERE json_extract(payload,'$.limit') IS NOT NULL"
                    ),
                )
            };
            let compaction = one(
                &history,
                "SELECT (SELECT value FROM settings WHERE key='general.idleCompaction')",
            );
            assert_eq!(compaction.as_deref(), beside.then_some(r#""off""#));
            assert_eq!(limit("autoResumeAtMs").is_none(), beside);
            assert!(limit("resetsAtMs").is_some(), "the limit itself stays");
            let worktree = one(
                &history,
                "SELECT json_extract(payload,'$.worktree.state') FROM sessions
                 WHERE json_extract(payload,'$.worktree') IS NOT NULL",
            );
            let state = if beside { "notCreated" } else { "provisioning" };
            assert_eq!(worktree.unwrap(), state);
            drop(history);

            {
                let (directory, _owner) = store::acquire(&destination).unwrap();
                let drafts = DraftStore::open(&directory).unwrap();
                let draft = drafts.load(crate::drafts::LOCAL, &crate::drafts::session_key("a"));
                assert_eq!(draft.unwrap().text, "yarım kalan taslak");
            }
            assert!(copy(&source(&beta), &destination, beside).is_err());
            let engine = start(&destination);
            let settings = engine.read_settings().unwrap();
            assert!(settings.settings.iter().any(|s| s.key == "appearance"));
        }
        assert_eq!(contents(&beta.0), before, "the beta keeps every byte");
    }

    #[test]
    fn nothing_is_published_while_the_beta_runs_or_when_the_copy_would_not_open() {
        let root = tempfile::tempdir().unwrap();
        let beta = beta(root.path());
        let destination = root.path().join(store::NAME);
        let refused = || {
            let error = copy(&source(&beta), &destination, true).unwrap_err();
            assert!(!destination.exists());
            // Only the two inputs are left beside each other.
            assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
            error
        };
        let engine = start(&beta.0);
        assert!(refused().contains("Quit ByteBite Code"));
        drop(engine);
        // A startup worker can keep the engine for a moment longer.
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while profile_copy::lock_source(&beta.0).is_err() {
            assert!(std::time::Instant::now() < limit);
            std::thread::yield_now();
        }

        let history = Connection::open(beta.0.join("history.sqlite3")).unwrap();
        for (damage, repair, reason) in [
            (
                "INSERT INTO owned_runtimes(id,token) VALUES('r','t')",
                "DELETE FROM owned_runtimes",
                "was not closed",
            ),
            (
                "PRAGMA user_version=99",
                "PRAGMA user_version=17",
                "newer than supported",
            ),
            (
                "UPDATE sessions SET payload=json_set(payload,'$.pendingRequests',7)",
                "UPDATE sessions SET payload=json_set(payload,'$.pendingRequests',0)",
                "pending counts",
            ),
        ] {
            history.execute_batch(damage).unwrap();
            let error = refused();
            assert!(error.contains(reason), "{error}");
            history.execute_batch(repair).unwrap();
        }
        let web = Connection::open(&beta.1).unwrap();
        web.execute(
            "INSERT INTO ItemTable VALUES('sphyrna.composerPending.v1:broken',x'5b00')",
            [],
        )
        .unwrap();
        refused();
        web.execute("DELETE FROM ItemTable WHERE value=x'5b00'", [])
            .unwrap();
        drop((history, web));
        copy(&source(&beta), &destination, true).unwrap();
    }

    #[test]
    fn the_web_storage_of_another_app_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let beta = beta(root.path());
        let web = Connection::open(&beta.1).unwrap();
        web.execute("DELETE FROM ItemTable WHERE key LIKE 'sphyrna.window%'", [])
            .unwrap();
        drop(web);
        let destination = root.path().join(store::NAME);
        let error = copy(&source(&beta), &destination, true).unwrap_err();
        assert!(error.contains("does not belong"), "{error}");
        assert!(!destination.exists());
    }

    #[test]
    fn a_damaged_beta_keeps_its_recovery_log() {
        let root = tempfile::tempdir().unwrap();
        let beta = beta(root.path());
        fs::write(beta.0.join("history.sqlite3"), b"").unwrap();
        fs::write(beta.0.join("history.sqlite3-wal"), b"all that is left").unwrap();
        let before = contents(&beta.0);
        let destination = root.path().join(store::NAME);
        assert!(copy(&source(&beta), &destination, false).is_err());
        assert_eq!(contents(&beta.0), before);
        assert!(!destination.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_folder_is_refused_and_brings_nothing_along() {
        let root = tempfile::tempdir().unwrap();
        let beta = beta(root.path());
        let secrets = tempfile::tempdir().unwrap();
        fs::write(secrets.path().join("auth.json"), b"secret").unwrap();
        let destination = root.path().join(store::NAME);
        for name in ["scenes", "attachments", "skills"] {
            let folder = beta.0.join(name);
            let aside = beta.0.join("aside");
            fs::rename(&folder, &aside).unwrap();
            std::os::unix::fs::symlink(secrets.path(), &folder).unwrap();
            assert!(copy(&source(&beta), &destination, true).is_err());
            assert!(!destination.exists());
            fs::remove_file(&folder).unwrap();
            fs::rename(&aside, &folder).unwrap();
        }
        copy(&source(&beta), &destination, true).unwrap();
    }

    #[test]
    fn an_interrupted_copy_is_private_and_the_next_one_removes_it() {
        let root = tempfile::tempdir().unwrap();
        let beta = beta(root.path());
        let destination = root.path().join(store::NAME);
        let mut stage = Stage::claim(&canonical(root.path()).unwrap()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&stage.path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        fs::create_dir(stage.path.join(store::NAME)).unwrap();
        fs::write(
            stage.path.join(store::NAME).join("history.sqlite3"),
            b"half",
        )
        .unwrap();
        assert!(copy(&source(&beta), &destination, true).is_err());
        assert!(stage.path.join(store::NAME).exists(), "it is still in use");
        // A killed process releases its lock but cleans nothing up.
        stage.held = None;
        drop(stage);
        copy(&source(&beta), &destination, true).unwrap();
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 3);
    }
}
