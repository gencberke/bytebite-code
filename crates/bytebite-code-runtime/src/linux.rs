//! Linux ownership uses a private subreaper, independent of process groups,
//! service managers and cgroup delegation. Its control socket has just one
//! writer, the host. Closing it (including host death) starts the kill sweep.
//! An authenticated datagram permits startup recovery without ever
//! treating a PID from disk as permission to signal a process.
mod memory_arenas;
pub(crate) mod process;
mod supervisor;
use super::*;
use crate::{
    root_exit::platform::Notice,
    stderr_tail::StderrCapture,
    unix::{JobMode, check_launch_values},
};
pub use memory_arenas::{app_only_variable, limit_memory_arenas};
use process::{Process, descendants, gone};
use std::{
    collections::HashMap,
    fs::File,
    io::{self, Read},
    net::Shutdown,
    os::{
        fd::{AsRawFd, OwnedFd},
        linux::net::SocketAddrExt,
        unix::{
            net::{SocketAddr, UnixDatagram, UnixStream as Socket},
            process::CommandExt,
        },
    },
    process::{Child, Command, Stdio},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
};

pub type Input = UnixStream;
pub type Output = UnixStream;
const LIMIT: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(5);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Token {
    supervisor: Identity,
    root: Identity,
    boot: String,
    recovery_key: [u8; 32],
}

pub struct Job {
    pub root: Identity,
    supervisor: Option<Child>,
    owner: Option<Identity>,
    control: Option<Socket>,
    registry: Option<Arc<dyn RuntimeRegistry>>,
    stderr: Option<StderrCapture>,
    pub(super) cleaned: bool,
    pub(super) retry_off_worker: bool,
    pub(super) exit_grace: Option<ExitGrace>,
}

// Like Windows, resource sampling only visits the launches this host owns.
static OWNERS: LazyLock<Mutex<HashMap<u64, Identity>>> = LazyLock::new(Default::default);
pub(crate) fn owner(coalition: u64) -> Option<Identity> {
    OWNERS.lock().unwrap().get(&coalition).cloned()
}
fn name(coalition: u64) -> String {
    format!("bytebite-code.runtime.{coalition:016x}")
}
fn address(coalition: u64) -> io::Result<SocketAddr> {
    SocketAddr::from_abstract_name(name(coalition).as_bytes())
}
fn boot() -> Result<String, String> {
    std::fs::read_to_string("/proc/sys/kernel/random/boot_id").map_err(error)
}
fn exited(root: &Identity) -> bool {
    ended(Process::open(root.pid), root)
}
/// Only a missing process or another one under the PID is an exit. After any
/// other failure the root may well be running, so it is asked about again.
fn ended(found: io::Result<Process>, root: &Identity) -> bool {
    match found {
        Ok(process) => process.id.unique_id != root.unique_id,
        Err(error) => gone(&error),
    }
}
fn error(e: io::Error) -> String {
    format!("Provider runtime: {e}")
}
fn channel() -> io::Result<(UnixStream, Stdio)> {
    let (host, child) = Socket::pair()?;
    host.set_nonblocking(true)?;
    Ok((
        UnixStream::from_std(host)?,
        Stdio::from(OwnedFd::from(child)),
    ))
}

impl Job {
    pub(super) fn released() -> Self {
        Self {
            root: Identity {
                pid: 0,
                unique_id: 0,
                pid_version: 0,
                coalition: 0,
            },
            supervisor: None,
            owner: None,
            control: None,
            registry: None,
            stderr: None,
            cleaned: true,
            retry_off_worker: false,
            exit_grace: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn spawn_mode(
        executable: &Path,
        workspace: &Path,
        arguments: &[&str],
        registry: Option<Arc<dyn RuntimeRegistry>>,
        home_environment: Option<(&str, &Path)>,
        values: &[(&str, &str)],
        mode: JobMode,
        policy: ProcessPolicy,
    ) -> Result<(Self, Input, Output), String> {
        check_launch_values(home_environment, values)?;
        let path_environment = provider_path().await;
        let executable = executable.to_path_buf();
        let workspace = workspace.to_path_buf();
        let arguments: Vec<String> = arguments.iter().map(|a| (*a).to_owned()).collect();
        let home_environment =
            home_environment.map(|(key, home)| (key.to_owned(), home.to_path_buf()));
        let values: Vec<(String, String)> = values
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        let protocol = matches!(mode, JobMode::Protocol);
        let interactive = matches!(mode, JobMode::Protocol | JobMode::Request);
        let capture_stderr = matches!(mode, JobMode::Protocol | JobMode::CapturedProbe);
        let exit_grace = policy.exit_grace.map(|mut grace| {
            if !interactive {
                grace.after_input_closed = Duration::ZERO;
            }
            grace
        });
        let (control, peer) = Socket::pair().map_err(error)?;
        control.set_nonblocking(true).map_err(error)?;
        let mut gate = UnixStream::from_std(control.try_clone().map_err(error)?).map_err(error)?;
        let (input, stdin) = channel().map_err(error)?;
        let (output, stdout) = channel().map_err(error)?;
        let (stderr_capture, stderr_stdio) = if capture_stderr {
            let (capture, stderr) = channel().map_err(error)?;
            (Some(StderrCapture::start(capture)), Some(stderr))
        } else {
            (None, None)
        };
        let launch_home = home_environment.clone();
        // Process creation and durable ownership setup block; keep them off
        // the async workers. The launcher waits for the authorization byte
        // before the provider runs.
        let (mut job, recovery_key, coalition) = launch_step(
            move || -> Result<(Job, [u8; 32], u64), String> {
                let current = std::env::current_exe().map_err(error)?;
                let parent = current.parent().ok_or("Missing application directory")?;
                let launcher = [
                    parent.join("bytebite-code-launcher"),
                    parent.join("../bytebite-code-launcher"),
                ]
                .into_iter()
                .find(|p| p.is_file())
                .ok_or("Provider runtime launcher is missing. Build the application runtime and retry.")?;
                let mut random = [0; 8];
                let mut recovery_key = [0; 32];
                File::open("/dev/urandom")
                    .and_then(|mut f| {
                        f.read_exact(&mut random)?;
                        f.read_exact(&mut recovery_key)
                    })
                    .map_err(error)?;
                let coalition = u64::from_ne_bytes(random).max(1);
                let fd = peer.as_raw_fd();
                let mut command = Command::new(launcher);
                command
                    .arg(fd.to_string())
                    .arg(coalition.to_string())
                    .arg(if protocol { "protocol" } else { "probe" })
                    .arg(&executable)
                    .args(arguments.iter().map(String::as_str))
                    .current_dir(&workspace)
                    .stdin(if interactive { stdin } else { Stdio::null() })
                    .stdout(stdout);
                let mut job = Self::released();
                job.control = Some(control);
                if let Some(stderr) = stderr_stdio {
                    command.stderr(stderr);
                } else {
                    command.stderr(Stdio::null());
                }
                if let Some(withheld) = policy.withheld_environment {
                    for (key, _) in std::env::vars_os() {
                        if withheld(&key) {
                            command.env_remove(key);
                        }
                    }
                }
                if let Some(name) = app_only_variable() {
                    command.env_remove(name);
                }
                if let Some(path) = path_environment {
                    command.env("PATH", path);
                }
                if let Some((key, home)) = &launch_home {
                    command.env(key.as_str(), home.as_os_str());
                }
                command.envs(
                    values
                        .iter()
                        .map(|(key, value)| (key.as_str(), value.as_str())),
                );
                // SAFETY: setsid isolates the supervisor from terminal signals.
                // Only the forked child clears CLOEXEC on its own socket copy.
                unsafe {
                    command.pre_exec(move || {
                        if libc::setsid() < 0 || libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                            return Err(io::Error::last_os_error());
                        }
                        Ok(())
                    });
                }
                job.supervisor = Some(command.spawn().map_err(error)?);
                job.cleaned = false;
                drop(command);
                drop(peer);
                Ok((job, recovery_key, coalition))
            },
        )
        .await??;
        job.stderr = stderr_capture;
        // Never expose the recovery capability in arguments or environment.
        let pid = tokio::time::timeout(Duration::from_secs(5), async {
            gate.write_all(&recovery_key).await?;
            gate.read_u32().await
        })
        .await
        .map_err(|_| "Provider launcher did not respond")?
        .map_err(error)?;
        let (job, gate) = launch_step(move || -> Result<(Job, UnixStream), String> {
            let mut owner = Process::open(job.supervisor.as_ref().unwrap().id())
                .map_err(error)?
                .id;
            owner.coalition = coalition;
            let child = Process::open(pid).map_err(error)?;
            if child.parent != owner.pid {
                return Err("Provider runtime has a different owner".into());
            }
            job.root = child.id;
            job.root.coalition = coalition;
            job.owner = Some(owner.clone());
            OWNERS.lock().unwrap().insert(coalition, owner.clone());
            if let Some(registry) = registry {
                let token = Token {
                    supervisor: owner,
                    root: job.root.clone(),
                    boot: boot()?,
                    recovery_key,
                };
                registry.store(
                    &name(coalition),
                    &serde_json::to_string(&token).map_err(|e| e.to_string())?,
                )?;
                job.registry = Some(registry);
            }
            if let Some((_, home)) = &home_environment
                && !bytebite_code_contracts::path_spelling::canonical(home)
                    .is_ok_and(|resolved| resolved == home.as_path() && resolved.is_dir())
            {
                return Err("The configured provider directory is missing or has changed. Restore it and retry.".into());
            }
            Ok((job, gate))
        })
        .await??;
        gate.writable().await.map_err(error)?;
        let (mut job, mut gate) = launch_step(move || -> Result<(Job, UnixStream), String> {
            {
                let mut start = || match gate.try_write(b"A").map_err(error)? {
                    1 => Ok(()),
                    _ => Err("Provider launch pipe closed before authorization".into()),
                };
                match &job.registry {
                    Some(registry) => registry.authorize_start(&mut start)?,
                    None => start()?,
                }
            }
            Ok((job, gate))
        })
        .await??;
        job.exit_grace = exit_grace;
        if protocol {
            let errno = tokio::time::timeout(Duration::from_secs(5), gate.read_i32())
                .await
                .map_err(|_| "Provider executable did not start in time")?
                .map_err(error)?;
            if errno != 0 {
                return Err(format!(
                    "Could not execute Provider: {}",
                    io::Error::from_raw_os_error(errno)
                ));
            }
        }
        drop(gate);
        let control = job.control.as_ref().unwrap();
        control.set_nonblocking(false).map_err(error)?;
        control.set_read_timeout(Some(LIMIT)).map_err(error)?;
        Ok((job, input, output))
    }

    pub fn version_status(&self) -> Result<VersionStatus, String> {
        let mut bytes = [0; 4];
        let mut socket = self.control.as_ref().ok_or("Provider runtime is closed")?;
        socket.read_exact(&mut bytes).map_err(error)?;
        let status = i32::from_be_bytes(bytes);
        Ok(VersionStatus {
            success: status == -1,
            error: (status > 0).then(|| io::Error::from_raw_os_error(status).to_string()),
        })
    }
    pub fn root_exited(&self) -> bool {
        exited(&self.root)
    }
    /// Told when the root exits. Taken once per runtime and kept.
    pub fn root_exit(&self) -> RootExit {
        let root = self.root.clone();
        let register = || {
            let process = Process::open(root.pid)?;
            // Never watch a process that took over the PID.
            if process.id.unique_id != root.unique_id {
                return Err(io::ErrorKind::NotFound.into());
            }
            Notice::new(process)
        };
        RootExit::new(register, {
            let root = root.clone();
            move || exited(&root)
        })
    }
    pub fn set_exit_grace(&mut self, grace: Option<ExitGrace>) {
        self.exit_grace = grace;
    }
    pub fn latest_stderr_line(&self) -> Option<String> {
        self.stderr.as_ref()?.latest()
    }
    pub async fn failure_detail(&mut self) -> Option<String> {
        self.stderr.take()?.finish().await
    }
    pub fn members(&self) -> Result<Vec<Identity>, String> {
        let Some(owner) = &self.owner else {
            return Ok(Vec::new());
        };
        Ok(descendants(owner)
            .map_err(error)?
            .into_iter()
            .map(|p| p.id)
            .collect())
    }
    pub(super) fn let_exit(&self, grace: ExitGrace) {
        let deadline = Instant::now() + grace.after_input_closed;
        while !self.root_exited() && Instant::now() < deadline {
            std::thread::sleep(POLL);
        }
        self.terminate(grace.after_terminate);
    }
    fn terminate(&self, limit: Duration) {
        let Some(owner) = &self.owner else {
            return;
        };
        let deadline = Instant::now() + limit;
        if let Ok(processes) = descendants(owner) {
            for process in &processes {
                let _ = process.signal(libc::SIGTERM);
            }
            while processes.iter().any(|p| !p.exited()) && Instant::now() < deadline {
                std::thread::sleep(POLL);
            }
        }
    }
    pub(super) fn end_cancelled(&mut self) -> Result<(), String> {
        if let Some(grace) = self.exit_grace {
            self.terminate(grace.after_terminate);
        }
        self.cleanup()
    }
    pub fn cleanup(&mut self) -> Result<(), String> {
        if self.cleaned {
            return Ok(());
        }
        if let Some(control) = self.control.take() {
            let _ = control.shutdown(Shutdown::Both);
        }
        if let Some(child) = &mut self.supervisor {
            let deadline = Instant::now() + LIMIT;
            loop {
                if let Some(status) = child.try_wait().map_err(error)? {
                    if !status.success() {
                        return Err(format!(
                            "Provider supervisor exited unexpectedly ({status})"
                        ));
                    }
                    break;
                }
                if Instant::now() >= deadline {
                    return Err("Provider work did not stop in time".into());
                }
                std::thread::sleep(POLL);
            }
        }
        self.supervisor = None;
        self.owner = None;
        OWNERS.lock().unwrap().remove(&self.root.coalition);
        if let Some(registry) = &self.registry {
            registry.remove(&name(self.root.coalition))?;
        }
        self.cleaned = true;
        Ok(())
    }

    pub fn reap(token: &str) -> Result<(), String> {
        Self::reap_with_observer(token, &mut |_, _, _| {})
    }
    pub fn reap_with_observer(
        token: &str,
        observer: &mut dyn FnMut(&Identity, i32, SignalOutcome),
    ) -> Result<(), String> {
        let record: Token = serde_json::from_str(token)
            .map_err(|e| format!("Invalid owned runtime record: {e}"))?;
        let owner = &record.supervisor;
        if owner.coalition == 0 || owner.coalition != record.root.coalition {
            return Err("Invalid owned runtime identity".into());
        }
        if record.boot != boot()? {
            return Ok(());
        }
        // A missing supervisor does not prove its provider exited: an
        // executable can clear its own parent-death signal. Keep the record
        // if the root is still running or its identity cannot be checked.
        let check_root = || match Process::open(record.root.pid) {
            Ok(p) if p.id.unique_id == record.root.unique_id => {
                Err("Provider work survived its supervisor".to_string())
            }
            Ok(_) => Ok(()),
            Err(e) if gone(&e) => Ok(()),
            Err(e) => Err(error(e)),
        };
        let process = match Process::open(owner.pid) {
            Ok(p) if p.id.unique_id == owner.unique_id => p,
            Ok(_) => return check_root(),
            Err(e) if gone(&e) => return check_root(),
            Err(e) => return Err(error(e)),
        };
        let members = descendants(owner).map_err(error)?;
        let request = UnixDatagram::unbound().map_err(error)?;
        request.set_nonblocking(true).map_err(error)?;
        // A crash may have started the sweep already. The supervisor's
        // exit, not successful delivery, confirms completion.
        let _ = request.send_to_addr(
            &record.recovery_key,
            &address(owner.coalition).map_err(error)?,
        );
        let deadline = Instant::now() + LIMIT;
        while !process.exited() {
            if Instant::now() >= deadline {
                return Err("Provider recovery did not finish in time".into());
            }
            std::thread::sleep(POLL);
        }
        for p in members {
            if !p.exited() {
                return Err("Provider work survived its supervisor".into());
            }
            observer(&p.id, libc::SIGKILL, SignalOutcome::Sent);
        }
        check_root()
    }
}

pub fn launcher() -> Result<(), String> {
    supervisor::run().map_err(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_look_at_a_running_root_is_not_its_exit() {
        let pid = std::process::id();
        let root = Process::open(pid).unwrap().id;
        let failed = |code| Err(io::Error::from_raw_os_error(code));
        for code in [libc::EMFILE, libc::ENFILE, libc::EACCES] {
            assert!(!ended(failed(code), &root), "{code}");
        }
        assert!(!ended(Process::open(pid), &root));
        assert!(ended(failed(libc::ESRCH), &root));
        assert!(ended(failed(libc::ENOENT), &root));
        let earlier = Identity {
            unique_id: root.unique_id ^ 1,
            ..root
        };
        assert!(ended(Process::open(pid), &earlier));
    }
}
