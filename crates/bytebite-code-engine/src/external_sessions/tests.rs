use super::*;
use bytebite_code_provider::external_history::{ExternalHistory, TranscriptLayout};
use std::fs;

#[test]
fn oversized_recent_history_does_not_hide_an_older_conversation() {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path().join("sessions/2026/01/01");
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("rollout-older.jsonl"), b"small").unwrap();
    let recent = directory.join("rollout-recent.jsonl");
    fs::write(&recent, b"too large").unwrap();
    let modified = fs::metadata(&recent).unwrap().modified().unwrap();
    fs::File::options()
        .write(true)
        .open(directory.join("rollout-older.jsonl"))
        .unwrap()
        .set_modified(modified - Duration::from_secs(10))
        .unwrap();
    let reader = HistoryReader {
        layout: TranscriptLayout::Codex,
        header: |_, _| {
            Ok(bytebite_code_provider::external_history::HistoryHeader {
                workspace: Some("project".into()),
                conversation_id: None,
            })
        },
        decode: |source| {
            let mut title = String::new();
            source.input.read_to_string(&mut title).unwrap();
            Ok(ExternalHistory {
                settled: false,
                conversation_id: source.file_stem.to_owned(),
                title: Some(title),
                workspace: "project".into(),
                messages: vec![],
                model: None,
                omitted: 0,
            })
        },
    };
    let home = OpenWorkspace::open(&temp.path().canonicalize().unwrap()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let found = discovery::discover(&home, reader.layout, now() as u64, deadline).unwrap();
    let mut budget = Budget {
        headers: HEADER_LIMIT,
        records: 10,
        files: 1,
        remaining: 5,
        deadline,
    };
    let preview = budget.summarize(
        &home,
        Path::new("project"),
        &reader,
        found,
        &mut Scan::default(),
    );
    assert_eq!(preview.entries.len(), 1);
    assert_eq!(preview.entries[0].title, "small");
    assert_eq!(preview.skipped, 1);
    assert!(!preview.partial);
}

#[cfg(windows)]
#[test]
fn verbatim_cwd_must_spell_the_same_canonical_project() {
    let drive = Path::new(r"C:\Work\Repo");
    assert!(matches_project(Path::new(r"\\?\C:\Work\Repo"), drive));
    assert!(matches_project(
        Path::new(r"\\?\UNC\host\share\Repo"),
        Path::new(r"\\host\share\Repo")
    ));
    assert!(matches_project(Path::new(r"\\?\c:\Work\repo"), drive));
    assert!(matches_project(Path::new(r"c:\WORK\repo"), drive));
    for cwd in [
        r"\\?\C:\Work\Repo.",
        r"\\?\C:\Work\other\..\Repo",
        r"\\.\C:\Work\Repo",
        r"\\?\UNC\host\share\Repo",
    ] {
        assert!(!matches_project(Path::new(cwd), drive));
    }
    assert!(!matches_project(
        Path::new(r"C:\Work\Repo."),
        Path::new(r"\\?\C:\Work\Repo.")
    ));
}

#[test]
fn terminal_prefix_allows_only_outer_whitespace_across_saved_parts() {
    use crate::history_index::{compare_text_parts, text_matches};
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE paging_text_parts(text_id TEXT, position INTEGER, start_byte INTEGER, content TEXT)").unwrap();
    let parts = [" \n", "  öne ", "two\t", "\n"];
    let mut offset = 0;
    for (pos, part) in parts.iter().enumerate() {
        db.execute(
            "INSERT INTO paging_text_parts VALUES ('m', ?1, ?2, ?3)",
            rusqlite::params![pos as i64, offset as i64, part],
        )
        .unwrap();
        offset += part.len();
    }
    assert!(compare_text_parts(&db, "m", "öne two", offset).unwrap());
    assert!(!compare_text_parts(&db, "m", "öne  two", offset).unwrap());
    assert!(!compare_text_parts(&db, "m", "öne", offset).unwrap());
    assert!(text_matches(&db, "m", &parts.concat()).unwrap());
    assert!(!text_matches(&db, "m", "öne two").unwrap());
}
