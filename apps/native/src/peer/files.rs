//! A file panel belongs to one live remote session. No transfer, picker,
//! confirmation or preview state is shared across grants or persisted.
mod local;
mod protocol;
mod render;

use super::*;
pub(super) use local::message_bytes;
use local::{Picked, Staged};
use protocol::{Page, Route, Transfer, Upload};
use std::sync::Arc;

pub(super) const UNCONFIRMED: &str =
    "Upload not confirmed. Check the remote destination before retrying.";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum UploadPhase {
    #[default]
    Idle,
    Uploading,
    Committing,
}

// Keep only the incomplete transfer across a transient disconnect. The old
// panel and its controls must not be reachable while access is unverified.
pub(super) struct Paused {
    folder: String,
    transfer: Transfer,
}

impl PeerView {
    pub(super) fn has_paused_transfer(&self, cx: &App) -> bool {
        self.paused_files.is_some()
            || self
                .files
                .as_ref()
                .is_some_and(|panel| matches!(panel.read(cx).view, View::Paused(_)))
    }

    pub(super) fn upload_in_progress(&self, cx: &App) -> bool {
        self.files
            .as_ref()
            .is_some_and(|panel| panel.read(cx).writing())
            || self
                .paused_files
                .as_ref()
                .is_some_and(|p| p.transfer.upload())
    }

    pub(super) fn files_allowed(&self) -> bool {
        !self.disconnected
            && self.peer.permits(Scope::Read)
            && (self.peer.permits(Scope::FileRead) || self.peer.permits(Scope::FileWrite))
            && self.session.as_ref().is_some_and(|s| {
                Some(&s.control.session_id) == self.selected.as_ref()
                    && s.control.summary.archive.is_none()
                    && self
                        .snapshot
                        .as_ref()
                        .is_some_and(|snap| snap.epoch == s.control.epoch)
            })
    }

    pub(super) fn toggle_files(&mut self, cx: &mut Context<Self>) {
        if self.upload_in_progress(cx) {
            return;
        }
        if self.files.is_some() {
            self.close_files(cx);
            return;
        }
        if self.sending || !self.files_allowed() {
            return;
        }
        self.close_terminal(cx);
        let Some(view) = &self.session else { return };
        let route = Route {
            remote: self.remote.clone(),
            peer: self.peer.clone(),
            session: view.control.session_id.clone(),
            epoch: view.control.epoch.clone(),
            workspace: view.control.summary.workspace.clone(),
        };
        let panel = cx.new(|cx| Files::new(route, self.palette, cx));
        self.show_files(panel, cx);
    }

    fn show_files(&mut self, panel: Entity<Files>, cx: &mut Context<Self>) {
        // Refresh navigation only at transfer boundaries, not for every chunk.
        let mut writing = panel.read(cx).writing();
        cx.observe(&panel, move |peer, panel, cx| {
            // Only the peer displays uncertain outcomes, even while Files is open.
            if panel.read(cx).unconfirmed {
                panel.update(cx, |files, _| files.unconfirmed = false);
                peer.upload_unconfirmed = true;
                cx.notify();
            }
            let active = panel.read(cx).writing();
            if active != writing {
                writing = active;
                cx.notify();
            }
        })
        .detach();
        self.files = Some(panel);
        cx.notify();
    }

    pub(super) fn close_files(&mut self, cx: &mut Context<Self>) {
        self.paused_files = None;
        if let Some(files) = self.files.take() {
            // Revocation or disconnect must still release the panel. Its usual
            // notice is replaced on reconnect, so keep the uncertain outcome.
            files.update(cx, |panel, cx| {
                // The reply can arrive before the observer delivers its warning.
                self.upload_unconfirmed |=
                    panel.write == UploadPhase::Committing || panel.unconfirmed;
                panel.closed = true;
                panel.cancel(cx);
            });
            cx.notify();
        }
    }

    pub(super) fn take_paused_files(&mut self, cx: &mut Context<Self>) -> Option<Paused> {
        self.paused_files.take().or_else(|| {
            self.files.as_ref()?.update(cx, |files, _| {
                if !matches!(files.view, View::Paused(_)) {
                    return None;
                }
                let View::Paused(transfer) = std::mem::replace(&mut files.view, View::Browse)
                else {
                    unreachable!()
                };
                Some(Paused {
                    folder: std::mem::take(&mut files.folder),
                    transfer,
                })
            })
        })
    }

    fn current_file_route(&self, route: &Route) -> bool {
        self.files_allowed()
            && route.peer == self.peer
            && Some(&route.session) == self.selected.as_ref()
            && self.session.as_ref().is_some_and(|s| {
                s.control.epoch == route.epoch && s.control.summary.workspace == route.workspace
            })
    }

    /// The open Files panel's session and workspace scope row invalidation.
    pub(super) fn files_scope(&self, cx: &App) -> Option<(String, String)> {
        let panel = self.files.as_ref()?;
        let panel = panel.read(cx);
        Some((panel.route.session.clone(), panel.route.workspace.clone()))
    }

    pub(super) fn sync_files(&mut self, settled: bool, cx: &mut Context<Self>) {
        if let Some(Paused { folder, transfer }) = self.paused_files.take() {
            if self.current_file_route(transfer.route()) {
                let route = transfer.route().clone();
                let panel = cx.new(|_| {
                    let mut panel = Files::idle(route, self.palette, View::Paused(transfer));
                    panel.folder = folder;
                    // Reload on cancel. Never display the previous listing.
                    panel.stale = true;
                    panel
                });
                self.show_files(panel, cx);
            } else {
                self.notice = Some("The session changed. The paused transfer was stopped.".into());
            }
            return;
        }
        let Some(panel) = &self.files else { return };
        if !self.current_file_route(&panel.read(cx).route) {
            self.close_files(cx);
        } else if settled {
            panel.update(cx, |files, cx| files.invalidate(cx));
        }
    }
}

// One value per open panel.
#[allow(clippy::large_enum_variant)]
enum View {
    Browse,
    Upload {
        local: Picked,
        destination: Entity<InputState>,
    },
    Replace {
        path: String,
        size: u64,
        upload: Upload,
    },
    Preview {
        path: String,
        content: Vec<SharedString>,
        detail: String,
    },
    Download {
        path: String,
        bytes: Arc<Vec<u8>>,
    },
    Paused(Transfer),
}

pub(super) struct Files {
    route: Route,
    palette: Palette,
    folder: String,
    page: Option<Page>,
    after: Option<String>,
    view: View,
    task: Option<Task<()>>,
    progress: String,
    notice: Option<String>,
    pausable: bool,
    pause: bool,
    write: UploadPhase,
    unconfirmed: bool,
    stale: bool,
    closed: bool,
}

impl Files {
    fn new(route: Route, palette: Palette, cx: &mut Context<Self>) -> Self {
        let mut panel = Self::idle(route, palette, View::Browse);
        panel.refresh(cx);
        panel
    }

    fn idle(route: Route, palette: Palette, view: View) -> Self {
        Self {
            route,
            palette,
            folder: String::new(),
            page: None,
            after: None,
            view,
            task: None,
            progress: String::new(),
            notice: None,
            pausable: false,
            pause: false,
            write: UploadPhase::Idle,
            unconfirmed: false,
            stale: false,
            closed: false,
        }
    }
    pub(super) fn needs_connection(&self) -> bool {
        self.task.is_some()
    }

    fn writing(&self) -> bool {
        self.write != UploadPhase::Idle || matches!(&self.view, View::Paused(t) if t.upload())
    }
    fn clear_task(&mut self) {
        self.task = None;
        self.progress.clear();
        self.pausable = false;
        self.pause = false;
        self.write = UploadPhase::Idle;
    }
    fn cancel(&mut self, cx: &mut Context<Self>) {
        if !self.closed && self.write == UploadPhase::Committing {
            return;
        }
        let transfer = self.pausable || matches!(self.view, View::Paused(_));
        self.clear_task();
        self.view = View::Browse;
        self.notice = transfer.then(|| {
            "Stopped locally. The host discards unconfirmed transfers after 15 minutes of inactivity.".into()
        });
        if self.stale && !self.closed {
            self.refresh(cx);
        }
        cx.notify();
    }
    fn invalidate(&mut self, cx: &mut Context<Self>) {
        if self.task.is_none() && matches!(self.view, View::Browse | View::Preview { .. }) {
            self.view = View::Browse;
            self.refresh(cx);
        } else {
            self.stale = true;
            cx.notify();
        }
    }

    fn job<T: 'static>(
        &mut self,
        label: &str,
        cx: &mut Context<Self>,
        operation: impl Future<Output = protocol::Result<T>> + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        if self.closed || self.task.is_some() {
            return;
        }
        self.notice = None;
        self.progress = label.into();
        self.task = Some(cx.spawn(async move |this, cx| {
            let outcome = operation.await;
            let _ = this.update(cx, |files, cx| {
                files.clear_task();
                if files.closed {
                    return;
                }
                match outcome {
                    Ok(value) => done(files, value, cx),
                    Err(error) => files.notice = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.open(self.folder.clone(), None, cx);
    }
    fn open(&mut self, folder: String, after: Option<String>, cx: &mut Context<Self>) {
        if self.closed || self.task.is_some() || !self.route.peer.permits(Scope::FileRead) {
            return;
        }
        self.stale = false;
        let route = self.route.clone();
        let (path, cursor) = (folder.clone(), after.clone());
        self.job(
            "Reading folder…",
            cx,
            async move { route.list(path, cursor).await },
            move |files, page, _| {
                files.folder = folder;
                files.after = after;
                files.page = Some(page);
            },
        );
    }

    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed || self.task.is_some() || !self.route.peer.permits(Scope::FileWrite) {
            return;
        }
        let pick = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose file to upload".into()),
        });
        self.progress = "Choosing a file…".into();
        self.notice = None;
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let result = match pick.await {
                Ok(Ok(Some(mut paths))) if paths.len() == 1 => {
                    let path = paths.remove(0);
                    tokio::task::spawn_blocking(move || Picked::open(path))
                        .await
                        .unwrap_or_else(|_| Err("Could not open the selected file.".into()))
                        .map(Some)
                }
                Ok(Ok(None)) => Ok(None),
                _ => Err("Could not choose the file.".into()),
            };
            let _ = this.update_in(cx, |files, window, cx| {
                files.clear_task();
                if files.closed {
                    return;
                }
                match result {
                    Ok(Some(local)) => {
                        let initial = protocol::join(&files.folder, &local.name);
                        let destination =
                            cx.new(|cx| InputState::new(window, cx).default_value(initial));
                        files.view = View::Upload { local, destination };
                    }
                    Ok(None) => (),
                    Err(e) => files.notice = Some(e),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn upload(&mut self, cx: &mut Context<Self>) {
        if self.closed || self.task.is_some() {
            return;
        }
        let View::Upload { destination, .. } = &self.view else {
            return;
        };
        let path = destination.read(cx).value().to_string();
        if let Err(error) = protocol::validate(&path) {
            self.notice = Some(error);
            cx.notify();
            return;
        }
        let View::Upload { local, .. } = std::mem::replace(&mut self.view, View::Browse) else {
            return;
        };
        let route = self.route.clone();
        let target = path.clone();
        self.write = UploadPhase::Uploading;
        self.job(
            "Checking file and destination…",
            cx,
            async move {
                let upload = tokio::task::spawn_blocking(move || local.read())
                    .await
                    .map_err(|_| "Could not read the file.")??;
                let current = route.inspect(&target).await?;
                Ok((upload, current))
            },
            move |files, (mut upload, current), cx| {
                if let Some((version, size)) = current {
                    upload.version = Some(version);
                    files.view = View::Replace { path, size, upload };
                } else {
                    files.begin(path, Some(upload), false, cx);
                }
            },
        );
    }

    fn begin(
        &mut self,
        path: String,
        upload: Option<Upload>,
        preview: bool,
        cx: &mut Context<Self>,
    ) {
        if self.closed || self.task.is_some() {
            return;
        }
        if upload.is_some() {
            self.write = UploadPhase::Uploading;
        }
        let route = self.route.clone();
        self.job(
            "Checking transfer…",
            cx,
            route.begin(path, upload, preview),
            |files, transfer, cx| files.drive(transfer, cx),
        );
    }

    fn publish(&mut self, cx: &mut Context<Self>) -> protocol::Result<()> {
        if self.closed || self.write != UploadPhase::Uploading {
            return Err("Files closed.".into());
        }
        self.write = UploadPhase::Committing;
        self.progress = "Waiting for upload confirmation…".into();
        cx.notify();
        Ok(())
    }

    fn resume(&mut self, cx: &mut Context<Self>) {
        let View::Paused(transfer) = &self.view else {
            return;
        };
        let status = transfer.resume_status();
        self.job("Checking transfer…", cx, status, |files, reply, cx| {
            let View::Paused(transfer) = &files.view else {
                return;
            };
            if let Err(error) = transfer.check_resume(reply) {
                files.notice = Some(error);
            } else if let View::Paused(transfer) = std::mem::replace(&mut files.view, View::Browse)
            {
                files.drive(transfer, cx);
            }
        });
    }

    fn drive(&mut self, mut transfer: Transfer, cx: &mut Context<Self>) {
        if self.closed || self.task.is_some() {
            return;
        }
        let label = if transfer.upload() {
            self.write = UploadPhase::Uploading;
            "Uploading"
        } else if transfer.preview {
            "Reading preview"
        } else {
            "Downloading"
        };
        self.pausable = !transfer.preview;
        self.progress = format!("{label}…");
        self.notice = None;
        self.task = Some(cx.spawn(async move |this, cx| {
            let operation = async {
                while transfer.more() {
                    transfer.step().await?;
                    let pause = this
                        .update(cx, |files, cx| {
                            files.progress =
                                format!("{label} · {} / {} bytes", transfer.offset, transfer.size);
                            cx.notify();
                            files.pause
                        })
                        .map_err(|_| "Files closed.")?;
                    if pause {
                        return Ok(View::Paused(transfer));
                    }
                }
                let path = transfer.path.clone();
                let writing = transfer.upload();
                this.update(cx, |files, cx| {
                    files.pausable = false;
                    files.progress = if writing {
                        "Checking upload destination…"
                    } else {
                        "Verifying file…"
                    }
                    .into();
                    cx.notify();
                })
                .map_err(|_| "Files closed.")?;
                if writing {
                    transfer
                        .commit(|| {
                            this.update(cx, |files, cx| files.publish(cx))
                                .map_err(|_| "Files closed.")?
                        })
                        .await?;
                    return Ok(View::Browse);
                }
                let (preview, size) = (transfer.preview, transfer.size);
                let bytes = transfer.verified().await?;
                if preview {
                    let (content, detail) = render::preview(bytes, size);
                    Ok(View::Preview {
                        path,
                        content,
                        detail,
                    })
                } else {
                    Ok(View::Download {
                        path,
                        bytes: Arc::new(bytes),
                    })
                }
            };
            let result = operation.await;
            let _ = this.update(cx, |files, cx| files.finish_transfer(result, cx));
        }));
        cx.notify();
    }

    fn finish_transfer(&mut self, result: protocol::Result<View>, cx: &mut Context<Self>) {
        let committing = self.write == UploadPhase::Committing;
        self.clear_task();
        if self.closed {
            return;
        }
        match result {
            Ok(View::Browse) => {
                self.refresh(cx);
                self.notice = Some("Upload complete.".into());
            }
            Ok(view) => self.view = view,
            Err(_) if committing => self.unconfirmed = true,
            Err(error) => self.notice = Some(error),
        }
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let View::Download { bytes, .. } = &self.view else {
            return;
        };
        if self.closed || self.task.is_some() {
            return;
        }
        let Some(directory) = dirs::download_dir().or_else(dirs::home_dir) else {
            self.notice = Some("Could not locate the Downloads folder.".into());
            cx.notify();
            return;
        };
        let pick = cx.prompt_for_new_path(&directory, Some("download"));
        let bytes = bytes.clone();
        let route = self.route.clone();
        self.job(
            "Saving file…",
            cx,
            async move {
                let Some(path) = pick
                    .await
                    .map_err(|_| "Save dialog closed.")?
                    .map_err(|_| "Could not choose a destination.")?
                else {
                    return Ok(None);
                };
                route.check().await?;
                let stage = tokio::task::spawn_blocking(move || Staged::prepare(path, &bytes))
                    .await
                    .map_err(|_| "Could not save file.")??;
                Ok(Some(stage))
            },
            |files, stage, cx| {
                if let Some(stage) = stage {
                    match stage.publish() {
                        Ok(()) => {
                            files.cancel(cx);
                            files.notice = Some("Saved file.".into());
                        }
                        Err(error) => files.notice = Some(error),
                    }
                }
            },
        );
    }
}

#[cfg(all(test, feature = "driver"))]
mod tests;
