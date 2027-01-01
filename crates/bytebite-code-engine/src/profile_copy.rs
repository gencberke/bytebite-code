//! What copying a whole profile needs from the engine: the lock that keeps its
//! owner out, and a start on the copy that runs no provider, Git or timer.
use super::{
    HistoryStore, ProviderRegistry, background_task_store, delegated_tasks, history_recovery,
    history_store, now, provider_profiles, restart_continuation,
};
use bytebite_code_checkpoint::folder_link;
use bytebite_code_contracts::{
    ARCHIVE_RETENTION_SETTING_KEY, AUTO_RESUME_LIMITED_SETTING_KEY, IDLE_COMPACTION_SETTING_KEY,
    INACTIVITY_ARCHIVE_SETTING_KEY, path_spelling,
};
use rusqlite::{Connection, params};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::ErrorKind,
    path::Path,
};

/// Saved in a copy whose original stays in use. Each app only knows its own
/// Sessions, so neither can tell that the other works in a shared worktree.
pub(super) const BESIDE_SETTING_KEY: &str = "bytebite-code.copiedBeside";

/// Held while a profile is copied. No engine can open its history meanwhile.
pub struct SourceLock {
    _file: File,
}

/// Take the lock an engine holds on its own history. Nothing is created,
/// written or opened with SQLite.
pub fn lock_source(directory: &Path) -> Result<SourceLock, String> {
    let path = directory.join("history.sqlite3");
    let unreadable = |error: std::io::Error| format!("Cannot open {}. {error}", path.display());
    if !fs::symlink_metadata(&path).map_err(unreadable)?.is_file() {
        return Err(format!("{} is not a file.", path.display()));
    }
    let mut options = OpenOptions::new();
    // An exclusive lock needs a writable handle.
    options.read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let file = options.open(&path).map_err(unreadable)?;
    history_store::lock_owner(&file)
        .map_err(|error| format!("Quit ByteBite Code and try again. {error}"))?;
    Ok(SourceLock { _file: file })
}

/// Link the app's Skill library into a copy. Harnesses name these Skills by
/// their full path in the old folder, so a second copy would be another Skill.
pub fn link_skills(from: &Path, to: &Path) -> Result<(), String> {
    let text = |error: std::io::Error| error.to_string();
    let library = from.join("skills");
    match fs::symlink_metadata(&library) {
        Ok(entry) if entry.is_dir() => {}
        Ok(_) => return Err(format!("{} is not a folder.", library.display())),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(text(error)),
    }
    let target = to.join("skills");
    fs::create_dir(&target).map_err(text)?;
    for entry in fs::read_dir(&library).map_err(text)? {
        let name = entry.map_err(text)?.file_name();
        // An unfinished download, or a file the system keeps.
        if name.as_encoded_bytes().starts_with(b".") {
            continue;
        }
        let folder = match path_spelling::canonical(library.join(&name)) {
            Ok(folder) => folder,
            // The folder the user chose is gone. The library shows nothing for it either.
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(text(error)),
        };
        if folder.is_dir() {
            folder_link::create(&target.join(&name), &folder).map_err(text)?;
        }
    }
    Ok(())
}

/// Everything in a saved history that an engine acts on by itself after it
/// opens, and that the other app would do too. Waiting queues are held and
/// interrupted Turns are settled by recovery, so they need nothing here. A
/// closed side chat expires in each history alone.
fn leave_shared_work(history: &Connection) -> rusqlite::Result<()> {
    let tx = history.unchecked_transaction()?;
    // Both would archive, then delete, Sessions that share worktrees.
    for key in [
        INACTIVITY_ARCHIVE_SETTING_KEY,
        ARCHIVE_RETENTION_SETTING_KEY,
        AUTO_RESUME_LIMITED_SETTING_KEY,
        // After a crash it would continue work that the other app shares.
        restart_continuation::SETTING,
    ] {
        tx.execute("DELETE FROM settings WHERE key=?1", params![key])?;
    }
    // Compacting a conversation that the other app continues would surprise it.
    // Without a saved choice it is on.
    for (key, value) in [
        (IDLE_COMPACTION_SETTING_KEY, r#""off""#),
        (BESIDE_SETTING_KEY, "true"),
    ] {
        tx.execute(
            "INSERT OR REPLACE INTO settings(key,value) VALUES(?1,?2)",
            params![key, value],
        )?;
    }
    // An armed resume no longer reads its setting. The limit and its manual
    // Resume stay.
    tx.execute(
        "UPDATE sessions SET payload=json_remove(payload,'$.limit.autoResumeAtMs')
         WHERE json_extract(payload,'$.limit.autoResumeAtMs') IS NOT NULL",
        [],
    )?;
    // Startup removes a worktree that was still being made. Only the other app
    // does that now. The next Send here makes a new one, as after that cleanup.
    tx.execute(
        "UPDATE sessions SET payload=json_set(
           json_remove(payload,'$.continuationUnavailableReason'),
           '$.worktree.state','notCreated')
         WHERE json_extract(payload,'$.worktree.state')='provisioning'",
        [],
    )?;
    tx.commit()
}

/// Open a copied history as `Engine::initialize` does, including migration and
/// startup recovery, but without an engine. Returns its Sessions and Turns.
/// With `beside`, the other app stays in use.
pub fn open(
    directory: &Path,
    drafts: &HashSet<(Option<String>, String)>,
    providers: &ProviderRegistry,
    beside: bool,
) -> Result<(u32, u32), String> {
    let mut store = HistoryStore::open_retaining(directory, drafts)?;
    if beside {
        leave_shared_work(&store.connection).map_err(|error| error.to_string())?;
    }
    let mut summaries = store.summaries()?;
    store.projects()?;
    for setting in store.settings()? {
        if setting.key == provider_profiles::SETTING_KEY {
            provider_profiles::decode(setting.value, providers)?;
        }
    }
    delegated_tasks::RunningTasks::load(&store.connection)?;
    store.all_positions(&summaries)?;
    // The app itself compares provider folders when it starts.
    let (sequence, _) = history_recovery::startup_with_registry(
        &mut store,
        &mut summaries,
        None,
        "This Turn was interrupted before the profile was copied. Unfinished content was not saved.",
        now(),
    )?;
    background_task_store::recover(&store, sequence)?;
    store
        .connection
        .query_row(
            "SELECT (SELECT count(*) FROM sessions),(SELECT count(*) FROM paging_turns)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| error.to_string())
}
