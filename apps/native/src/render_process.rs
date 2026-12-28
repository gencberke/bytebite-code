//! Pure document renderers receive a byte stream, no session, profile or
//! workspace path. Dropping the last view closes the pipe and kills its child.
use std::{process::Stdio, time::Duration};
use tokio::process::{Child, Command};

#[derive(Clone, Copy)]
pub(crate) enum Renderer {
    Illustration,
    Document,
}
impl Renderer {
    fn flag(self) -> &'static str {
        match self {
            Self::Illustration => "--render-illustration",
            Self::Document => "--render-pdf",
        }
    }
}

/// Called before creating the runtime, engine or window. A render process
/// cannot accidentally become a second writer when a document is invalid.
pub fn run_if_requested() {
    let Some(arg) = std::env::args_os().nth(1) else {
        return;
    };
    let Some(mode) = [Renderer::Illustration, Renderer::Document]
        .into_iter()
        .find(|m| arg == m.flag())
    else {
        return;
    };
    if !apply_limits() {
        std::process::exit(1);
    }
    let ok = match mode {
        Renderer::Illustration => crate::message::render_illustration(),
        Renderer::Document => crate::inspector::render_document(),
    };
    std::process::exit(if ok { 0 } else { 1 });
}

fn apply_limits() -> bool {
    #[cfg(unix)]
    {
        let no_core = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: no pointers escape and both limits affect only this child.
        if unsafe { libc::setrlimit(libc::RLIMIT_CORE, &no_core) } != 0 {
            return false;
        }
        #[cfg(target_os = "linux")]
        {
            // The renderer does not initialize the desktop libraries or GPU.
            let cap = 1_024 * 1_024 * 1_024;
            let memory = libc::rlimit {
                rlim_cur: cap,
                rlim_max: cap,
            };
            // SAFETY: the limit is valid for this process, with no inheritance.
            if unsafe { libc::setrlimit(libc::RLIMIT_AS, &memory) } != 0 {
                return false;
            }
        }
    }
    true
}

pub(crate) struct Process {
    pub child: Child,
    _scratch: tempfile::TempDir,
}

impl Process {
    pub fn launch(mode: Renderer) -> Option<Self> {
        let scratch = tempfile::tempdir().ok()?;
        let mut cmd = Command::new(std::env::current_exe().ok()?);
        cmd.arg(mode.flag())
            .current_dir(scratch.path())
            .env_clear()
            .env("HOME", scratch.path())
            .env("XDG_CACHE_HOME", scratch.path())
            .env("TMPDIR", scratch.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            cmd.creation_flags(0x08000000)
                .env("TEMP", scratch.path())
                .env("TMP", scratch.path());
            for name in ["SYSTEMROOT", "WINDIR"] {
                if let Some(value) = std::env::var_os(name) {
                    cmd.env(name, value);
                }
            }
        }
        Some(Self {
            child: cmd.spawn().ok()?,
            _scratch: scratch,
        })
    }
}

// Watch private memory only during parsing or drawing, with no idle polling.
// On timeout or excessive allocation the caller drops the in-flight process.
// The child does not use an allocator shared with the desktop.
pub(crate) async fn bounded<T>(
    pid: u32,
    timeout: Duration,
    work: impl Future<Output = Option<T>>,
) -> Option<T> {
    let watch = async move {
        loop {
            tokio::time::sleep(Duration::from_millis(80)).await;
            let bytes = tokio::task::spawn_blocking(move || {
                bytebite_code_runtime::process_usage::read_owned(&Default::default(), Some(pid))
                    .ok()?
                    .readings
                    .into_iter()
                    .find(|p| p.pid == pid)
                    .map(|p| p.footprint)
            })
            .await;
            if matches!(bytes, Ok(Some(n)) if n > 640 * 1024 * 1024) {
                break;
            }
        }
    };
    tokio::select! {
        result=work=>result,
        _=watch=>None,
        _=tokio::time::sleep(timeout)=>None,
    }
}
