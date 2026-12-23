//! agy conversation metadata. Generation and step reports describe the same
//! requests. Steps carry timestamps, generations supply the resolved model.
use bytebite_code_provider::usage_history::{
    DatabaseUsage, UsageDatabaseSource, UsageRecord, UsageTokens,
};
use bytebite_code_runtime::read_provider_database;
use rusqlite::Connection;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

pub(super) fn source(installed: bool) -> Option<UsageDatabaseSource> {
    let directory = std::env::var_os("ANTIGRAVITY_DATA_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            installed
                .then(std::env::home_dir)
                .flatten()
                .map(|home| home.join(".gemini/antigravity-cli"))
        })?;
    Some(UsageDatabaseSource {
        directory: directory.join("conversations"),
        file: None,
        read: |path, _, _| {
            read_provider_database(path, |db| read(db, path)).map_err(|e| e.to_string())
        },
    })
}

// Read only the requested protobuf fields. Lengths are checked before
// slicing, unknown fixed-width fields skipped, and no message is recursive.
fn varint(bytes: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = bytes.split_first()?;
        *bytes = rest;
        if shift == 63 && byte > 1 {
            return None;
        }
        value |= u64::from(byte & 127) << shift;
        if byte < 128 {
            return Some(value);
        }
    }
    None
}

#[derive(Default)]
struct Fields<'a> {
    numbers: HashMap<u64, u64>,
    blobs: Vec<(u64, &'a [u8])>,
}
impl<'a> Fields<'a> {
    fn parse(mut bytes: &'a [u8], wanted: &[u64]) -> Option<Self> {
        let mut fields = Self::default();
        while !bytes.is_empty() {
            let tag = varint(&mut bytes)?;
            let key = tag >> 3;
            if key == 0 {
                return None;
            }
            match tag & 7 {
                0 => {
                    let n = varint(&mut bytes)?;
                    if wanted.contains(&key) {
                        fields.numbers.insert(key, n);
                    }
                }
                2 => {
                    let len = usize::try_from(varint(&mut bytes)?).ok()?;
                    let (value, rest) = bytes.split_at_checked(len)?;
                    if wanted.contains(&key) {
                        fields.blobs.push((key, value));
                    }
                    bytes = rest;
                }
                1 => bytes = bytes.get(8..)?,
                5 => bytes = bytes.get(4..)?,
                _ => return None,
            }
        }
        Some(fields)
    }
    fn blob(&self, key: u64) -> Option<&'a [u8]> {
        self.blobs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }
    fn text(&self, key: u64) -> Option<&'a str> {
        std::str::from_utf8(self.blob(key)?)
            .ok()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 256)
    }
    fn number(&self, key: u64) -> u64 {
        self.numbers.get(&key).copied().unwrap_or(0)
    }
    fn time(&self) -> Option<i64> {
        let seconds = i64::try_from(self.number(1)).ok().filter(|s| *s > 0)?;
        let nanos = self.number(2);
        if nanos >= 1_000_000_000 {
            return None;
        }
        seconds
            .checked_mul(1000)?
            .checked_add((nanos / 1_000_000) as i64)
    }
}

#[derive(Default)]
struct Requests {
    by_id: HashMap<String, UsageRecord>,
    aliases: HashMap<String, String>,
    malformed: u32,
}

impl Requests {
    fn collect(&mut self, bytes: &[u8], step: bool) -> Option<()> {
        let data = if step {
            Fields::parse(bytes, &[1, 8, 9, 24, 28])?
        } else {
            Fields::parse(Fields::parse(bytes, &[1])?.blob(1)?, &[3, 4, 9, 17, 19])?
        };
        let timestamp = |b| Fields::parse(b, &[1, 2])?.time();
        let at = if step {
            data.blob(8)
                .and_then(timestamp)
                .or_else(|| data.blob(1).and_then(timestamp))
        } else {
            data.blob(9)
                .and_then(|t| Fields::parse(t, &[4])?.blob(4))
                .and_then(timestamp)
        };
        let step_model = data.blob(24).and_then(|m| Fields::parse(m, &[1, 12]));
        let (model_id, model) = if step {
            (
                step_model.as_ref().map_or(0, |m| m.number(1)),
                step_model.as_ref().and_then(|m| m.text(12)),
            )
        } else {
            (data.number(3), data.text(19))
        };
        for &(key, blob) in &data.blobs {
            let usage = match (step, key) {
                (true, 9) | (false, 4) => blob,
                (true, 28) | (false, 17) => {
                    let Some(usage) = Fields::parse(blob, &[2])?.blob(2) else {
                        continue;
                    };
                    usage
                }
                _ => continue,
            };
            let u = Fields::parse(usage, &[1, 2, 3, 4, 5, 7, 9, 10, 11, 12])?;
            let count = |k| u32::try_from(u.number(k)).ok().map(u64::from);
            let reasoning = count(9)?;
            let tokens = UsageTokens {
                input: count(2)?,
                cache_write: count(4)?,
                cache_read: count(5)?,
                output: count(3)?.max(reasoning + count(10)?),
                reasoning,
                cache_write_1h: 0,
            };
            if tokens.total() == 0 {
                continue;
            }
            // Step and retry copies can omit one of the request identifiers.
            let keys: Vec<_> = [11, 12, 7]
                .into_iter()
                .filter_map(|k| u.text(k).map(|v| format!("{k}:{v}")))
                .collect();
            let Some(first) = keys.first() else {
                self.malformed += 1;
                continue;
            };
            let id = keys
                .iter()
                .find_map(|k| self.aliases.get(k))
                .unwrap_or(first)
                .clone();
            for key in keys {
                self.aliases.insert(key, id.clone());
            }
            let record = self.by_id.entry(id.clone()).or_insert_with(|| UsageRecord {
                native_child: None,
                dedupe_key: Some(id),
                session_id: String::new(),
                model: String::new(),
                timestamp_ms: 0,
                tokens,
                reported_usd: None,
            });
            if record.model.is_empty() && (u.number(1) == 0 || model_id == u.number(1)) {
                record.model = model.unwrap_or_default().to_owned();
            }
            if let Some(timestamp) = at
                && (record.timestamp_ms == 0 || step)
            {
                record.timestamp_ms = timestamp;
            }
            // Copies can omit the output breakdown. Take each counter once.
            let t = &mut record.tokens;
            t.input = t.input.max(tokens.input);
            t.cache_read = t.cache_read.max(tokens.cache_read);
            t.cache_write = t.cache_write.max(tokens.cache_write);
            t.output = t.output.max(tokens.output);
            t.reasoning = t.reasoning.max(tokens.reasoning);
        }
        Some(())
    }
}

fn read(db: &Connection, path: &Path) -> rusqlite::Result<DatabaseUsage> {
    let tx = db.unchecked_transaction()?;
    let mut requests = Requests::default();
    for (sql, step) in [
        ("SELECT data FROM gen_metadata", false),
        (
            "SELECT metadata FROM steps WHERE metadata IS NOT NULL",
            true,
        ),
    ] {
        let mut query = tx.prepare(sql)?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let blob = row.get_ref(0)?.as_blob().ok();
            if blob.is_none_or(|b| requests.collect(b, step).is_none()) {
                requests.malformed += 1;
            }
        }
    }
    let session = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut usage = DatabaseUsage {
        malformed: requests.malformed,
        records: Vec::new(),
    };
    for mut record in requests.by_id.into_values() {
        if record.timestamp_ms == 0 {
            usage.malformed += 1;
            continue;
        }
        if record.model.is_empty() {
            record.model = "Unknown model".into();
        }
        record.session_id = session.to_string();
        usage.records.push(record);
    }
    Ok(usage)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_and_repeated_generation_count_once_with_inclusive_thinking() {
        let mut r = Requests::default();
        // Uncached 10, inclusive output 5, cached 20, thoughts 3, visible 2, id x.
        let usage = [16, 10, 24, 5, 40, 20, 72, 3, 80, 2, 90, 1, b'x'];
        let generation = [
            &[10, 23, 154, 1, 2, b'm', b'1', 34, 16][..],
            &usage,
            &[98, 1, b'y'],
        ]
        .concat();
        let step = [&[66, 2, 8, 42, 74, 13][..], &usage[..10], &[98, 1, b'y']].concat();
        r.collect(&generation, false).unwrap();
        r.collect(&generation, false).unwrap();
        r.collect(&step, true).unwrap();
        assert_eq!(r.by_id.len(), 1);
        let record = r.by_id.values().next().unwrap();
        assert_eq!(record.tokens.total(), 35);
        assert_eq!(record.model, "m1");
        assert_eq!(record.timestamp_ms, 42000);
        assert!(r.collect(&[74, 127, 1], true).is_none());
    }
}
