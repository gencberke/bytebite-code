//! Each card owns a fresh WebView2 user data folder. Closing the controller
//! does not synchronously release the browser's file handles.
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::PathBuf,
    sync::{Condvar, Mutex},
    time::Duration,
};
use tempfile::TempDir;
use windows_sys::Win32::{
    Foundation::WAIT_OBJECT_0,
    System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
};
use wry::{WebView, WebViewExtWindows};

pub(super) struct Profile {
    directory: Option<TempDir>,
    browser: Option<OwnedHandle>,
}

impl Profile {
    pub(super) fn create() -> io::Result<(Self, PathBuf)> {
        let directory = tempfile::Builder::new()
            .prefix("bytebite-native-card-")
            .tempdir()?;
        let path = directory.path().to_owned();
        Ok((
            Self {
                directory: Some(directory),
                browser: None,
            },
            path,
        ))
    }

    pub(super) fn observe(&mut self, view: &WebView) {
        let mut pid = 0;
        // SAFETY: query the live controller on its STA thread. Take ownership
        // of just the new wait handle now, before the PID can be reused.
        unsafe {
            if view.webview().BrowserProcessId(&mut pid).is_ok() && pid != 0 {
                let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
                if !handle.is_null() {
                    self.browser = Some(OwnedHandle::from_raw_handle(handle));
                }
            }
        }
    }
}

// A card may have left the viewport long before Quit. Register its cleanup
// before spawning so shutdown also sees jobs waiting for a blocking thread.
static PENDING: Mutex<usize> = Mutex::new(0);
static IDLE: Condvar = Condvar::new();

struct Cleanup;

impl Cleanup {
    fn begin() -> Self {
        *PENDING.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        Self
    }
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        let mut count = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        *count -= 1;
        if *count == 0 {
            IDLE.notify_all();
        }
    }
}

pub(super) fn wait_for_cleanup(timeout: Duration) -> bool {
    let count = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    let (count, _) = IDLE
        .wait_timeout_while(count, timeout, |count| *count != 0)
        .unwrap_or_else(|e| e.into_inner());
    *count == 0
}

impl Drop for Profile {
    fn drop(&mut self) {
        let Some(directory) = self.directory.take() else {
            return;
        };
        let pending = Cleanup::begin();
        let browser = self.browser.take();
        // The desktop drains blocking jobs during normal shutdown. Never hold
        // a controller, pump the window thread or stop a browser from here.
        tokio::task::spawn_blocking(move || {
            let _pending = pending;
            if let Some(browser) = browser {
                // SAFETY: the synchronization handle stays owned for this wait.
                if unsafe { WaitForSingleObject(browser.as_raw_handle(), 3000) } != WAIT_OBJECT_0 {
                    // Leave an unresponsive browser's files alone.
                    let _ = directory.keep();
                    eprintln!("Could not confirm the exit of the live card browser.");
                    return;
                }
            } else {
                std::thread::sleep(Duration::from_millis(100));
            }
            // A child can finish later, or construction can fail before we
            // receive a browser PID. Retry only this card's private folder.
            let path = directory.keep();
            for delay in [0, 40, 100, 250, 500] {
                std::thread::sleep(Duration::from_millis(delay));
                match std::fs::remove_dir_all(&path) {
                    Ok(()) => return,
                    Err(err) if err.kind() == io::ErrorKind::NotFound => return,
                    Err(_) => (),
                }
            }
            eprintln!("Could not remove the live card's temporary profile.");
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::windows::io::AsHandle, sync::mpsc, thread};

    #[tokio::test]
    async fn shutdown_waits_only_for_the_owned_browser_and_respects_the_deadline() {
        // A thread handle has the same Windows wait semantics as a browser
        // process. Keep it alive until we have observed the pending cleanup.
        let (release, blocked) = mpsc::channel();
        let browser = thread::spawn(move || {
            let _ = blocked.recv_timeout(Duration::from_secs(5));
        });
        let (mut profile, path) = Profile::create().unwrap();
        profile.browser = Some(browser.as_handle().try_clone_to_owned().unwrap());
        let (resume, busy) = mpsc::channel();
        let unrelated =
            tokio::task::spawn_blocking(move || busy.recv_timeout(Duration::from_secs(5)));
        drop(profile);
        assert!(!wait_for_cleanup(Duration::from_millis(20)));
        assert!(path.exists());
        release.send(()).unwrap();
        browser.join().unwrap();
        assert!(wait_for_cleanup(Duration::from_secs(2)));
        assert!(!path.exists());
        assert!(!unrelated.is_finished());
        resume.send(()).unwrap();
        unrelated.await.unwrap().unwrap();
    }
}
