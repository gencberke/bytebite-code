//! OpenCode 2 stores per-request usage in assistant and compaction messages.
//! Session totals are cumulative. A Go subscription can report cost=0 for paid models.
use bytebite_code_provider::usage_history::{
    DatabaseUsage, UsageDatabaseSource, UsageRecord, UsageTokens,
};
use bytebite_code_runtime::read_provider_database;
use rusqlite::Connection;
use serde_json::Value;
use std::path::PathBuf;

pub(super) fn source(installed: bool) -> Option<UsageDatabaseSource> {
    let directory = std::env::var_os("OPENCODE_DATA_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            if !installed {
                return None;
            }
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| std::env::home_dir().map(|home| home.join(".local/share")))
                .map(|home| home.join("opencode"))
        })?;
    Some(UsageDatabaseSource {
        directory,
        file: Some("opencode.db"),
        read: |path, since, until| {
            read_provider_database(path, |db| read(db, since, until)).map_err(|e| e.to_string())
        },
    })
}

fn read(db: &Connection, since: i64, until: i64) -> rusqlite::Result<DatabaseUsage> {
    // A copied prefix can have fresh message ids. Only suppress a copy when
    // both the original sequence and the fork boundary still exist.
    let mut query = db.prepare(
        "SELECT m.id, m.session_id, m.time_created,
          CASE WHEN json_valid(m.data) THEN json_extract(m.data,
            '$.model.id', '$.model.providerID', '$.tokens', '$.cost', '$.model.modelID', '$.modelID', '$.providerID') END,
          CASE WHEN json_valid(m.data) THEN json_extract(m.data, '$.tokens') IS NULL AND
            (json_extract(m.data, '$.error') IS NOT NULL OR json_extract(m.data, '$.time.completed') IS NULL) ELSE 0 END
         FROM session_message m
         WHERE m.time_created >= ?1 AND m.time_created < ?2
           AND m.type IN ('assistant','compaction')
           AND NOT EXISTS (
             SELECT 1 FROM session_v2 f
             JOIN session_message boundary ON boundary.session_id=f.fork_session_id
              AND boundary.id=json_extract(f.fork_boundary,'$.messageID')
             JOIN session_message original ON original.session_id=f.fork_session_id AND original.seq=m.seq
             WHERE f.id=m.session_id AND f.fork_session_id IS NOT NULL AND m.time_created < f.time_created
               AND CASE json_extract(f.fork_boundary,'$.type')
                 WHEN 'through' THEN m.seq <= boundary.seq WHEN 'before' THEN m.seq < boundary.seq END
           )")?;
    let mut rows = query.query([since, until])?;
    let mut usage = DatabaseUsage::default();
    while let Some(row) = rows.next()? {
        // A request that failed or is still running has reported no usage yet.
        if row.get(4)? {
            continue;
        }
        let metadata = row
            .get::<_, Option<String>>(3)?
            .and_then(|s| serde_json::from_str::<Value>(&s).ok());
        let Some((model, tokens, reported_usd)) = metadata.as_ref().and_then(message) else {
            usage.malformed += 1;
            continue;
        };
        usage.records.push(UsageRecord {
            native_child: None,
            session_id: row.get(1)?,
            timestamp_ms: row.get(2)?,
            dedupe_key: Some(row.get(0)?),
            model,
            tokens,
            reported_usd,
        });
    }
    Ok(usage)
}

fn message(data: &Value) -> Option<(String, UsageTokens, Option<f64>)> {
    let text = |index: usize| data[index].as_str().filter(|s| !s.is_empty());
    let model = text(0).or_else(|| text(4)).or_else(|| text(5))?;
    let gateway = text(1).or_else(|| text(6)).unwrap_or_default();
    let counts = &data[2];
    let count = |value: &Value| value.as_u64().filter(|n| u32::try_from(*n).is_ok());
    let optional = |value: &Value| {
        if value.is_null() {
            Some(0)
        } else {
            count(value)
        }
    };
    let cache = &counts["cache"];
    if !cache.is_null() && !cache.is_object() {
        return None;
    }
    let reasoning = optional(&counts["reasoning"])?;
    let tokens = UsageTokens {
        input: count(&counts["input"])?,
        output: count(&counts["output"])? + reasoning,
        reasoning,
        cache_read: optional(&cache["read"])?,
        cache_write: optional(&cache["write"])?,
        cache_write_1h: 0,
    };
    let free = matches!(gateway, "opencode" | "opencode-go") && model.ends_with("-free");
    let cost = data[3].as_f64().filter(|n| *n > 0.0 || (free && *n == 0.0));
    let name = if gateway.is_empty() || model.contains('/') {
        model.into()
    } else {
        format!("{gateway}/{model}")
    };
    Some((name, tokens, cost))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_explicit_free_gateway_models_report_zero() {
        let tokens = json!({"input":10,"output":3,"reasoning":2,"cache":{"read":30,"write":4}});
        for (gateway, model, amount, expected) in [
            ("opencode-go", "hy4-flash", 0.0, None),
            ("opencode", "hy4-flash-free", 0.0, Some(0.0)),
            ("other", "hy4-flash-free", 0.0, None),
            ("other", "unknown", 0.004, Some(0.004)),
        ] {
            let (_, counts, cost) = message(&json!([model, gateway, tokens, amount])).unwrap();
            assert_eq!(counts.total(), 49);
            assert_eq!(cost, expected);
        }
    }

    #[test]
    fn window_excludes_fork_copies_but_keeps_new_work_and_equal_requests() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("opencode.db");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(r#"CREATE TABLE session_v2(id TEXT, fork_session_id TEXT, fork_boundary TEXT, time_created INTEGER);
        CREATE TABLE session_message(id TEXT,session_id TEXT,seq INTEGER,type TEXT,time_created INTEGER,data TEXT);
        INSERT INTO session_v2 VALUES ('fork','main','{"type":"through","messageID":"a"}',12);
        INSERT INTO session_message VALUES ('a','main',1,'assistant',10,NULL),('b','fork',1,'assistant',10,NULL),
        ('c','fork',2,'assistant',12,NULL),('d','main',2,'user',12,NULL),('e','main',3,'assistant',13,NULL);
        UPDATE session_message SET data='{"model":{"id":"test"},"tokens":{"input":10,"output":2}}';"#).unwrap();
        let report = read(&db, 10, 13).unwrap();
        assert_eq!(report.records.len(), 2);
        assert_eq!(report.records[1].session_id, "fork");
        assert_eq!(report.malformed, 0);
    }

    #[test]
    fn only_a_finished_request_without_counts_is_malformed() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(r#"CREATE TABLE session_v2(id TEXT, fork_session_id TEXT, fork_boundary TEXT, time_created INTEGER);
        CREATE TABLE session_message(id TEXT,session_id TEXT,seq INTEGER,type TEXT,time_created INTEGER,data TEXT);
        INSERT INTO session_message VALUES
        ('failed','s',1,'assistant',10,'{"model":{"id":"m"},"error":{"type":"x"},"time":{"completed":11}}'),
        ('running','s',2,'assistant',10,'{"model":{"id":"m"},"time":{"created":10}}'),
        ('changed','s',3,'assistant',10,'{"model":{"id":"m"},"time":{"completed":11}}'),
        ('broken','s',4,'assistant',10,'{'),
        ('empty','s',6,'assistant',10,NULL),
        ('billed','s',5,'assistant',10,'{"model":{"id":"m"},"error":{"type":"x"},"tokens":{"input":1,"output":2}}');"#).unwrap();
        let report = read(&db, 0, 20).unwrap();
        assert_eq!(report.records.len(), 1);
        assert_eq!(report.malformed, 3);
    }
}
