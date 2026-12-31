//! One kernel notification that a job's root process exited, so nothing asks
//! about the process on a timer: a kqueue on macOS, the pidfd on Linux and a
//! registered wait on the process handle on Windows. Ordinary ends already
//! arrive as the end of the root's output; this covers a root whose
//! descendant keeps that output open.
use std::{
    io,
    sync::{Arc, OnceLock},
    time::Duration,
};
use tokio::time::{Instant, sleep, sleep_until};

/// How often the process is asked about when the system could not register
/// the notification, such as with no descriptor left.
const FALLBACK_POLL: Duration = Duration::from_secs(2);
/// How long an idle runtime's last output may still arrive after the exit.
const IDLE_DRAIN: Duration = Duration::from_secs(1);

/// Clones share one registration, which lasts as long as any of them.
#[derive(Clone)]
pub struct RootExit(Arc<Watched>);

struct Watched {
    notice: Option<platform::Notice>,
    exited: Box<dyn Fn() -> bool + Send + Sync>,
    drain_from: OnceLock<Instant>,
}

impl RootExit {
    /// `register` begins the notification. `exited` asks about the process
    /// itself: once after the registration, for an exit that came before it
    /// and for a PID that names another process by then, and on the timer
    /// when there is no notification.
    pub(crate) fn new(
        register: impl FnOnce() -> io::Result<platform::Notice>,
        exited: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Self {
        let notice = register().ok();
        if let Some(notice) = &notice
            && exited()
        {
            notice.settle();
        }
        Self(Arc::new(Watched {
            notice,
            exited: Box::new(exited),
            drain_from: OnceLock::new(),
        }))
    }

    /// Resolves once the root has exited, and at once from then on. A wait
    /// dropped and started again loses nothing.
    pub async fn wait(&self) {
        if let Some(notice) = &self.0.notice
            && notice.wait().await.is_ok()
        {
            return;
        }
        while !(self.0.exited)() {
            sleep(FALLBACK_POLL).await;
        }
    }

    /// Resolves a second after the exit, for an idle wait that also reads the
    /// output: an ordinary exit ends that output first, with all it held. The
    /// second is counted once, however often the wait is started again.
    pub async fn wait_drained(&self) {
        self.wait().await;
        let from = *self.0.drain_from.get_or_init(Instant::now);
        sleep_until(from + IDLE_DRAIN).await;
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) mod platform {
    use super::io;
    use std::sync::{Mutex, PoisonError};
    use tokio::io::{Interest, unix::AsyncFd};

    #[cfg(target_os = "macos")]
    pub(crate) use mac::ExitQueue as Source;
    #[cfg(target_os = "linux")]
    pub(crate) type Source = crate::linux::process::Process;

    pub(crate) struct Notice {
        source: AsyncFd<Source>,
        /// The queue hands its one event to whichever wait collects it
        /// first; the others find it here.
        fired: Mutex<bool>,
    }

    impl Notice {
        pub fn new(source: Source) -> io::Result<Self> {
            // `AsyncFd` panics outside a runtime.
            tokio::runtime::Handle::try_current().map_err(io::Error::other)?;
            Ok(Self {
                // SAFETY: the source owns its descriptor, which stays open
                // and the same until the `AsyncFd` drops it.
                source: unsafe { AsyncFd::register_with_interest(source, Interest::READABLE) }?,
                fired: Mutex::new(false),
            })
        }

        pub fn settle(&self) {
            *self.fired.lock().unwrap_or_else(PoisonError::into_inner) = true;
        }

        fn fired(&self) -> bool {
            *self.fired.lock().unwrap_or_else(PoisonError::into_inner)
        }

        fn collect(&self) -> bool {
            let mut fired = self.fired.lock().unwrap_or_else(PoisonError::into_inner);
            *fired = *fired || self.source.get_ref().exited();
            *fired
        }

        pub async fn wait(&self) -> io::Result<()> {
            while !self.fired() {
                let mut ready = self.source.readable().await?;
                if !self.collect() {
                    ready.clear_ready();
                }
            }
            Ok(())
        }
    }

    #[cfg(target_os = "macos")]
    pub(crate) mod mac {
        use super::io;
        use std::{
            os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
            ptr::{null, null_mut},
            time::Duration,
        };

        /// A kqueue holding the exit of one process, which need not be a
        /// child. It is readable once the process exits.
        pub(crate) struct ExitQueue(OwnedFd);

        impl AsRawFd for ExitQueue {
            fn as_raw_fd(&self) -> RawFd {
                self.0.as_raw_fd()
            }
        }

        impl ExitQueue {
            /// Fails with `ESRCH` when the process has already exited.
            pub fn new(pid: u32) -> io::Result<Self> {
                // SAFETY: plain call; the result is checked.
                let raw = unsafe { libc::kqueue() };
                if raw < 0 {
                    return Err(io::Error::last_os_error());
                }
                // SAFETY: a new descriptor that nothing else owns. macOS
                // never inherits a kqueue into a child.
                let queue = Self(unsafe { OwnedFd::from_raw_fd(raw) });
                let exit = libc::kevent {
                    ident: pid as usize,
                    filter: libc::EVFILT_PROC,
                    flags: libc::EV_ADD | libc::EV_ONESHOT,
                    fflags: libc::NOTE_EXIT,
                    data: 0,
                    udata: null_mut(),
                };
                // SAFETY: one initialized change and no event list.
                if unsafe { libc::kevent(raw, &exit, 1, null_mut(), 0, null()) } < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(queue)
            }

            pub fn exited(&self) -> bool {
                self.exited_within(Duration::ZERO)
            }

            /// Block until the process exits or `limit` passes; whether it
            /// exited. True only once: the event is collected.
            pub fn exited_within(&self, limit: Duration) -> bool {
                let limit = libc::timespec {
                    tv_sec: limit.as_secs() as libc::time_t,
                    tv_nsec: limit.subsec_nanos() as libc::c_long,
                };
                // SAFETY: an all-zero kevent is a valid value to overwrite.
                let mut event: libc::kevent = unsafe { std::mem::zeroed() };
                // SAFETY: no change list, room for one event and a live
                // timeout.
                unsafe { libc::kevent(self.as_raw_fd(), null(), 0, &mut event, 1, &limit) > 0 }
            }
        }
    }
}

#[cfg(windows)]
pub(crate) mod platform {
    use super::io;
    use std::{
        ffi::c_void,
        os::windows::io::{AsRawHandle, OwnedHandle},
        ptr::null_mut,
    };
    use tokio::sync::watch;
    use windows_sys::Win32::{
        Foundation::{HANDLE, INVALID_HANDLE_VALUE},
        System::Threading::{
            INFINITE, RegisterWaitForSingleObject, UnregisterWaitEx, WT_EXECUTEINWAITTHREAD,
            WT_EXECUTEONLYONCE,
        },
    };

    /// A wait on the process handle in the system's thread pool.
    pub(crate) struct Notice {
        wait: HANDLE,
        exited: *mut watch::Sender<bool>,
        /// Held so the handle outlives the wait on it.
        _process: OwnedHandle,
    }
    // SAFETY: the wait handle may be closed from any thread, and the sender
    // behind the pointer is `Sync` and freed only after the wait has ended.
    unsafe impl Send for Notice {}
    // SAFETY: as above; shared use only borrows the sender.
    unsafe impl Sync for Notice {}

    unsafe extern "system" fn process_exited(context: *mut c_void, _timed_out: bool) {
        // SAFETY: `context` is the sender given at registration, which
        // `Notice` frees only after `UnregisterWaitEx` saw this call return.
        unsafe { &*context.cast::<watch::Sender<bool>>() }.send_replace(true);
    }

    impl Notice {
        pub fn new(process: OwnedHandle) -> io::Result<Self> {
            let exited = Box::into_raw(Box::new(watch::Sender::new(false)));
            let mut wait: HANDLE = null_mut();
            // SAFETY: `process` is a live handle with wait rights; the
            // context stays allocated until the wait is unregistered.
            let registered = unsafe {
                RegisterWaitForSingleObject(
                    &mut wait,
                    process.as_raw_handle(),
                    Some(process_exited),
                    exited.cast(),
                    INFINITE,
                    WT_EXECUTEINWAITTHREAD | WT_EXECUTEONLYONCE,
                )
            };
            if registered == 0 {
                let error = io::Error::last_os_error();
                // SAFETY: nothing was registered, so nothing else uses it.
                drop(unsafe { Box::from_raw(exited) });
                return Err(error);
            }
            Ok(Self {
                wait,
                exited,
                _process: process,
            })
        }

        fn sender(&self) -> &watch::Sender<bool> {
            // SAFETY: allocated in `new` and freed only in `drop`.
            unsafe { &*self.exited }
        }

        pub fn settle(&self) {
            self.sender().send_replace(true);
        }

        pub async fn wait(&self) -> io::Result<()> {
            let mut exited = self.sender().subscribe();
            exited
                .wait_for(|exited| *exited)
                .await
                .map(|_| ())
                .map_err(io::Error::other)
        }
    }

    impl Drop for Notice {
        fn drop(&mut self) {
            // SAFETY: a wait this value registered, ended once. An invalid
            // handle value as the event waits for a running callback, which
            // only sets a flag.
            unsafe { UnregisterWaitEx(self.wait, INVALID_HANDLE_VALUE) };
            // SAFETY: the callback can no longer run.
            drop(unsafe { Box::from_raw(self.exited) });
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub(crate) mod platform {
    pub(crate) enum Notice {}
    impl Notice {
        pub fn settle(&self) {}
        pub async fn wait(&self) -> super::io::Result<()> {
            match *self {}
        }
    }
}
