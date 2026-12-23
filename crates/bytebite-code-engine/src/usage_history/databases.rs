//! Request metadata from local provider stores. One scan shares the transcript
//! lock, but never takes the engine's writer lock while opening external files.
use super::*;
use bytebite_code_provider::usage_history::UsageDatabaseSource;

#[derive(Clone, PartialEq)]
struct Fingerprint {
    file: (SystemTime, u64),
    wal: Option<(SystemTime, u64)>,
    window: Option<(i64, i64)>,
}

impl Fingerprint {
    fn read(path: &Path, window: Option<(i64, i64)>) -> std::io::Result<Self> {
        let stat = |path: &Path| {
            let meta = path.symlink_metadata()?;
            if !meta.is_file() {
                return Err(std::io::Error::other("Expected a regular database file"));
            }
            Ok((meta.modified()?, meta.len()))
        };
        let file = stat(path)?;
        let mut wal_name = path.as_os_str().to_owned();
        wal_name.push("-wal");
        let wal = match stat(Path::new(&wal_name)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            result => Some(result?),
        };
        Ok(Self { file, wal, window })
    }
}

#[derive(Clone)]
pub(super) struct Cached {
    fingerprint: Fingerprint,
    records: Arc<Vec<UsageRecord>>,
    malformed: u32,
}

pub(super) fn scan(
    source: UsageDatabaseSource,
    provider: String,
    instance: String,
    window: &Window,
    databases: &mut HashMap<PathBuf, Cached>,
) -> (ScannedSource, bool) {
    let mut changed = false;
    let mut result = ScannedSource {
        provider,
        instances: vec![instance],
        directory: Some(source.directory.clone()),
        skipped_prompt_turns: 0,
        shared_sessions: false,
        state: UsageSourceState::Complete,
        files: Vec::new(),
    };
    let mut unreadable_files = 0;
    let mut malformed_records = 0u32;
    let mut paths = Vec::new();
    if let Some(name) = source.file {
        paths.push(source.directory.join(name));
    } else {
        match std::fs::read_dir(&source.directory) {
            Ok(entries) => {
                for entry in entries {
                    match entry {
                        Ok(e) if e.path().extension().is_some_and(|ext| ext == "db") => {
                            paths.push(e.path())
                        }
                        Err(_) => unreadable_files += 1,
                        _ => {}
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                result.state = UsageSourceState::Unreadable {
                    message: e.to_string(),
                }
            }
        }
        paths.sort();
    }
    let bounds = source.file.map(|_| (window.since_ms, window.until_ms));
    for path in paths {
        let fingerprint = match Fingerprint::read(&path, bounds) {
            Ok(info) => info,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                unreadable_files += 1;
                continue;
            }
        };
        let latest = fingerprint
            .wal
            .map_or(fingerprint.file.0, |(time, _)| time.max(fingerprint.file.0));
        if modified_ms(latest) < window.since_ms - MTIME_SLACK_MS {
            continue;
        }
        let saved = databases.remove(&path);
        let (entry, stable) = if let Some(entry) =
            saved.filter(|entry| entry.fingerprint == fingerprint)
        {
            (entry, true)
        } else {
            changed = true;
            let Ok(data) = (source.read)(&path, window.since_ms, window.until_ms) else {
                unreadable_files += 1;
                continue;
            };
            let stable = Fingerprint::read(&path, bounds).is_ok_and(|after| after == fingerprint);
            (
                Cached {
                    fingerprint,
                    records: Arc::new(data.records),
                    malformed: data.malformed,
                },
                stable,
            )
        };
        malformed_records = malformed_records.saturating_add(entry.malformed);
        result.files.push((path.clone(), entry.records.clone()));
        if stable {
            databases.insert(path, entry);
        }
    }
    if unreadable_files > 0 || malformed_records > 0 {
        result.state = UsageSourceState::Partial {
            unreadable_files,
            malformed_records,
        };
    }
    (result, changed)
}
