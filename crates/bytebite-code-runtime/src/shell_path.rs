use std::ffi::OsString;

#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::sync::OnceLock;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use tokio::sync::watch;

#[cfg(any(target_os = "macos", target_os = "linux"))]
static HOST_PATH: OnceLock<watch::Receiver<Option<OsString>>> = OnceLock::new();

/// Start background discovery once in the ordinary desktop host. Acceptance
/// programs and other callers use their inherited environment unless opted in.
pub fn prepare_provider_path() {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    HOST_PATH.get_or_init(|| {
        let (sender, receiver) = watch::channel(None);
        let _ = std::thread::Builder::new()
            .name("provider-path".into())
            .spawn(move || {
                sender.send_replace(Some(unix::login_path()));
            });
        receiver
    });
}

/// Binary discovery and the native launcher wait for the same bounded result.
pub async fn provider_path() -> Option<OsString> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if let Some(receiver) = HOST_PATH.get() {
        let mut receiver = receiver.clone();
        if let Ok(path) = receiver.wait_for(Option::is_some).await {
            return path.clone();
        }
    }
    std::env::var_os("PATH")
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod unix {
    use super::*;
    use std::{
        collections::HashSet,
        env,
        ffi::{CStr, OsStr},
        io::{self, Read},
        os::{
            fd::AsRawFd,
            unix::{ffi::OsStrExt, process::CommandExt},
        },
        path::{Path, PathBuf},
        process::{Child, Command, Stdio},
        thread,
        time::{Duration, Instant},
    };

    const TIMEOUT: Duration = Duration::from_secs(5);
    const OUTPUT_LIMIT: usize = 64 * 1024;
    const BEGIN: &[u8] = b"__BYTEBITE_CODE_PATH_BEGIN__";
    const END: &[u8] = b"__BYTEBITE_CODE_PATH_END__";
    const POSIX_CAPTURE: &str = "printf '\n%s\n' '__BYTEBITE_CODE_PATH_BEGIN__'; /usr/bin/printenv PATH; printf '%s\n' '__BYTEBITE_CODE_PATH_END__'";
    const NU_CAPTURE: &str = "print ''; print '__BYTEBITE_CODE_PATH_BEGIN__'; ^/usr/bin/printenv PATH; print '__BYTEBITE_CODE_PATH_END__'";

    pub(super) fn login_path() -> OsString {
        let inherited = env::var_os("PATH");
        let home = env::var_os("HOME").map(PathBuf::from);
        let shell = env::var_os("SHELL");
        let deadline = Instant::now() + TIMEOUT;
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        // Account lookup and exec can wait on the OS. Publish the fallback even
        // if a worker remains stuck and ignore any result after this deadline.
        let _ = thread::Builder::new()
            .name("login-shell-probe".into())
            .spawn(move || {
                let _ = sender.send(preferred_path(shell, deadline));
            });
        let preferred = receiver
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok()
            .flatten();
        merge(preferred.as_deref(), inherited.as_deref(), home.as_deref())
    }

    fn preferred_path(shell: Option<OsString>, deadline: Instant) -> Option<OsString> {
        let mut tried = HashSet::new();
        let mut read = |shell: PathBuf| {
            if !shell.is_absolute() || !tried.insert(shell.clone()) {
                return None;
            }
            shell_path(&shell, deadline)
        };
        let preferred = shell.map(PathBuf::from).and_then(&mut read).or_else(|| {
            (Instant::now() < deadline)
                .then(user_shell)
                .flatten()
                .and_then(&mut read)
        });
        #[cfg(target_os = "linux")]
        {
            preferred.or_else(|| read("/bin/bash".into()))
        }
        #[cfg(target_os = "macos")]
        {
            preferred.or_else(|| read("/bin/zsh".into())).or_else(|| {
                let output = capture(
                    Path::new("/bin/launchctl"),
                    &["getenv", "PATH"],
                    deadline.min(Instant::now() + Duration::from_secs(2)),
                )?;
                path_value(output.trim_ascii())
            })
        }
    }

    fn user_shell() -> Option<PathBuf> {
        let mut entry = std::mem::MaybeUninit::<libc::passwd>::uninit();
        let mut result = std::ptr::null_mut();
        let mut buffer = [0u8; 16 * 1024];
        // SAFETY: getpwuid_r fills entry and points its fields into buffer.
        let user = unsafe {
            if libc::getpwuid_r(
                libc::geteuid(),
                entry.as_mut_ptr(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                &mut result,
            ) != 0
                || result.is_null()
            {
                return None;
            }
            result.as_ref()?
        };
        if user.pw_shell.is_null() {
            return None;
        }
        // SAFETY: a non-null shell field returned by getpwuid_r is a C string.
        let shell = unsafe { CStr::from_ptr(user.pw_shell) };
        Some(OsStr::from_bytes(shell.to_bytes()).into())
    }

    fn shell_path(shell: &Path, deadline: Instant) -> Option<OsString> {
        let command = if shell
            .file_name()
            .and_then(OsStr::to_str)
            .is_some_and(|name| name == "nu" || name == "nushell")
        {
            NU_CAPTURE
        } else {
            POSIX_CAPTURE
        };
        let output = capture(shell, &["-ilc", command], deadline)?;
        parse(&output)
    }

    fn parse(output: &[u8]) -> Option<OsString> {
        let mut lines = output.split(|byte| *byte == b'\n');
        let candidate = lines
            .find(|line| *line == BEGIN)
            .and_then(|_| lines.next())?;
        if lines.next()? != END || lines.any(|line| line == BEGIN || line == END) {
            return None;
        }
        path_value(candidate)
    }

    fn path_value(bytes: &[u8]) -> Option<OsString> {
        if bytes.is_empty() || bytes.iter().any(u8::is_ascii_control) {
            return None;
        }
        let path = OsStr::from_bytes(bytes);
        env::split_paths(path)
            .any(|entry| entry.is_absolute())
            .then(|| path.to_owned())
    }

    fn merge(
        preferred: Option<&OsStr>,
        inherited: Option<&OsStr>,
        home: Option<&Path>,
    ) -> OsString {
        let mut seen = HashSet::new();
        let entries = [preferred, inherited]
            .into_iter()
            .flatten()
            .flat_map(env::split_paths)
            .chain(
                home.filter(|entry| entry.is_absolute())
                    .into_iter()
                    .flat_map(|home| {
                        [".local/bin", ".cargo/bin", "bin"].map(|entry| home.join(entry))
                    }),
            )
            .chain(
                [
                    #[cfg(target_os = "macos")]
                    "/opt/homebrew/bin",
                    #[cfg(target_os = "linux")]
                    "/snap/bin",
                    "/usr/local/bin",
                    "/usr/bin",
                    "/bin",
                    "/usr/sbin",
                    "/sbin",
                ]
                .map(PathBuf::from),
            )
            .filter(|entry| {
                entry.is_absolute()
                    && !entry
                        .as_os_str()
                        .as_bytes()
                        .iter()
                        .any(u8::is_ascii_control)
                    && !entry.as_os_str().as_bytes().contains(&b':')
                    && seen.insert(entry.clone())
            });
        env::join_paths(entries).expect("path entries have no delimiters")
    }

    fn capture(executable: &Path, arguments: &[&str], deadline: Instant) -> Option<Vec<u8>> {
        if Instant::now() >= deadline {
            return None;
        }
        let mut command = Command::new(executable);
        command
            .args(arguments)
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        // SAFETY: setsid detaches the probe without allocating or invoking user code.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(())
                }
            });
        }
        let mut child = command.spawn().ok()?;
        let output = read_capture(&mut child, deadline);
        if output.is_none() {
            terminate(child);
        }
        output
    }

    fn read_capture(child: &mut Child, deadline: Instant) -> Option<Vec<u8>> {
        let mut stdout = child.stdout.take()?;
        // SAFETY: fcntl runs on the live stdout descriptor owned by stdout.
        if unsafe { libc::fcntl(stdout.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) } < 0 {
            return None;
        }
        let mut result = Vec::new();
        let mut bytes = [0; 4096];
        let mut eof = false;
        while Instant::now() < deadline {
            if eof {
                match child.try_wait() {
                    Ok(Some(status)) if status.success() => return Some(result),
                    // The PID may already be released after a failed wait.
                    Ok(Some(_)) | Err(_) => return Some(Vec::new()),
                    Ok(None) => {}
                }
            } else {
                match stdout.read(&mut bytes) {
                    Ok(0) => eof = true,
                    Ok(count) if result.len() + count <= OUTPUT_LIMIT => {
                        result.extend_from_slice(&bytes[..count]);
                        continue;
                    }
                    Ok(_) => return None,
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => return None,
                }
            }
            thread::sleep(
                Duration::from_millis(10).min(deadline.saturating_duration_since(Instant::now())),
            );
        }
        None
    }

    fn terminate(mut child: Child) {
        // SAFETY: setsid made this child the probe's process group leader.
        // Its PID has not been reaped, so it cannot name an unrelated process group.
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGKILL);
        }
        let _ = thread::Builder::new()
            .name("reap-provider-path".into())
            .spawn(move || {
                let _ = child.wait();
            });
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn preserves_path_order_and_ignores_other_shell_output() {
            let noisy = b"banner\nPATH=/not-a-result\n__BYTEBITE_CODE_PATH_BEGIN__\n/shell/bin::/usr/bin:.:/shell/bin\n__BYTEBITE_CODE_PATH_END__\nUNRELATED=sensitive\n";
            let captured = parse(noisy).unwrap();
            let combined = merge(
                Some(&captured),
                Some(OsStr::new("/inherited/bin:/usr/bin:relative")),
                Some(Path::new("/fixture/home")),
            );
            let paths = env::split_paths(&combined).collect::<Vec<_>>();
            assert_eq!(
                &paths[..4],
                [
                    "/shell/bin",
                    "/usr/bin",
                    "/inherited/bin",
                    "/fixture/home/.local/bin"
                ]
                .map(PathBuf::from)
            );
            assert!(paths.iter().all(|path| path.is_absolute()));
            assert!(parse(&[noisy.as_slice(), noisy.as_slice()].concat()).is_none());
            assert!(
                parse(b"__BYTEBITE_CODE_PATH_BEGIN__\nrelative\n__BYTEBITE_CODE_PATH_END__")
                    .is_none()
            );
        }

        #[test]
        fn bounds_noisy_and_hung_probes_and_drops_failed_output() {
            assert!(
                capture(
                    Path::new("/bin/sh"),
                    &["-c", "printf /should-not-use; exit 2"],
                    Instant::now() + Duration::from_secs(1)
                )
                .unwrap()
                .is_empty()
            );
            assert!(
                capture(
                    Path::new("/bin/sh"),
                    &["-c", "exec /usr/bin/yes"],
                    Instant::now() + Duration::from_secs(1)
                )
                .is_none()
            );
            let start = Instant::now();
            assert!(
                capture(
                    Path::new("/bin/sh"),
                    &["-c", "/bin/sleep 10 & wait"],
                    start + Duration::from_millis(80)
                )
                .is_none()
            );
            assert!(start.elapsed() < Duration::from_secs(1));
        }
    }
}
