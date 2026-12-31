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

/// What this process has read. `forgotten` counts the calls that dropped
/// entries, so a version read across one is not kept.
struct Versions {
    known: Vec<Known>,
    forgotten: u64,
}

static VERSIONS: Mutex<Versions> = Mutex::new(Versions {
    known: Vec::new(),
    forgotten: 0,
});

fn versions() -> MutexGuard<'static, Versions> {
    VERSIONS.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ProviderExecutable {
    /// The version of the program at `path`: the one it printed when it is
    /// still the same file, otherwise what `probe` reads now.
    pub async fn known_version(
        &self,
        path: &Path,
        home: Option<&Path>,
        probe: impl Future<Output = Result<String, String>>,
    ) -> Result<String, String> {
        let program = self.program(path, home).await;
        if let Some(program) = &program
            && let Some(known) = versions()
                .known
                .iter()
                .find(|known| known.binary == self.binary && known.program == *program)
        {
            return Ok(known.version.clone());
        }
        self.read_version(program, path, home, probe).await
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
        let mut versions = versions();
        versions.forgotten += 1;
        versions.known.retain(|known| known.binary != self.binary);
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
            versions.forgotten
        };
        let version = probe.await?;
        // The file read is the file kept only if it stayed the same meanwhile.
        if let Some(program) = program
            && self.program(path, home).await.as_ref() == Some(&program)
        {
            let mut versions = versions();
            if versions.forgotten == forgotten {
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
    use std::cell::Cell;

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
}
