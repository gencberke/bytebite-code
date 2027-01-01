//! Token use and estimated cost from provider session history on this
//! machine, as T3 Code's usage service reads it. Read-only: nothing is saved
//! and no provider process starts. Each adapter names its history directory
//! and parser; this module lists the transcripts touched in the period,
//! reuses unchanged files from memory, drops copies, buckets by local time and
//! prices with the built-in table.
mod databases;

use super::usage_pricing::ModelPrice;
use super::{Engine, now};
use bytebite_code_contracts::{
    ClaudeSubagentUsage, TurnUsageCoverage, TurnUsageSource, UsageBucketProvider, UsageBucketSize,
    UsageCostSplit, UsageHistory, UsageHistoryBucket, UsageHistoryQuery, UsageModelHistory,
    UsagePeriod, UsageProviderHistory, UsageSource, UsageSourceState, UsageTokenTotals,
    UsageTotals,
};
use bytebite_code_provider::usage_history::{
    TranscriptParser, UsageHistorySource, UsageRecord, UsageTokens,
};
use chrono::{Datelike, Duration as Days, LocalResult, NaiveDate, TimeZone};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hasher};
use std::io::{BufRead, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// How long the parsed transcripts outlive the last read of them.
const KEPT: std::time::Duration = std::time::Duration::from_secs(5 * 60);
const HOUR_MS: i64 = 60 * 60 * 1000;
/// A file last written before the period starts holds no usage in it; this
/// margin covers clock and write-order skew between a record and its file.
const MTIME_SLACK_MS: i64 = HOUR_MS;

struct CachedTranscript {
    size: u64,
    modified: SystemTime,
    records: Arc<Vec<UsageRecord>>,
    malformed: u64,
    resume: Option<ResumePoint>,
}

/// Where a transcript that only grew continues, with its parser's state there.
struct ResumePoint {
    parser: Box<dyn TranscriptParser>,
    offset: u64,
    guard: u64,
}

/// Parsed transcripts by path, reused while size and modification time are
/// unchanged and continued when the file only grew. Released [`KEPT`] after the
/// last read: a long history holds tens of megabytes that no page shows then.
#[derive(Clone, Default)]
pub(super) struct TranscriptCache(Arc<Mutex<ScanCache>>);

#[derive(Default)]
struct ScanCache {
    files: HashMap<PathBuf, CachedTranscript>,
    databases: HashMap<PathBuf, databases::Cached>,
    last: Vec<(UsagePeriod, Window, Vec<ScannedSource>, UsageHistory)>,
    /// Parsed Antigravity/OpenCode prompt reports by requested period, reused
    /// while the store, window and covered native conversations are unchanged.
    prompts: Vec<CachedPromptReports>,
    /// When the last read began, while a release waits.
    used: Option<tokio::time::Instant>,
    #[cfg(test)]
    prompt_scans: usize,
}

struct CachedPromptReports {
    period: UsagePeriod,
    path: PathBuf,
    since_ms: i64,
    until_ms: i64,
    store_changes: (u64, i64),
    covered: HashSet<(String, String)>,
    sources: Vec<ScannedSource>,
}

impl TranscriptCache {
    /// Note a read under its own lock, and have one task release the cache
    /// once no read has followed for [`KEPT`].
    fn used(&self, scan: &mut ScanCache) {
        use std::sync::TryLockError;
        use tokio::time::Instant;
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        if scan.used.replace(Instant::now()).is_some() {
            return;
        }
        let cache = Arc::downgrade(&self.0);
        runtime.spawn(async move {
            let mut due = Instant::now() + KEPT;
            loop {
                tokio::time::sleep_until(due).await;
                let Some(cache) = cache.upgrade() else {
                    return;
                };
                let unused = {
                    let scan = match cache.try_lock() {
                        Ok(scan) => Some(scan),
                        Err(TryLockError::Poisoned(scan)) => Some(scan.into_inner()),
                        // Being read now.
                        Err(TryLockError::WouldBlock) => None,
                    };
                    let now = Instant::now();
                    due = scan.as_ref().and_then(|scan| scan.used).unwrap_or(now) + KEPT;
                    scan.filter(|_| due <= now)
                        .map(|mut scan| std::mem::take(&mut *scan))
                };
                if let Some(unused) = unused {
                    // Many small allocations, so not on an async worker.
                    let _ = tokio::task::spawn_blocking(move || drop(unused)).await;
                    return;
                }
            }
        });
    }
}

/// One provider instance's history source, as its adapter reports it.
pub(super) struct InstanceSource {
    pub instance: String,
    pub provider: String,
    pub source: UsageHistorySource,
}

impl Engine {
    /// Read token use and estimated cost for a period ending now, in the
    /// machine's local time. Blocking: call it off the UI thread.
    pub fn read_usage_history(&self, query: UsageHistoryQuery) -> Result<UsageHistory, String> {
        let (adapters, cache, store) = {
            let state = self.0.lock_state()?;
            let adapters = state
                .providers
                .instance_ids()
                .into_iter()
                .filter_map(|instance| Some((state.providers.adapter(&instance)?, instance)))
                .collect::<Vec<_>>();
            (
                adapters,
                state.usage_history.clone(),
                state.store.as_ref().map(|store| store.path.clone()),
            )
        };
        // Serialize the entire usage scan under the dedicated TranscriptCache
        // mutex (without holding the engine writer lock) so overlapping reads
        // cannot overwrite newer cache entries or regress cached reports.
        let mut scan = cache
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        cache.used(&mut scan);
        let window = Window::new(query.period, now() as i64, &chrono::Local);
        let mut local: Vec<ScannedSource> = Vec::new();
        let mut covered = HashSet::new();
        let mut present = HashSet::new();
        let mut changed = false;
        for (adapter, instance) in &adapters {
            let Some(source) = adapter.usage_databases() else {
                continue;
            };
            let provider = adapter.descriptor().name;
            if local
                .iter()
                .any(|s| s.provider == provider && s.directory.as_ref() == Some(&source.directory))
            {
                continue;
            }
            let (data, db_changed) = databases::scan(
                source,
                provider,
                instance.clone(),
                &window,
                &mut scan.databases,
            );
            changed |= db_changed;
            for (path, records) in &data.files {
                present.insert(path.clone());
                for record in records
                    .iter()
                    .filter(|r| window.bucket(r.timestamp_ms).is_some())
                {
                    covered.insert((data.provider.clone(), record.session_id.clone()));
                }
            }
            if !data.files.is_empty() || data.state != UsageSourceState::Complete {
                local.push(data);
            }
        }
        let before_db_len = scan.databases.len();
        scan.databases.retain(|path, _| present.contains(path));
        if changed || scan.databases.len() != before_db_len {
            scan.last.clear();
        }
        let sources = adapters
            .into_iter()
            .filter_map(|(adapter, instance)| {
                Some(InstanceSource {
                    source: adapter.usage_history()?,
                    provider: adapter.descriptor().name,
                    instance,
                })
            })
            .collect();
        if let Some(path) = store {
            let before = self.store_changes()?;
            let cached = scan.prompts.iter().find(|cached| {
                cached.period == query.period
                    && cached.path == path
                    && cached.since_ms == window.since_ms
                    && cached.until_ms == window.until_ms
                    && cached.store_changes == before
                    && cached.covered == covered
            });
            if let Some(cached) = cached {
                local.extend(cached.sources.iter().cloned());
            } else {
                #[cfg(test)]
                {
                    scan.prompt_scans += 1;
                }
                let reports = self.prompt_reports(path.clone(), &window, &covered)?;
                let after = self.store_changes()?;
                scan.prompts.retain(|cached| cached.period != query.period);
                if after == before {
                    scan.prompts.push(CachedPromptReports {
                        period: query.period,
                        path,
                        since_ms: window.since_ms,
                        until_ms: window.until_ms,
                        store_changes: before,
                        covered: covered.clone(),
                        sources: reports.clone(),
                    });
                }
                local.extend(reports);
            }
        }
        Ok(read_sources_locked(
            sources,
            &mut scan,
            query.period,
            window,
            local,
        ))
    }
}

/// The period's bounds and buckets in a time zone.
#[derive(PartialEq)]
struct Window {
    since_ms: i64,
    until_ms: i64,
    size: UsageBucketSize,
    starts: Vec<i64>,
    days: Vec<String>,
}

fn local_midnight<Tz: TimeZone>(zone: &Tz, date: NaiveDate) -> i64 {
    // A zone whose clocks skip midnight starts that day at the first valid time.
    (0..24)
        .find_map(
            |hour| match zone.from_local_datetime(&date.and_hms_opt(hour, 0, 0)?) {
                LocalResult::Single(time) => Some(time.timestamp_millis()),
                LocalResult::Ambiguous(earliest, _) => Some(earliest.timestamp_millis()),
                LocalResult::None => None,
            },
        )
        .unwrap_or_else(|| {
            date.and_hms_opt(0, 0, 0)
                .unwrap()
                .and_utc()
                .timestamp_millis()
        })
}

fn local_day<Tz: TimeZone>(zone: &Tz, timestamp_ms: i64) -> String {
    match zone.timestamp_millis_opt(timestamp_ms) {
        LocalResult::Single(time) | LocalResult::Ambiguous(time, _) => {
            let date = time.date_naive();
            format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
        }
        LocalResult::None => String::new(),
    }
}

impl Window {
    fn new<Tz: TimeZone>(period: UsagePeriod, now_ms: i64, zone: &Tz) -> Self {
        let days = match period {
            UsagePeriod::Past24Hours => {
                // T3 Code: the 24 hours before the current minute, hour by hour.
                let until_ms = now_ms.div_euclid(60_000) * 60_000;
                let since_ms = until_ms - 24 * HOUR_MS;
                let starts: Vec<i64> = (0..24).map(|hour| since_ms + hour * HOUR_MS).collect();
                return Self {
                    since_ms,
                    until_ms,
                    size: UsageBucketSize::Hour,
                    days: starts.iter().map(|start| local_day(zone, *start)).collect(),
                    starts,
                };
            }
            UsagePeriod::Past7Days => 7,
            UsagePeriod::Past30Days => 30,
            UsagePeriod::Past90Days => 90,
        };
        // Calendar days, so a daylight-saving change never shifts a boundary.
        let today = zone
            .timestamp_millis_opt(now_ms)
            .earliest()
            .map(|time| time.date_naive())
            .unwrap_or_default();
        let dates: Vec<NaiveDate> = (0..=days)
            .map(|offset| today - Days::days(days - 1 - offset))
            .collect();
        let bounds: Vec<i64> = dates
            .iter()
            .map(|date| local_midnight(zone, *date))
            .collect();
        Self {
            since_ms: bounds[0],
            until_ms: bounds[days as usize],
            size: UsageBucketSize::Day,
            starts: bounds[..days as usize].to_vec(),
            days: dates[..days as usize]
                .iter()
                .map(|date| format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day()))
                .collect(),
        }
    }

    fn bucket(&self, timestamp_ms: i64) -> Option<usize> {
        if timestamp_ms < self.since_ms || timestamp_ms >= self.until_ms {
            return None;
        }
        Some(self.starts.partition_point(|start| *start <= timestamp_ms) - 1)
    }
}

/// A transcript read in this scan and its records.
type ReadTranscript = (PathBuf, Arc<Vec<UsageRecord>>);

/// One history directory after its scan.
#[derive(Clone)]
struct ScannedSource {
    skipped_prompt_turns: u32,
    provider: String,
    // Only native request records have a directory and per-request prices.
    directory: Option<PathBuf>,
    instances: Vec<String>,
    shared_sessions: bool,
    state: UsageSourceState,
    files: Vec<ReadTranscript>,
}

impl ScannedSource {
    // Compare immutable parse identities, never the contents of a transcript.
    // A rescan also rechecks directory errors and the ordered instance list.
    fn unchanged(&self, other: &Self) -> bool {
        self.skipped_prompt_turns == other.skipped_prompt_turns
            && self.provider == other.provider
            && self.directory == other.directory
            && self.instances == other.instances
            && self.shared_sessions == other.shared_sessions
            && self.state == other.state
            && self.files.len() == other.files.len()
            && self.files.iter().zip(&other.files).all(
                |((path, records), (other_path, other_records))| {
                    path == other_path
                        && (Arc::ptr_eq(records, other_records)
                            || (self.directory.is_none() && records == other_records))
                },
            )
    }
}

impl Engine {
    /// A conservative stamp of any write to the history store: by this engine
    /// and, in the second part, through any other connection.
    fn store_changes(&self) -> Result<(u64, i64), String> {
        let state = self.0.lock_state()?;
        let Some(store) = &state.store else {
            return Ok((0, 0));
        };
        let others = store
            .connection
            .pragma_query_value(None, "data_version", |row| row.get(0))
            .map_err(|error| error.to_string())?;
        Ok((store.connection.total_changes(), others))
    }
}

fn modified_ms(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_millis() as i64,
        Err(before) => -(before.duration().as_millis() as i64),
    }
}

/// Every `.jsonl` file below `root`, sorted for a stable first copy. Counts
/// directories below the root that could not be listed.
fn list_transcripts(root: &Path) -> std::io::Result<(Vec<PathBuf>, u32)> {
    let mut found = Vec::new();
    let mut unreadable = 0;
    let mut pending = vec![(root.to_path_buf(), true)];
    while let Some((directory, is_root)) = pending.pop() {
        let entries = match std::fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if is_root => return Err(error),
            Err(_) => {
                unreadable += 1;
                continue;
            }
        };
        for entry in entries {
            let Ok(entry) = entry else {
                unreadable += 1;
                continue;
            };
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => pending.push((path, false)),
                Ok(kind)
                    if kind.is_file() && path.extension().is_some_and(|ext| ext == "jsonl") =>
                {
                    found.push(path)
                }
                Ok(_) => {}
                Err(_) => unreadable += 1,
            }
        }
    }
    found.sort();
    Ok((found, unreadable))
}

/// Bytes before a resume point that must still be there to continue from it.
const RESUME_GUARD_BYTES: u64 = 4096;

/// A fingerprint of the bytes just before `offset`, or none when they do not end a line.
fn resume_guard(file: &mut std::fs::File, offset: u64) -> Option<u64> {
    let start = offset.saturating_sub(RESUME_GUARD_BYTES);
    let mut bytes = vec![0; usize::try_from(offset - start).ok()?];
    file.seek(SeekFrom::Start(start)).ok()?;
    file.read_exact(&mut bytes).ok()?;
    if bytes.last() != Some(&b'\n') {
        return None;
    }
    let mut hasher = DefaultHasher::new();
    hasher.write(&bytes);
    Some(hasher.finish())
}

/// Reads a transcript, continuing after `previous` when the file only grew since.
/// A rewritten or shortened file, or one that ended mid-line, is read from the start.
fn read_transcript(
    path: &Path,
    source: &UsageHistorySource,
    metadata: &std::fs::Metadata,
    previous: Option<CachedTranscript>,
) -> std::io::Result<CachedTranscript> {
    let modified = metadata.modified()?;
    let mut file = std::fs::File::open(path)?;
    let (mut records, mut parser, mut offset) = previous
        .filter(|cached| metadata.len() > cached.size)
        .and_then(|cached| Some((cached.records, cached.resume?)))
        .filter(|(_, resume)| resume_guard(&mut file, resume.offset) == Some(resume.guard))
        .map_or_else(
            || (Arc::default(), (source.parser)(), 0),
            |(records, resume)| (records, resume.parser, resume.offset),
        );
    file.seek(SeekFrom::Start(offset))?;
    // Stop at the size seen before opening: a line completed while it is read would otherwise
    // come back in two broken halves and be skipped by every later read.
    let rest = file.take(metadata.len().saturating_sub(offset));
    let mut reader = std::io::BufReader::with_capacity(64 * 1024, rest);
    let found = Arc::make_mut(&mut records);
    let mut line = Vec::new();
    loop {
        let prefix = reader.fill_buf()?;
        if prefix.is_empty() {
            break;
        }
        if parser.skip_line(prefix) {
            offset += reader.skip_until(b'\n')? as u64;
            continue;
        }
        line.clear();
        let read = reader.read_until(b'\n', &mut line)?;
        if read == 0 {
            break;
        }
        offset += read as u64;
        parser.line(String::from_utf8_lossy(&line).trim_end(), found);
    }
    let malformed = parser.malformed_records();
    let guard = resume_guard(&mut reader.into_inner().into_inner(), offset);
    Ok(CachedTranscript {
        size: metadata.len(),
        modified,
        records,
        malformed,
        resume: guard.map(|guard| ResumePoint {
            parser,
            offset,
            guard,
        }),
    })
}

fn scan_directory(
    directory: &Path,
    source: &UsageHistorySource,
    since_ms: i64,
    cache: &mut ScanCache,
) -> (UsageSourceState, Vec<ReadTranscript>) {
    let (paths, mut unreadable) = match list_transcripts(directory) {
        Ok(listing) => listing,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (UsageSourceState::Missing, vec![]);
        }
        Err(error) => {
            return (
                UsageSourceState::Unreadable {
                    message: error.to_string(),
                },
                vec![],
            );
        }
    };
    // Forget transcripts that were deleted and drop obsolete period reports.
    let present: HashSet<&PathBuf> = paths.iter().collect();
    let before_len = cache.files.len();
    cache
        .files
        .retain(|path, _| !path.starts_with(directory) || present.contains(path));
    if cache.files.len() != before_len {
        cache.last.clear();
    }
    let mut malformed = 0;
    let mut files = Vec::new();
    for path in paths {
        let Ok(metadata) = std::fs::metadata(&path) else {
            unreadable += 1;
            continue;
        };
        let Ok(modified) = metadata.modified() else {
            unreadable += 1;
            continue;
        };
        if modified_ms(modified) < since_ms - MTIME_SLACK_MS {
            continue;
        }
        let cached = cache
            .files
            .get(&path)
            .filter(|entry| entry.size == metadata.len() && entry.modified == modified);
        let (records, file_malformed) = match cached {
            Some(entry) => (entry.records.clone(), entry.malformed),
            None => {
                // Release cached report references, so replaced records drop and grown ones extend in place.
                cache.last.clear();
                let previous = cache.files.remove(&path);
                match read_transcript(&path, source, &metadata, previous) {
                    Ok(transcript) => {
                        let read = (transcript.records.clone(), transcript.malformed);
                        cache.files.insert(path.clone(), transcript);
                        read
                    }
                    // Not cached: an empty entry would hide the file until it changes.
                    Err(_) => {
                        unreadable += 1;
                        continue;
                    }
                }
            }
        };
        malformed += file_malformed;
        files.push((path, records));
    }
    let state = if unreadable > 0 || malformed > 0 {
        UsageSourceState::Partial {
            unreadable_files: unreadable,
            malformed_records: u32::try_from(malformed).unwrap_or(u32::MAX),
        }
    } else {
        UsageSourceState::Complete
    };
    (state, files)
}

#[derive(Default)]
struct Tally {
    // Accumulate many u64 requests before converting to the UI's numbers.
    input: u128,
    cache_read: u128,
    cache_write: u128,
    output: u128,
    reasoning: u128,
    cost: UsageCostSplit,
    cache_savings_usd: f64,
    unpriced_tokens: u128,
    priced: bool,
}

impl Tally {
    fn add(&mut self, tokens: &UsageTokens, priced: Option<(UsageCostSplit, f64)>) {
        let request = Self {
            input: tokens.input.into(),
            cache_read: tokens.cache_read.into(),
            cache_write: tokens.cache_write.into(),
            output: tokens.output.into(),
            reasoning: tokens.reasoning.into(),
            priced: priced.is_some(),
            unpriced_tokens: if priced.is_none() { tokens.total() } else { 0 },
            cost: priced.map(|p| p.0).unwrap_or_default(),
            cache_savings_usd: priced.map_or(0.0, |p| p.1),
        };
        self.merge(&request);
    }

    fn merge(&mut self, other: &Self) {
        self.input += other.input;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
        self.output += other.output;
        self.reasoning += other.reasoning;
        self.unpriced_tokens += other.unpriced_tokens;
        self.priced |= other.priced;
        if let Some(amount) = other.cost.reported_usd {
            *self.cost.reported_usd.get_or_insert(0.0) += amount;
        }
        self.cost.input_usd += other.cost.input_usd;
        self.cost.cache_read_usd += other.cost.cache_read_usd;
        self.cost.cache_write_usd += other.cost.cache_write_usd;
        self.cost.output_usd += other.cost.output_usd;
        self.cache_savings_usd += other.cache_savings_usd;
    }

    fn cost_usd(&self) -> f64 {
        self.cost.input_usd
            + self.cost.cache_read_usd
            + self.cost.cache_write_usd
            + self.cost.output_usd
            + self.cost.reported_usd.unwrap_or_default()
    }

    fn token_totals(&self) -> UsageTokenTotals {
        UsageTokenTotals {
            input_tokens: self.input as f64,
            cache_read_tokens: self.cache_read as f64,
            cache_write_tokens: self.cache_write as f64,
            output_tokens: self.output as f64,
            reasoning_tokens: self.reasoning as f64,
            total_tokens: (self.input + self.cache_read + self.cache_write + self.output) as f64,
        }
    }

    fn totals(&self) -> UsageTotals {
        UsageTotals {
            tokens: self.token_totals(),
            cost_usd: self.cost_usd(),
            cost_by_type: self.cost,
            cache_savings_usd: self.cache_savings_usd,
            unpriced_tokens: self.unpriced_tokens as f64,
        }
    }
}

/// Session ids of shared-session providers whose records appear in more than
/// one file: only those records are compared by content.
fn sessions_in_several_files(scanned: &[ScannedSource]) -> HashSet<(&str, &str)> {
    let mut first_file: HashMap<(&str, &str), (usize, usize)> = HashMap::new();
    let mut shared = HashSet::new();
    for (source_index, source) in scanned.iter().enumerate() {
        if !source.shared_sessions {
            continue;
        }
        for (file_index, (_, records)) in source.files.iter().enumerate() {
            for record in records
                .iter()
                .filter(|record| !record.session_id.is_empty())
            {
                let key = (source.provider.as_str(), record.session_id.as_str());
                match first_file.get(&key) {
                    None => {
                        first_file.insert(key, (source_index, file_index));
                    }
                    Some(first) if *first != (source_index, file_index) => {
                        shared.insert(key);
                    }
                    Some(_) => {}
                }
            }
        }
    }
    shared
}

/// Only ACP prompt totals can fill missing histories. Never add Codex or
/// Claude Turns to their transcripts, or use context size as token usage.
#[derive(Default)]
struct LocalPrompts {
    records: Vec<UsageRecord>,
    skipped: u32,
}

impl Engine {
    /// DELETE journaling lets a second reader block COMMIT. Use the writer's
    /// connection for one bounded page at a time. No read statement survives
    /// the engine lock and parsing happens after releasing it.
    fn prompt_reports(
        &self,
        path: PathBuf,
        window: &Window,
        covered: &HashSet<(String, String)>,
    ) -> Result<Vec<ScannedSource>, String> {
        let failure = |error: rusqlite::Error| format!("Could not read saved Turn usage. {error}");
        let mut reports = BTreeMap::<String, LocalPrompts>::new();
        // Scan only Antigravity/OpenCode turns inside the requested time window
        // via the partial `paging_turns_local_usage` index in bounded pages.
        let mut cursor_at = rusqlite::types::Value::Integer(window.since_ms);
        let mut cursor_rowid = i64::MIN;
        let mut end = None;
        loop {
            let page = {
                let state = self.0.lock_state()?;
                let store = state
                    .store
                    .as_ref()
                    .ok_or("History is no longer available.")?;
                let db = &store.connection;
                // A busy conversation must not extend a refresh indefinitely.
                let last = match end {
                    Some(last) => last,
                    None => {
                        let last: i64 = db
                            .query_row(
                                "SELECT coalesce(max(rowid), 0) FROM paging_turns",
                                [],
                                |row| row.get(0),
                            )
                            .map_err(failure)?;
                        end = Some(last);
                        last
                    }
                };
                // Negative cursors put discarded usage before live rows at the same
                // time. Expiry between pages cannot count a previously read Turn twice.
                let mut query = db
                    .prepare_cached(
                        "SELECT json_extract(header,'$.settledAtMs'), rowid, session_id, header, NULL
                         FROM paging_turns
                         WHERE json_valid(header)
                           AND json_extract(header,'$.modelProvider.preview') IN ('Antigravity','OpenCode')
                           AND json_extract(header,'$.settledAtMs') >= ?1
                           AND json_extract(header,'$.settledAtMs') < ?2
                           AND (json_extract(header,'$.settledAtMs'), rowid) > (?1, ?3)
                           AND rowid <= ?4
                         UNION ALL
                         SELECT settled_at, -rowid, session_id, header, conversation
                         FROM side_chat_usage
                         WHERE settled_at >= ?1 AND settled_at < ?2 AND (settled_at, -rowid) > (?1, ?3)
                         ORDER BY 1, 2
                         LIMIT 32",
                    )
                    .map_err(failure)?;
                query
                    .query_map(
                        rusqlite::params![&cursor_at, window.until_ms, cursor_rowid, last],
                        |row| {
                            Ok((
                                row.get::<_, rusqlite::types::Value>(0)?,
                                row.get::<_, i64>(1)?,
                                {
                                    let session = row.get::<_, String>(2)?;
                                    let summary = state.sessions.get(&session).map(|s| &s.summary);
                                    let native = summary.and_then(|s| {
                                        s.provider_conversation_reference
                                            .as_ref()
                                            .map(|id| (s.provider.clone(), id.clone()))
                                    });
                                    (session, native)
                                },
                                row.get::<_, String>(3)?,
                                row.get::<_, Option<String>>(4)?,
                            ))
                        },
                    )
                    .map_err(failure)?
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .map_err(failure)?
            };
            let done = page.len() < 32;
            for (settled_at, rowid, (session, native), header, discarded) in page {
                cursor_at = settled_at;
                cursor_rowid = rowid;
                // A prompt total has no request ids. Never add it on top of
                // native requests for the same provider conversation.
                if native.as_ref().is_some_and(|key| covered.contains(key)) {
                    continue;
                }
                let mut header: serde_json::Value = serde_json::from_str(&header)
                    .map_err(|_| "Could not read a saved Turn header.")?;
                let Some(at) = header["settledAtMs"]
                    .as_f64()
                    .map(|time| time as i64)
                    .filter(|at| (window.since_ms..window.until_ms).contains(at))
                else {
                    continue;
                };
                let (provider, source) = match header["modelProvider"]["preview"].as_str() {
                    Some("Antigravity") => {
                        ("Antigravity", TurnUsageSource::AntigravityPromptResult)
                    }
                    Some("OpenCode") => ("OpenCode", TurnUsageSource::OpenCodePromptResult),
                    _ => continue,
                };
                if discarded.is_some_and(|id| covered.contains(&(provider.to_owned(), id))) {
                    continue;
                }
                let prompts = reports.entry(provider.to_owned()).or_default();
                match prompt_record(session, at, source, &mut header) {
                    Some(record) => prompts.records.push(record),
                    None => prompts.skipped = prompts.skipped.saturating_add(1),
                }
            }
            if done {
                break;
            }
        }
        Ok(reports
            .into_iter()
            .map(|(provider, prompts)| ScannedSource {
                skipped_prompt_turns: prompts.skipped,
                provider,
                directory: None,
                instances: vec![],
                shared_sessions: false,
                state: UsageSourceState::Complete,
                files: vec![(path.clone(), Arc::new(prompts.records))],
            })
            .collect())
    }
}

fn prompt_record(
    session_id: String,
    timestamp_ms: i64,
    source: TurnUsageSource,
    header: &mut serde_json::Value,
) -> Option<UsageRecord> {
    let progress = header.get_mut("progress")?.take();
    let report = super::history_index::stored_progress::deserialize(progress)
        .ok()??
        .usage?;
    if report.coverage != TurnUsageCoverage::Complete
        || !report.is_valid()
        || report.source != source
    {
        return None;
    }
    let model = header["resolvedModel"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| header["modelId"]["preview"].as_str())
        .filter(|s| !s.is_empty())?;
    let counts = report.counts;
    let cache_read = u64::from(counts.cached_input_tokens.unwrap_or_default());
    let cache_write = u64::from(counts.cache_creation_input_tokens.unwrap_or_default());
    let input = u64::from(counts.input_tokens?).checked_sub(cache_read + cache_write)?;
    Some(UsageRecord {
        native_child: None,
        reported_usd: None,
        session_id,
        timestamp_ms,
        model: model.to_owned(),
        tokens: UsageTokens {
            input,
            cache_read,
            cache_write,
            cache_write_1h: 0,
            output: u64::from(counts.output_tokens?),
            reasoning: u64::from(counts.reasoning_output_tokens.unwrap_or_default()),
        },
        dedupe_key: None,
    })
}

#[cfg(test)]
fn read_sources(
    sources: Vec<InstanceSource>,
    cache: &TranscriptCache,
    period: UsagePeriod,
    window: Window,
    local: Vec<ScannedSource>,
) -> UsageHistory {
    let mut guard = cache
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    read_sources_locked(sources, &mut guard, period, window, local)
}

fn read_sources_locked(
    sources: Vec<InstanceSource>,
    guard: &mut ScanCache,
    period: UsagePeriod,
    window: Window,
    local: Vec<ScannedSource>,
) -> UsageHistory {
    // Instances sharing a history directory count once.
    let mut directories: Vec<(String, PathBuf, Vec<String>, UsageHistorySource)> = Vec::new();
    for InstanceSource {
        instance,
        provider,
        source,
    } in sources
    {
        let directory = bytebite_code_contracts::path_spelling::canonical(&source.directory)
            .unwrap_or_else(|_| source.directory.clone());
        match directories
            .iter_mut()
            .find(|(name, path, _, _)| *name == provider && *path == directory)
        {
            Some((_, _, instances, _)) => instances.push(instance),
            None => directories.push((provider, directory, vec![instance], source)),
        }
    }
    let scanned: Vec<ScannedSource> = directories
        .into_iter()
        .map(|(provider, directory, instances, source)| {
            let (state, files) = scan_directory(&directory, &source, window.since_ms, guard);
            ScannedSource {
                skipped_prompt_turns: 0,
                provider,
                directory: Some(directory),
                instances,
                shared_sessions: source.sessions_shared_across_files,
                state,
                files,
            }
        })
        .chain(local)
        .collect();
    if let Some((_, previous, sources, report)) =
        guard.last.iter().find(|(saved, _, _, _)| *saved == period)
        && previous == &window
        && sources.len() == scanned.len()
        && sources
            .iter()
            .zip(&scanned)
            .all(|(old, new)| old.unchanged(new))
    {
        let mut result = report.clone();
        result.scanned_at_ms = now();
        return result;
    }
    let report = aggregate(&scanned, period, &window);
    guard.last.retain(|(saved, _, _, _)| *saved != period);
    guard.last.push((period, window, scanned, report.clone()));
    report
}

/// Sort only the identified Claude child replies. Records may be out of
/// order or repeated across files. Include the last pre-window reply as a
/// baseline, without adding it to the selected period's totals.
fn child_usage(
    mut replies: Vec<(&str, &str, i64, u64)>,
    window: &Window,
) -> Option<ClaudeSubagentUsage> {
    replies.sort_unstable();
    let mut previous = None;
    let mut stats = ClaudeSubagentUsage::default();
    for (session, child, at, written) in replies {
        let key = (session, child);
        let prior = previous.replace((key, at));
        if at < window.since_ms || at >= window.until_ms {
            continue;
        }
        stats.responses += 1;
        stats.cache_write_tokens += written as f64;
        if prior.is_some_and(|(last, time)| last == key && at.saturating_sub(time) >= 300_000) {
            stats.resumed_responses += 1;
            stats.resumed_cache_write_tokens += written as f64;
            stats.largest_resumed_cache_write_tokens =
                stats.largest_resumed_cache_write_tokens.max(written as f64);
        }
    }
    (stats.responses > 0).then_some(stats)
}

fn aggregate(scanned: &[ScannedSource], period: UsagePeriod, window: &Window) -> UsageHistory {
    let several_files = sessions_in_several_files(scanned);
    // Borrow from the immutable scan until the final report is assembled. Never
    // copy a request ID or serialize token counts just to compare two records.
    let mut seen = HashSet::new();
    let mut copies = HashSet::new();
    let mut child_replies = Vec::new();
    let mut total = Tally::default();
    let mut providers: BTreeMap<&str, (Tally, HashSet<&str>)> = BTreeMap::new();
    struct ModelUsage<'a> {
        tally: Tally,
        sessions: HashSet<&'a str>,
        price: Option<&'static ModelPrice>,
    }
    let mut models: BTreeMap<(&str, &str), ModelUsage> = BTreeMap::new();
    let mut buckets: Vec<BTreeMap<&str, Tally>> =
        window.starts.iter().map(|_| BTreeMap::new()).collect();
    for source in scanned {
        let name = source.provider.as_str();
        let (provider, sessions) = providers.entry(name).or_default();
        for (_, records) in &source.files {
            // Equal events within one file are distinct requests, so moved
            // copies are keyed with their occurrence in the file.
            let mut occurrences: HashMap<_, u32> = HashMap::new();
            for record in records.iter() {
                let session = record.session_id.as_str();
                let model = record.model.as_str();
                if several_files.contains(&(name, session)) {
                    let content = (session, record.timestamp_ms, model, &record.tokens);
                    let occurrence = occurrences.entry(content).or_default();
                    *occurrence += 1;
                    if !copies.insert((name, content, *occurrence)) {
                        continue;
                    }
                } else if let Some(key) = &record.dedupe_key
                    && !seen.insert((name, key))
                {
                    continue;
                }
                if let Some(child) = record.native_child.as_deref()
                    && name == "Claude"
                {
                    child_replies.push((
                        session,
                        child,
                        record.timestamp_ms,
                        record.tokens.cache_write,
                    ));
                }
                let Some(bucket) = window.bucket(record.timestamp_ms) else {
                    continue;
                };
                let usage = models.entry((name, model)).or_insert_with(|| ModelUsage {
                    tally: Tally::default(),
                    sessions: HashSet::new(),
                    price: ModelPrice::lookup(model),
                });
                let priced = if let Some(usd) = record.reported_usd {
                    Some((
                        UsageCostSplit {
                            reported_usd: Some(usd),
                            ..Default::default()
                        },
                        0.0,
                    ))
                } else if source.directory.is_some() {
                    usage
                        .price
                        .and_then(|price| price.request(&record.tokens))
                        .map(|priced| (priced.cost, priced.cache_savings_usd))
                } else {
                    // Aggregate prompt totals may span models and pricing tiers.
                    None
                };
                total.add(&record.tokens, priced);
                provider.add(&record.tokens, priced);
                usage.tally.add(&record.tokens, priced);
                if !session.is_empty() {
                    sessions.insert(session);
                    usage.sessions.insert(session);
                }
                buckets[bucket]
                    .entry(name)
                    .or_default()
                    .add(&record.tokens, priced);
            }
        }
    }

    let count = |set: &HashSet<&str>| u32::try_from(set.len()).unwrap_or(u32::MAX);
    let mut models: Vec<UsageModelHistory> = models
        .into_iter()
        .map(|((provider, model), usage)| {
            let tally = usage.tally;
            UsageModelHistory {
                provider: provider.to_owned(),
                model: model.to_owned(),
                sessions: count(&usage.sessions),
                tokens: tally.token_totals(),
                cost_usd: tally.priced.then(|| tally.cost_usd()),
                cost_by_type: tally.priced.then_some(tally.cost),
                cache_savings_usd: tally.cache_savings_usd,
            }
        })
        .collect();
    models.sort_by(|a, b| {
        b.cost_usd
            .unwrap_or(0.0)
            .total_cmp(&a.cost_usd.unwrap_or(0.0))
            .then(b.tokens.total_tokens.total_cmp(&a.tokens.total_tokens))
            .then_with(|| (&a.provider, &a.model).cmp(&(&b.provider, &b.model)))
    });
    UsageHistory {
        claude_subagents: child_usage(child_replies, window),
        period,
        since_ms: window.since_ms as f64,
        until_ms: window.until_ms as f64,
        bucket_size: window.size,
        scanned_at_ms: now(),
        totals: total.totals(),
        providers: providers
            .into_iter()
            .map(|(name, (tally, sessions))| UsageProviderHistory {
                skipped_prompt_turns: scanned
                    .iter()
                    .find(|source| source.provider == name && source.skipped_prompt_turns != 0)
                    .map(|source| source.skipped_prompt_turns),
                sources: scanned
                    .iter()
                    .filter(|source| source.provider == name)
                    .filter_map(|source| {
                        Some(UsageSource {
                            directory: source.directory.as_ref()?.display().to_string(),
                            provider_instances: source.instances.clone(),
                            state: source.state.clone(),
                            files: u32::try_from(source.files.len()).unwrap_or(u32::MAX),
                        })
                    })
                    .collect(),
                provider: name.to_owned(),
                sessions: count(&sessions),
                totals: tally.totals(),
            })
            .collect(),
        buckets: buckets
            .into_iter()
            .enumerate()
            .map(|(index, by_provider)| {
                let mut all = Tally::default();
                for tally in by_provider.values() {
                    all.merge(tally);
                }
                UsageHistoryBucket {
                    start_ms: window.starts[index] as f64,
                    day: window.days[index].clone(),
                    tokens: all.token_totals(),
                    cost_usd: all.cost_usd(),
                    providers: by_provider
                        .into_iter()
                        .map(|(provider, tally)| UsageBucketProvider {
                            provider: provider.to_owned(),
                            tokens: tally.token_totals(),
                            cost_usd: tally.priced.then(|| tally.cost_usd()),
                        })
                        .collect(),
                }
            })
            .collect(),
        models,
    }
}

#[cfg(test)]
#[path = "usage_history_tests.rs"]
mod tests;
