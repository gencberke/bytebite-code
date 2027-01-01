//! The version a provider's program printed, kept for the exact file that
//! printed it, so a send does not start the CLI only to read it again. A
//! replaced, moved or edited file is read anew. A script, a version manager's
//! shim or any other program that chooses what runs can change version while
//! its own file stays the same, so its answer is never kept.
use crate::ProviderExecutable;
use bytebite_code_contracts::path_spelling;
use std::{
    fs::File,
    future::Future,
    io::Read,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};
use tokio::sync::watch;

/// The program one version was read from, for one configuration folder.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Program {
    path: PathBuf,
    home: Option<PathBuf>,
    file: FileIdentity,
}

struct Known {
    binary: &'static str,
    program: Program,
    version: String,
}

/// One read of a program that concurrent admissions wait on instead of
/// starting their own probe.
struct InFlight {
    id: u64,
    binary: &'static str,
    program: Program,
    completion: watch::Sender<Option<String>>,
}

/// What this process has read. `forgotten` counts the calls that dropped a
/// provider's entries, so a version read across one is not kept.
struct Versions {
    known: Vec<Known>,
    flights: Vec<InFlight>,
    next_flight: u64,
    forgotten: Vec<(&'static str, u64)>,
}

static VERSIONS: Mutex<Versions> = Mutex::new(Versions {
    known: Vec::new(),
    flights: Vec::new(),
    next_flight: 0,
    forgotten: Vec::new(),
});

impl Versions {
    fn forgotten_count(&self, binary: &'static str) -> u64 {
        self.forgotten
            .iter()
            .find_map(|(name, count)| (*name == binary).then_some(*count))
            .unwrap_or(0)
    }

    fn forget(&mut self, binary: &'static str) {
        match self.forgotten.iter_mut().find(|(name, _)| *name == binary) {
            Some((_, count)) => *count += 1,
            None => self.forgotten.push((binary, 1)),
        }
        self.known.retain(|known| known.binary != binary);
        self.flights.retain(|flight| flight.binary != binary);
    }
}

fn versions() -> MutexGuard<'static, Versions> {
    VERSIONS.lock().unwrap_or_else(PoisonError::into_inner)
}

enum Claim {
    Waiter(watch::Receiver<Option<String>>),
    Leader {
        id: u64,
        completion: watch::Sender<Option<String>>,
        forgotten: u64,
    },
}

/// Removes the in-flight entry when its leader finishes, fails or is dropped.
/// Dropping the sender wakes waiters with an error so they read again.
struct FlightGuard {
    id: u64,
    completion: Option<watch::Sender<Option<String>>>,
}

impl FlightGuard {
    /// A failure belongs to this caller's folder and launch, and a program
    /// replaced during the read is not the one the others will start. Without
    /// a kept version they wake without an answer and read for themselves.
    fn finish(mut self, kept: Option<String>) {
        let completion = self.completion.take();
        if let (Some(completion), Some(version)) = (&completion, kept) {
            completion.send_replace(Some(version));
        }
        versions().flights.retain(|flight| flight.id != self.id);
    }
}

impl Drop for FlightGuard {
    fn drop(&mut self) {
        versions().flights.retain(|flight| flight.id != self.id);
        drop(self.completion.take());
    }
}

async fn wait_for_flight(mut completion: watch::Receiver<Option<String>>) -> Option<String> {
    loop {
        let result = completion.borrow_and_update().clone();
        if let Some(result) = result {
            return Some(result);
        }
        if completion.changed().await.is_err() {
            return None;
        }
    }
}

impl ProviderExecutable {
    /// The version of the program at `path`: the one it printed when it is
    /// still the same file, otherwise what `probe` reads now. Concurrent
    /// calls for the same file share one read.
    pub async fn known_version(
        &self,
        path: &Path,
        home: Option<&Path>,
        probe: impl Future<Output = Result<String, String>>,
    ) -> Result<String, String> {
        let mut probe = std::pin::pin!(probe);
        let mut program = self.program(path, home).await;
        loop {
            let Some(current) = program.clone() else {
                // A script or shim chooses what runs: read it every time.
                return (&mut probe).await;
            };
            let claim = {
                let mut versions = versions();
                if let Some(known) = versions
                    .known
                    .iter()
                    .find(|known| known.binary == self.binary && known.program == current)
                {
                    return Ok(known.version.clone());
                }
                if let Some(flight) = versions
                    .flights
                    .iter()
                    .find(|flight| flight.binary == self.binary && flight.program == current)
                {
                    Claim::Waiter(flight.completion.subscribe())
                } else {
                    versions.next_flight += 1;
                    let id = versions.next_flight;
                    let (completion, _) = watch::channel(None);
                    // A failed or cancelled read leaves nothing behind.
                    versions.known.retain(|known| {
                        known.binary != self.binary
                            || known.program.path != current.path
                            || known.program.home != current.home
                    });
                    versions.flights.push(InFlight {
                        id,
                        binary: self.binary,
                        program: current.clone(),
                        completion: completion.clone(),
                    });
                    Claim::Leader {
                        id,
                        completion,
                        forgotten: versions.forgotten_count(self.binary),
                    }
                }
            };
            match claim {
                Claim::Waiter(completion) => {
                    if let Some(version) = wait_for_flight(completion).await {
                        return Ok(version);
                    }
                    // The leader failed or was cancelled before it could answer; the
                    // program may have changed, so read it again and retry.
                    program = self.program(path, home).await;
                }
                Claim::Leader {
                    id,
                    completion,
                    forgotten,
                } => {
                    let guard = FlightGuard {
                        id,
                        completion: Some(completion),
                    };
                    let result = (&mut probe).await;
                    // The file read is the file kept only if it stayed the
                    // same meanwhile.
                    let mut kept = None;
                    if let Ok(version) = &result
                        && self.program(path, home).await.as_ref() == Some(&current)
                    {
                        let mut versions = versions();
                        if versions.forgotten_count(self.binary) == forgotten {
                            versions.known.retain(|known| {
                                !(known.binary == self.binary && known.program == current)
                            });
                            versions.known.push(Known {
                                binary: self.binary,
                                program: current,
                                version: version.clone(),
                            });
                            kept = Some(version.clone());
                        }
                    }
                    guard.finish(kept);
                    return result;
                }
            }
        }
    }

    /// What `probe` reads now, whatever was known, and known from here on.
    pub async fn check_version(
        &self,
        path: &Path,
        home: Option<&Path>,
        probe: impl Future<Output = Result<String, String>>,
    ) -> Result<String, String> {
        let program = self.program(path, home).await;
        self.read_version(program, path, home, probe).await
    }

    /// Read this provider's version again next time, after a launch or a
    /// handshake failed or its installation may have changed.
    pub fn forget_versions(&self) {
        versions().forget(self.binary);
    }

    async fn read_version(
        &self,
        program: Option<Program>,
        path: &Path,
        home: Option<&Path>,
        probe: impl Future<Output = Result<String, String>>,
    ) -> Result<String, String> {
        let forgotten = {
            let mut versions = versions();
            // A failed or cancelled read leaves nothing behind.
            if let Some(program) = &program {
                versions.known.retain(|known| {
                    known.binary != self.binary
                        || known.program.path != program.path
                        || known.program.home != program.home
                });
            }
            versions.forgotten_count(self.binary)
        };
        let version = probe.await?;
        // The file read is the file kept only if it stayed the same meanwhile.
        if let Some(program) = program
            && self.program(path, home).await.as_ref() == Some(&program)
        {
            let mut versions = versions();
            if versions.forgotten_count(self.binary) == forgotten {
                versions
                    .known
                    .retain(|known| !(known.binary == self.binary && known.program == program));
                versions.known.push(Known {
                    binary: self.binary,
                    program,
                    version: version.clone(),
                });
            }
        }
        Ok(version)
    }

    async fn program(&self, path: &Path, home: Option<&Path>) -> Option<Program> {
        let binary = self.binary;
        let path = path.to_owned();
        let home = home.map(Path::to_owned);
        tokio::task::spawn_blocking(move || {
            let path = path_spelling::canonical(&path).ok()?;
            if !is_product(binary, &path) {
                return None;
            }
            let mut file = File::open(&path).ok()?;
            let mut magic = [0; 4];
            file.read_exact(&mut magic).ok()?;
            Some(Program {
                file: is_native(magic)
                    .then(|| FileIdentity::of(&file))
                    .flatten()?,
                path,
                home,
            })
        })
        .await
        .ok()?
    }
}

/// Whether the file is the provider's own program, not one that dispatches to
/// an installed version by its own name or by the working folder. mise links
/// its shims to `mise`; asdf, proto, Scoop, Volta and Chocolatey name theirs
/// after the tool and keep them in their own folder. Scoop and Bun on Windows
/// write what theirs runs into a file beside it.
fn is_product(binary: &str, path: &Path) -> bool {
    let shim_folder = path.parent().is_some_and(|folder| {
        folder.components().any(|part| {
            let part = part.as_os_str();
            ["shims", ".volta", "volta", "chocolatey"]
                .iter()
                .any(|shim| part.eq_ignore_ascii_case(shim))
        })
    });
    let names_target = ["shim", "bunx"]
        .iter()
        .any(|extension| path.with_extension(extension).exists());
    if shim_folder || names_target {
        return false;
    }
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let name = name.to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    if name == binary {
        return true;
    }
    // Homebrew keeps the release's target name: `codex-aarch64-apple-darwin`.
    if let Some(target) = name
        .strip_prefix(binary)
        .and_then(|rest| rest.strip_prefix('-'))
    {
        return ["aarch64-", "arm64-", "x86_64-", "x64-"]
            .iter()
            .any(|architecture| target.starts_with(architecture));
    }
    // Claude Code's own installer names the program after its version:
    // `claude/versions/2.1.311`.
    let mut folders = path.ancestors().skip(1).filter_map(Path::file_name);
    name.starts_with(|first: char| first.is_ascii_digit())
        && folders.next().is_some_and(|folder| folder == "versions")
        && folders.next().is_some_and(|folder| folder == binary)
}

/// Mach-O of either width and byte order, a universal Mach-O, ELF or PE.
fn is_native(magic: [u8; 4]) -> bool {
    matches!(
        magic,
        [0xcf | 0xce, 0xfa, 0xed, 0xfe]
            | [0xfe, 0xed, 0xfa, 0xcf | 0xce]
            | [0xca, 0xfe, 0xba, 0xbe | 0xbf]
            | [0x7f, b'E', b'L', b'F']
            | [b'M', b'Z', _, _]
    )
}

/// The file and its last change, as the system numbers them. The change time
/// moves even when a replacement keeps the size and the modification time.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FileIdentity {
    volume: u64,
    file: u64,
    size: u64,
    modified: i128,
    changed: i128,
}

impl FileIdentity {
    #[cfg(unix)]
    fn of(file: &File) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;
        let nanoseconds =
            |seconds: i64, rest: i64| i128::from(seconds) * 1_000_000_000 + i128::from(rest);
        let metadata = file.metadata().ok()?;
        Some(Self {
            volume: metadata.dev(),
            file: metadata.ino(),
            size: metadata.size(),
            modified: nanoseconds(metadata.mtime(), metadata.mtime_nsec()),
            changed: nanoseconds(metadata.ctime(), metadata.ctime_nsec()),
        })
    }

    #[cfg(windows)]
    fn of(file: &File) -> Option<Self> {
        use std::{mem::size_of, os::windows::io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_BASIC_INFO, FileBasicInfo, GetFileInformationByHandle,
            GetFileInformationByHandleEx,
        };
        let mut named = BY_HANDLE_FILE_INFORMATION::default();
        let mut times = FILE_BASIC_INFO::default();
        // SAFETY: `file` is a live handle and each pointer is a valid value
        // of the type and size the call writes.
        let read = unsafe {
            GetFileInformationByHandle(file.as_raw_handle(), &mut named) != 0
                && GetFileInformationByHandleEx(
                    file.as_raw_handle(),
                    FileBasicInfo,
                    (&mut times as *mut FILE_BASIC_INFO).cast(),
                    size_of::<FILE_BASIC_INFO>() as u32,
                ) != 0
        };
        let wide = |high: u32, low: u32| (u64::from(high) << 32) | u64::from(low);
        read.then(|| Self {
            volume: u64::from(named.dwVolumeSerialNumber),
            file: wide(named.nFileIndexHigh, named.nFileIndexLow),
            size: wide(named.nFileSizeHigh, named.nFileSizeLow),
            modified: i128::from(times.LastWriteTime),
            changed: i128::from(times.ChangeTime),
        })
    }

    #[cfg(not(any(unix, windows)))]
    fn of(_: &File) -> Option<Self> {
        None
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{
        cell::Cell,
        sync::{
            Arc,
            atomic::{AtomicU32, Ordering},
        },
        time::Duration,
    };

    fn cli(binary: &'static str) -> ProviderExecutable {
        ProviderExecutable {
            binary,
            product: "Fixture",
            home_folders: &[],
            names_searched_folders: false,
        }
    }

    /// A file that is native by its first bytes and never runs.
    fn write_program(path: &Path, version: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Replaced as an installer does, by a new file under the same name.
        let staged = path.with_extension("staged");
        std::fs::write(&staged, [b"\x7fELF", version.as_bytes()].concat()).unwrap();
        std::fs::rename(staged, path).unwrap();
    }

    /// Reads as admission does, counting the probes.
    async fn admit(cli: &ProviderExecutable, path: &Path, probes: &Cell<u32>) -> String {
        cli.known_version(path, None, async {
            probes.set(probes.get() + 1);
            let bytes = std::fs::read(path).unwrap();
            Ok(String::from_utf8_lossy(&bytes[4..]).into_owned())
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn sends_read_an_unchanged_program_once_and_a_replaced_one_again() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fixture-kept");
        let cli = cli("fixture-kept");
        let probes = Cell::new(0);
        write_program(&path, "1.0");
        for _ in 0..3 {
            assert_eq!(admit(&cli, &path, &probes).await, "1.0");
        }
        assert_eq!(probes.get(), 1, "probes for three sends");
        // The same size, and the modification time put back.
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        write_program(&path, "2.0");
        File::open(&path).unwrap().set_modified(modified).unwrap();
        assert_eq!(admit(&cli, &path, &probes).await, "2.0");
        assert_eq!(probes.get(), 2, "one more for the replaced program");
        // Another configuration folder is read for itself.
        let other = cli
            .known_version(&path, Some(folder.path()), async { Ok("other".into()) })
            .await;
        assert_eq!(other.unwrap(), "other");
    }

    #[tokio::test]
    async fn a_failure_a_recheck_and_a_replacement_mid_read_are_never_kept_as_known() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fixture-doubted");
        let cli = cli("fixture-doubted");
        let probes = Cell::new(0);
        write_program(&path, "1.0");
        let failed = cli
            .known_version(&path, None, async { Err("no answer".into()) })
            .await;
        assert_eq!(failed.unwrap_err(), "no answer");
        admit(&cli, &path, &probes).await;
        assert_eq!(probes.get(), 1, "a failure is asked again");
        // An explicit check reads whatever is known, and its failure drops it.
        let failed = cli
            .check_version(&path, None, async { Err("broken".into()) })
            .await;
        assert_eq!(failed.unwrap_err(), "broken");
        admit(&cli, &path, &probes).await;
        assert_eq!(probes.get(), 2);
        // A failed launch forgets it.
        cli.forget_versions();
        admit(&cli, &path, &probes).await;
        assert_eq!(probes.get(), 3);
        // Forgotten or replaced while it is read: used once, not kept.
        cli.forget_versions();
        for replace in [false, true] {
            let read = cli
                .known_version(&path, None, async {
                    if replace {
                        write_program(&path, "1.1");
                    } else {
                        cli.forget_versions();
                    }
                    Ok("1.0".into())
                })
                .await;
            assert_eq!(read.unwrap(), "1.0");
        }
        assert_eq!(admit(&cli, &path, &probes).await, "1.1");
        assert_eq!(probes.get(), 4);
    }

    #[tokio::test]
    async fn a_script_and_a_dispatcher_are_read_for_every_send() {
        let folder = tempfile::tempdir().unwrap();
        let cli = cli("claude");
        let probes = Cell::new(0);
        let script = folder.path().join("claude");
        std::fs::write(&script, "#!/bin/sh\necho 1.0\n").unwrap();
        // mise links its shims to itself; proto copies one under the tool's name.
        let mise = folder.path().join("mise/bin/mise");
        write_program(&mise, "1.0");
        let linked = folder.path().join("mise-shims/claude");
        std::fs::create_dir_all(linked.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&mise, &linked).unwrap();
        let copied = folder.path().join(".proto/shims/claude");
        write_program(&copied, "1.0");
        let bun = folder.path().join(".bun/bin/claude");
        write_program(&bun, "1.0");
        std::fs::write(bun.with_extension("bunx"), "target").unwrap();
        for path in [&script, &linked, &copied, &bun] {
            probes.set(0);
            for _ in 0..2 {
                admit(&cli, path, &probes).await;
            }
            assert_eq!(probes.get(), 2, "{}", path.display());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn concurrent_admissions_share_one_version_probe() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fixture-concurrent");
        write_program(&path, "1.0");
        let probes = Arc::new(AtomicU32::new(0));
        let mut tasks = Vec::new();
        for _ in 0..16 {
            let path = path.clone();
            let probes = probes.clone();
            tasks.push(tokio::spawn(async move {
                let cli = cli("fixture-concurrent");
                let probe_path = path.clone();
                cli.known_version(&path, None, async move {
                    probes.fetch_add(1, Ordering::SeqCst);
                    // Keep the read in flight while the other admissions join it.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    let bytes = std::fs::read(&probe_path).unwrap();
                    Ok(String::from_utf8_lossy(&bytes[4..]).into_owned())
                })
                .await
            }));
        }
        for task in tasks {
            assert_eq!(task.await.unwrap().unwrap(), "1.0");
        }
        assert_eq!(
            probes.load(Ordering::SeqCst),
            1,
            "one probe for 16 admissions"
        );
    }

    #[tokio::test]
    async fn a_cancelled_probe_is_cleaned_up_for_the_next_admission() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fixture-cancel");
        write_program(&path, "1.0");
        let (started, waiting) = tokio::sync::oneshot::channel();
        let task = tokio::spawn({
            let path = path.clone();
            async move {
                let cli = cli("fixture-cancel");
                cli.known_version(&path, None, async move {
                    let _ = started.send(());
                    std::future::pending::<Result<String, String>>().await
                })
                .await
            }
        });
        waiting.await.unwrap();
        task.abort();
        let _ = task.await;
        let cli = cli("fixture-cancel");
        let result = tokio::time::timeout(
            Duration::from_secs(2),
            cli.known_version(&path, None, async { Ok("1.0".into()) }),
        )
        .await
        .expect("the cancelled flight was cleaned up")
        .unwrap();
        assert_eq!(result, "1.0");
    }

    #[tokio::test]
    async fn repeated_checks_keep_a_single_known_entry() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fixture-dedup");
        write_program(&path, "1.0");
        let cli = cli("fixture-dedup");
        for _ in 0..2 {
            assert_eq!(
                cli.check_version(&path, None, async { Ok("1.0".into()) })
                    .await
                    .unwrap(),
                "1.0"
            );
        }
        assert_eq!(
            versions()
                .known
                .iter()
                .filter(|known| known.binary == "fixture-dedup")
                .count(),
            1
        );
    }

    #[test]
    fn the_layouts_providers_install_into_are_their_own_programs() {
        for (binary, path, own) in [
            (
                "claude",
                "/opt/homebrew/Caskroom/claude-code/2.1.358/claude",
                true,
            ),
            (
                "claude",
                "/home/me/.local/share/claude/versions/2.1.311",
                true,
            ),
            (
                "codex",
                "/opt/codex/0.180.0/codex-aarch64-apple-darwin",
                true,
            ),
            ("codex", "/usr/local/bin/codex-wrapper", false),
            ("codex", "/home/me/.volta/bin/codex", false),
            ("agy", "/home/me/.local/bin/agy", true),
            ("agy", "/home/me/other/versions/1.0", false),
        ] {
            assert_eq!(is_product(binary, Path::new(path)), own, "{path}");
        }
    }

    #[tokio::test]
    async fn a_program_replaced_during_a_shared_read_is_read_again_by_the_waiting_send() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fixture-replaced");
        let cli = cli("fixture-replaced");
        write_program(&path, "1.0");
        let started = tokio::sync::Notify::new();
        let answer = tokio::sync::Notify::new();
        let first = cli.known_version(&path, None, async {
            started.notify_one();
            answer.notified().await;
            Ok("1.0".to_owned())
        });
        let second = async {
            started.notified().await;
            let read = cli.known_version(&path, None, async { Ok("2.0".to_owned()) });
            let replace = async {
                tokio::time::sleep(Duration::from_millis(50)).await;
                write_program(&path, "2.0");
                answer.notify_one();
            };
            tokio::join!(read, replace).0
        };
        let (first, second) = tokio::join!(first, second);
        assert_eq!(first.unwrap(), "1.0");
        assert_eq!(second.unwrap(), "2.0");
    }

    #[tokio::test]
    async fn a_failed_shared_read_leaves_the_waiting_send_its_own() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("fixture-failed");
        let cli = cli("fixture-failed");
        write_program(&path, "1.0");
        let started = tokio::sync::Notify::new();
        let fail = tokio::sync::Notify::new();
        let first = cli.known_version(&path, None, async {
            started.notify_one();
            fail.notified().await;
            Err("this folder is gone".to_owned())
        });
        let second = async {
            started.notified().await;
            let read = cli.known_version(&path, None, async { Ok("1.0".to_owned()) });
            let release = async {
                tokio::time::sleep(Duration::from_millis(50)).await;
                fail.notify_one();
            };
            tokio::join!(read, release).0
        };
        let (first, second) = tokio::join!(first, second);
        assert_eq!(first.unwrap_err(), "this folder is gone");
        assert_eq!(second.unwrap(), "1.0");
    }
}
