//! What a Turn checkpoint reads and starts, and that reading less misses nothing.
use crate::{
    GitRepository, TurnCheckpoint, TurnCheckpointBudget, TurnCheckpointStore,
    turn_budget::{WORK, Work},
};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

struct Repository {
    root: PathBuf,
    store: TurnCheckpointStore,
    temp: tempfile::TempDir,
}

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.name=Turn Test",
            "-c",
            "user.email=turn@example.invalid",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
}

impl Repository {
    /// `files` committed files of `bytes` bytes, eight to a folder.
    fn new(files: usize, bytes: usize) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap().join("work");
        for index in 0..files {
            let folder = root.join(format!("a/b{}/c{}/d", index / 400, index / 8));
            fs::create_dir_all(&folder).unwrap();
            let mut body = format!("{index}\n").into_bytes();
            while body.len() < bytes {
                body.extend_from_slice(format!("line {} of {index}\n", body.len()).as_bytes());
            }
            body.truncate(bytes);
            fs::write(folder.join(format!("file-{index}.txt")), body).unwrap();
        }
        fs::write(root.join(".gitignore"), "target/\n").unwrap();
        fs::create_dir_all(root.join("target/debug")).unwrap();
        fs::write(root.join("target/debug/out"), "ignored").unwrap();
        git(&root, &["init", "--quiet"]);
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-qm", "initial"]);
        let store = TurnCheckpointStore::open(&temp.path().join("state")).unwrap();
        Self { root, store, temp }
    }

    fn discover(&self) -> GitRepository {
        GitRepository::discover_for_turn(&self.root, &TurnCheckpointBudget::default())
            .unwrap()
            .unwrap()
    }

    fn capture(&self, repository: &GitRepository) -> TurnCheckpoint {
        self.store
            .capture(repository, &TurnCheckpointBudget::default())
            .unwrap()
    }

    /// Whether the record of read files is kept here. A container's overlay
    /// file system, for one, has no change time to trust: there every capture
    /// must read every file and leave no record.
    fn keeps_record(&self, repository: &GitRepository) -> bool {
        let folder = fs::File::open(&self.root).unwrap();
        if crate::verified_files::keeps_change_time(&folder) {
            return true;
        }
        settle();
        let first = self.capture(repository);
        let (second, cost, _) = measured(|| self.capture(repository));
        assert_eq!(second.tree_oid(), first.tree_oid());
        let index = fs::metadata(self.root.join(".git/index")).unwrap().len() as usize;
        assert!(cost.content_bytes > index, "{cost:?}");
        assert!(!self.records().exists());
        false
    }

    fn records(&self) -> PathBuf {
        self.temp
            .path()
            .join("state/turn-checkpoints/verified-files")
    }

    fn changed(
        &self,
        repository: &GitRepository,
        before: &TurnCheckpoint,
        after: &TurnCheckpoint,
    ) -> u32 {
        crate::compare_turn_checkpoints(repository, before, after)
            .unwrap()
            .file_count
    }
}

fn measured<T>(work: impl FnOnce() -> T) -> (T, Work, f64) {
    WORK.set(Work::default());
    let start = Instant::now();
    let value = work();
    (value, WORK.get(), start.elapsed().as_secs_f64() * 1e3)
}

/// Files are recorded as read only once their last change is this old.
fn settle() {
    std::thread::sleep(Duration::from_secs(4));
}

#[test]
fn an_unchanged_worktree_is_read_once_and_every_kind_of_edit_is_still_seen() {
    let fixture = Repository::new(400, 3000);
    let repository = fixture.discover();
    if !fixture.keeps_record(&repository) {
        return;
    }
    let path = "a/b0/c0/d/file-1.txt";
    let file = fixture.root.join(path);
    settle();
    let (first, cost, _) = measured(|| fixture.capture(&repository));
    assert!(cost.content_bytes > 2 * 400 * 3000, "{cost:?}");
    let index = fs::metadata(fixture.root.join(".git/index")).unwrap().len() as usize;

    let (second, cost, _) = measured(|| fixture.capture(&repository));
    assert_eq!(second.tree_oid(), first.tree_oid());
    assert_eq!(cost.content_bytes, index, "only the index is copied");
    assert!(cost.processes <= 6, "{cost:?}");

    // A same-size edit whose modification time is set back.
    let original = fs::read(&file).unwrap();
    let modified = fs::metadata(&file).unwrap().modified().unwrap();
    let mut edited = original.clone();
    edited[0] ^= 1;
    fs::write(&file, &edited).unwrap();
    let handle = fs::File::options().write(true).open(&file).unwrap();
    handle.set_modified(modified).unwrap();
    let third = fixture.capture(&repository);
    assert_eq!(fixture.changed(&repository, &second, &third), 1);
    // The same bytes again are the same tree.
    fs::write(&file, &original).unwrap();
    assert_eq!(fixture.capture(&repository).tree_oid(), first.tree_oid());

    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    let executable = fixture.capture(&repository);
    assert_eq!(fixture.changed(&repository, &first, &executable), 1);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();

    // Staging other contents changes the index alone; the file is unchanged.
    fs::write(&file, &edited).unwrap();
    git(&fixture.root, &["add", path]);
    fs::write(&file, &original).unwrap();
    assert_eq!(fixture.capture(&repository).tree_oid(), first.tree_oid());
    git(&fixture.root, &["reset", "--quiet"]);

    // A checkout replaces files and index together.
    git(&fixture.root, &["checkout", "--quiet", "-b", "other"]);
    fs::write(&file, &edited).unwrap();
    git(&fixture.root, &["commit", "-qam", "edited"]);
    let other = fixture.capture(&repository);
    assert_ne!(other.tree_oid(), first.tree_oid());
    git(&fixture.root, &["checkout", "--quiet", "-"]);
    assert_eq!(fixture.capture(&repository).tree_oid(), first.tree_oid());
}

#[test]
fn a_changes_read_asks_git_each_question_once() {
    let fixture = Repository::new(40, 1000);
    for index in 0..5 {
        fs::write(
            fixture.root.join(format!("a/b0/c0/d/file-{index}.txt")),
            "edit",
        )
        .unwrap();
    }
    let (read, cost, _) = measured(|| crate::read_workspace_changes(&fixture.root).unwrap());
    let bytebite_code_contracts::WorkspaceChangesData::Ready { files, .. } = read else {
        panic!("{read:?}");
    };
    assert_eq!(files.len(), 5);
    // The folders, two configurations, status, blob sizes and one diff; then
    // the folders and status once more to see that nothing moved.
    assert!(cost.processes <= 8, "{cost:?}");
}

/// An edit within the clock tick of the recorded change could leave the
/// metadata as it was, so fresh files are never taken as known.
#[test]
fn files_changed_just_before_a_capture_are_read_again() {
    let fixture = Repository::new(40, 1000);
    let repository = fixture.discover();
    let _first = fixture.capture(&repository);
    let (_, cost, _) = measured(|| fixture.capture(&repository));
    assert!(cost.content_bytes >= 40 * 1000, "{cost:?}");
}

#[test]
fn a_damaged_record_costs_a_read_and_changes_nothing() {
    let fixture = Repository::new(40, 1000);
    let repository = fixture.discover();
    if !fixture.keeps_record(&repository) {
        return;
    }
    settle();
    let first = fixture.capture(&repository);
    let record = fs::read_dir(fixture.records())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut bytes = fs::read(&record).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    fs::write(&record, bytes).unwrap();
    let (second, cost, _) = measured(|| fixture.capture(&repository));
    assert!(cost.content_bytes >= 40 * 1000, "{cost:?}");
    assert_eq!(second.tree_oid(), first.tree_oid());
}

#[test]
fn one_edited_file_extends_the_record_and_does_not_rewrite_it() {
    use std::os::unix::fs::MetadataExt;
    let fixture = Repository::new(400, 100);
    let repository = fixture.discover();
    if !fixture.keeps_record(&repository) {
        return;
    }
    settle();
    let _first = fixture.capture(&repository);
    let record = fs::read_dir(fixture.records())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let before = fs::metadata(&record).unwrap();
    // Other metadata, the same bytes: this file alone is read again.
    let file = fixture.root.join("a/b0/c0/d/file-1.txt");
    fs::write(&file, fs::read(&file).unwrap()).unwrap();
    settle();
    let _second = fixture.capture(&repository);
    let after = fs::metadata(&record).unwrap();
    assert_eq!(after.ino(), before.ino(), "written in place");
    let written = after.len() - before.len();
    assert!((1..2000).contains(&written), "{written}");
    let index = fs::metadata(fixture.root.join(".git/index")).unwrap().len() as usize;
    let (_, cost, _) = measured(|| fixture.capture(&repository));
    assert_eq!(cost.content_bytes, index, "the appended file is known");
}

/// More tracked bytes than one capture may read: the first fails, but what it
/// compared is kept, so the next one finishes instead of failing forever.
#[test]
fn a_worktree_beyond_one_captures_limits_is_finished_by_the_next() {
    let fixture = Repository::new(8, 100);
    if !fixture.keeps_record(&fixture.discover()) {
        return;
    }
    for index in 0..75 {
        fs::File::create(fixture.root.join(format!("large-{index}")))
            .unwrap()
            .set_len(2_900_000 + index)
            .unwrap();
    }
    git(&fixture.root, &["add", "-A"]);
    let repository = fixture.discover();
    settle();
    let budget = TurnCheckpointBudget::default();
    let error = fixture.store.capture(&repository, &budget).unwrap_err();
    assert!(error.to_string().contains("byte limit"), "{error}");
    fixture.capture(&repository);
}

#[test]
fn a_third_operation_waits_for_a_worker_until_its_deadline() {
    let (held, holding) = std::sync::mpsc::channel();
    let holders: Vec<_> = [150, 1500]
        .into_iter()
        .map(|time| {
            let held = held.clone();
            std::thread::spawn(move || {
                let _worker = TurnCheckpointBudget::default().worker().unwrap();
                held.send(()).unwrap();
                std::thread::sleep(Duration::from_millis(time));
            })
        })
        .collect();
    holding.recv().unwrap();
    holding.recv().unwrap();
    let short = TurnCheckpointBudget::new(Instant::now() + Duration::from_millis(20));
    let error = short.worker().err().unwrap();
    assert!(error.to_string().contains("timed out"), "{error}");
    let cancelled = TurnCheckpointBudget::default();
    let waiting = std::thread::spawn({
        let cancelled = cancelled.clone();
        move || cancelled.worker().err().map(|error| error.to_string())
    });
    // A prompt does not wait behind the captures that ended other Turns.
    drop(
        TurnCheckpointBudget::new(Instant::now() + Duration::from_millis(200))
            .prompt_worker()
            .unwrap(),
    );
    cancelled.cancel();
    assert!(waiting.join().unwrap().unwrap().contains("cancelled"));
    drop(TurnCheckpointBudget::default().worker().unwrap());
    holders
        .into_iter()
        .for_each(|holder| holder.join().unwrap());
}

/// A measurement, not a check:
/// `cargo test -p bytebite-code-checkpoint --release turn_costs -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn turn_costs() {
    let fixture = Repository::new(6000, 7000);
    let cpu = || {
        let usage = |who| unsafe {
            let mut usage: libc::rusage = std::mem::zeroed();
            libc::getrusage(who, &mut usage);
            [usage.ru_utime, usage.ru_stime]
                .iter()
                .map(|time| time.tv_sec as f64 * 1e3 + time.tv_usec as f64 / 1e3)
                .sum::<f64>()
        };
        usage(libc::RUSAGE_SELF) + usage(libc::RUSAGE_CHILDREN)
    };
    settle();
    for turn in 0..4 {
        let started = cpu();
        let (repository, found, find_ms) = measured(|| fixture.discover());
        let (before, first, before_ms) = measured(|| fixture.capture(&repository));
        fs::write(
            fixture.root.join("a/b0/c0/d/file-1.txt"),
            format!("edit {turn}\n"),
        )
        .unwrap();
        let (after, second, after_ms) = measured(|| fixture.capture(&repository));
        let (summary, compared, compare_ms) =
            measured(|| crate::compare_turn_checkpoints(&repository, &before, &after).unwrap());
        assert_eq!(summary.file_count, 1);
        println!(
            "turn {turn}: discover {find_ms:.0} ms {found:?}; before {before_ms:.0} ms {first:?}; after {after_ms:.0} ms {second:?}; compare {compare_ms:.0} ms {compared:?}; cpu {:.0} ms",
            cpu() - started
        );
    }
    drop(fixture.temp);
}
