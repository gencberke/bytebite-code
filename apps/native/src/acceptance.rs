//! Explicit, one-shot driver for the real desktop and its scripted peer.
//! Input goes through the GPUI window, never the OS event queue or clipboard.
#![cfg(feature = "driver")]
use bytebite_code_native::submissions::Submit;

#[cfg(target_os = "linux")]
#[path = "acceptance/x11.rs"]
mod x11;

#[path = "acceptance/editor.rs"]
mod editor;
pub(super) use editor::EditorProbe;

#[path = "acceptance/files.rs"]
mod files;

#[path = "acceptance/render.rs"]
pub(super) mod render;
#[path = "acceptance/visible.rs"]
pub(super) mod visible;

#[path = "acceptance/desktop_pair.rs"]
mod desktop_pair;
#[path = "acceptance/remote.rs"]
mod remote;

use super::{Desktop, ItemKind, TabId};
use anyhow::{Context as _, Result, ensure};
use gpui::{
    App, AsyncWindowContext, Entity, Focusable, Global, IntoElement, Keystroke, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, Styled, WeakEntity,
    Window, canvas, px, size,
};
use gpui_component::WindowExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    env,
    fs::{self, File},
    io::{Read, Write},
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

const PROTOCOL: &str = if cfg!(debug_assertions) {
    "BYTEBITE_CODE_NATIVE_DEBUG_DRIVER_V1"
} else {
    "BYTEBITE_CODE_NATIVE_RELEASE_DRIVER_V1"
};

#[derive(Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    Panic,
    Wait {
        state: serde_json::Map<String, Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_ms: Option<u64>,
    },
    Resize {
        width: u16,
        height: u16,
    },
    Text {
        #[serde(default)]
        immediate: bool,
        text: String,
    },
    InsertLongMessage,
    AddRecallQuote,
    QuoteSidePassage {
        passage: String,
    },
    CheckSideDraft {
        text: String,
        quote: Option<String>,
    },
    BranchSearch {
        text: String,
    },
    Key {
        key: Key,
    },
    Action {
        action: Action,
    },
    Mark {
        name: String,
    },
    Sleep {
        ms: u64,
    },
    AwaitSignal {
        name: String,
    },
    Scroll {
        x: u16,
        y: u16,
        delta: i16,
        #[serde(default)]
        across: i16,
    },
    /// Input on a fixed schedule with one journal entry at its end, so a
    /// measured phase holds the app's work and not the driver's.
    Repeat {
        count: u16,
        every_ms: u64,
        input: Paced,
    },
    Input {
        target: InputTarget,
        text: String,
        #[serde(default)]
        submit: bool,
    },
    Files {
        gesture: files::Gesture,
    },
    DropAndQuit,
    CheckSavedAccess,
    SamplePairing {
        device: Option<u8>,
    },
    OpenNotification {
        missing: bool,
    },
    CheckQuitPrompt {
        expected: bool,
    },
    HoldIntake,
    ReleaseIntake,
    ReleaseEditor,
    #[cfg(target_os = "macos")]
    SystemQuit,
    #[cfg(target_os = "macos")]
    HideAndReopen,
    #[cfg(target_os = "macos")]
    CancelQuit,
    PasteSample,
    AddProject,
    FocusTabActions,
    FocusSidebarToggle,
    FocusCurrentClose,
    FocusCurrentPaneClose,
    FocusBeforeOtherSession,
    FocusExtensionAsk,
    FocusPanelTabClose,
    FocusNewPanel,
    FocusPanelSearch,
    FocusAccess {
        control: AccessControl,
    },
    FocusReviewLines,
    FocusAddReview,
    FocusOpenFiles,
    FocusFileTree,
    FocusWrapLines,
    FocusPreferredEditor,
    FocusExpandFile,
    FocusNextPage,
    FocusDocumentNumber,
    FocusPreviewHtml,
    FocusExpandHtml,
    FocusExpandReply,
    FocusOpenLog,
    FocusSessionsPage,
    FocusLargerConversation,
    FocusContinue,
    FocusResume,
    FocusRetryContinue,
    AddRemoteProject,
    RemoteHost,
    DesktopPair {
        phase: desktop_pair::Phase,
    },
    SampleHistory {
        settled: bool,
    },
    ExtendSampleHistory,
    CheckDraft {
        text: String,
        #[serde(default)]
        long_prefix: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        queued_text: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        review: Option<super::edits::ReviewComment>,
        #[serde(default)]
        new_session: bool,
        #[serde(default)]
        recalled_files: bool,
        #[serde(default)]
        dropped_files: bool,
        #[serde(default)]
        pending_first: bool,
        #[serde(default)]
        pending_fork: bool,
    },
    HoldHistory,
    ReleaseHistory,
    HoldPageReads,
    ReleasePageReads {
        #[serde(default)]
        fail: bool,
    },
    HoldMessageCopy,
    ReleaseMessageCopy,
    LoseFollowup,
    LoseAnswer,
    HoldFirstReceipt,
    HoldQueueReceipt,
    ReleaseQueueReceipt,
    WaitFirstReceipt {
        #[serde(default)]
        working: bool,
    },
    ReleaseFirstReceipt,
    HoldOrdinary,
    FillOrdinary,
    HoldControl,
    ReleaseDispatch,
    RearchiveSession,
    DeleteDuringGap,
    CheckRemovedSession,
    SubscriptionGaps,
    WaitOfflineTaskStop,
    HoldReconnect,
    ReleaseReconnect,
    ClickStop,
    TaskRow {
        control: TaskControl,
    },
    ClickCheckDelivery,
    ClickCheckSide,
    ClickReopenSideDraft,
    ClickSideStop,
    ClickSideEdit,
    ClickSideDelivery,
    ClickSideRetry,
    ClickEditStopped,
    ClickEditQueued,
    ClickQueueEditor,
    ClickRemoveQueued,
    ClickSteerQueued,
    ClickEditReview,
    ClickRemoveReview,
    AnswerQuestionBatch {
        first: usize,
    },
    ClickApproval {
        control: ApprovalControl,
    },
    ClickQuestion {
        control: QuestionControl,
    },
    ClickChild {
        control: ChildControl,
    },
    ClickArchive {
        control: ArchiveControl,
        #[serde(default)]
        rearm: bool,
    },
    Sidebar {
        control: SidebarControl,
    },
    FocusPeerComposer,
    DropPeerFiles {
        #[serde(default)]
        alternate: bool,
    },
    CheckNoComposer,
    CheckNoPeerRestore,
    CheckMessageCollapsed,
    CheckDiffCollapsed,
    ClickOutput {
        control: OutputControl,
    },
    WaitPageError,
    WaitOutput {
        #[serde(default)]
        retry: bool,
        page: usize,
        pages: usize,
        sha256: String,
        #[serde(default)]
        command: bool,
        #[serde(default)]
        receipt: Vec<String>,
    },
    ClickGenerated {
        file: String,
    },
    ClickRetry,
    ClickResumeLimit,
    RefreshUsage,
    CompactSidebar,
    PinMissingSession,
    ClickReplyImage,
    ClickDetailImage,
    ClickExport,
    ClickRefresh,
    ClickWorkspace,
    HoverWorkspaceNotice,
    ClickPermissions,
    ClickModel,
    ClickSidePanel,
    ClickFork,
    Click {
        x: u16,
        y: u16,
    },
    PanelPointer {
        tab: String,
        action: Pointer,
    },
    Pointer {
        x: u16,
        y: u16,
        action: Pointer,
    },
    Capture,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Pointer {
    Context,
    Move,
    Exit,
    Press,
    Drag,
    Release,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum InputTarget {
    Peer,
    Answer,
    Side,
    Queue,
    Search,
    FileTree,
    PanelSearch,
    DocumentNumber,
    Review,
    ReplaceSavedReview,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Key {
    Digit(u8),
    Backspace,
    Up,
    Down,
    SessionUp,
    ReviewEnter,
    ShiftDown,
    SessionDown,
    Home,
    End,
    PageUp,
    PageDown,
    Equals,
    Minus,
    CopyDocument,
    Left,
    Right,
    Tab,
    ShiftTab,
    Space,
    ShiftSpace,
    Enter,
    ModifiedEnter,
    MenuEnter,
    DialogEnter,
    GalleryEnter,
    PopupEnter,
    PanelEnter,
    PanelDelete,
    HoldPanelDelete,
    MovePanelLeft,
    ChooseBranch,
    Escape,
    EscapeRepeat,
    Preedit,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Quit,
    NewSession,
    NewTab,
    PreviousTab,
    NextTab,
    CloseTab,
    Split,
    Settings,
    Search,
    KeyboardShortcuts,
    Find,
    TogglePanel,
    ToggleSidebar,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Paced {
    ToggleSidebar,
    Type,
    Scroll { x: u16, y: u16, delta: i16 },
}

pub(crate) struct Plan {
    steps: Vec<Step>,
    directory: PathBuf,
    log: File,
}

impl Plan {
    pub(crate) fn from_args() -> Result<Option<Self>> {
        let mut args = env::args_os().skip(1);
        if args.next().as_deref() != Some("--acceptance-steps".as_ref()) {
            return Ok(None);
        }
        let path = PathBuf::from(args.next().context("missing steps path")?);
        ensure!(
            args.next().is_none() && path.is_absolute(),
            "expected one absolute steps path"
        );
        let root = path
            .parent()
            .context("missing scratch directory")?
            .canonicalize()?;
        let temp = env::temp_dir().canonicalize()?;
        ensure!(
            root != temp && root.starts_with(temp),
            "driver requires a temporary scratch directory"
        );
        let meta = path.symlink_metadata()?;
        ensure!(
            meta.is_file()
                && meta.len() <= 65536
                && path.canonicalize()?.parent() == Some(root.as_path()),
            "invalid steps file"
        );
        for (key, name) in [
            ("BYTEBITE_CODE_DATA_DIR", "store"),
            ("BYTEBITE_CODE_WORKSPACE", "workspace"),
            ("BYTEBITE_CODE_CODEX_CONTROL_DIR", "control"),
            ("BYTEBITE_CODE_CODEX_TRACE_DIR", "trace"),
        ] {
            let value = env::var_os(key);
            // This isolated run lets the engine allocate under the validated store.
            if name == "workspace"
                && value.is_none()
                && root.join("control/managed-workspace").is_file()
            {
                continue;
            }
            if name == "trace" && value.is_none() {
                continue;
            }
            let dir = PathBuf::from(value.with_context(|| format!("missing {key}"))?);
            if name == "store"
                && !dir.try_exists()?
                && dir.is_absolute()
                && dir.file_name() == Some(name.as_ref())
                && dir
                    .parent()
                    .context("missing store parent")?
                    .canonicalize()?
                    == root
            {
                // The host creates a new private store and pins its inode.
                continue;
            }
            ensure!(
                dir.is_absolute() && dir.is_dir() && dir.canonicalize()? == root.join(name),
                "{key} must point to scratch/{name}"
            );
        }
        ensure!(
            env::var_os("BYTEBITE_CODE_TEST_NPM").is_none(),
            "unexpected scripted update directory"
        );
        let steps: Vec<Step> = serde_json::from_reader(File::open(path)?.take(65537))?;
        ensure!((1..=128).contains(&steps.len()), "expected 1–128 steps");
        use desktop_pair::Phase;
        let pairing = steps
            .iter()
            .filter_map(|step| match step {
                Step::DesktopPair { phase } => Some(*phase),
                _ => None,
            })
            .collect::<Vec<_>>();
        if !pairing.is_empty() {
            ensure!(
                matches!(
                    pairing.as_slice(),
                    [Phase::HostA]
                        | [Phase::HostB]
                        | [Phase::HostSibling]
                        | [Phase::BindSibling, Phase::RevokeSibling, Phase::Finish]
                        | [Phase::BindA, Phase::BindB, Phase::Finish]
                        | [Phase::Host, Phase::HostArchive, Phase::HostRestore]
                        | [
                            Phase::Read,
                            Phase::Manage,
                            Phase::Restored,
                            Phase::Offered,
                            Phase::Finish
                        ]
                ) && !steps
                    .iter()
                    .any(|s| matches!(s, Step::RemoteHost | Step::SamplePairing { .. }))
                    && !root.join("control/offline-grant").try_exists()?,
                "invalid desktop pairing plan"
            );
        }
        if !pairing.is_empty()
            || steps.iter().any(|step| matches!(step, Step::RemoteHost))
            || root.join("control/offline-grant").is_file()
        {
            ensure!(
                !root.join("store").try_exists()?,
                "Remote needs a fresh store"
            );
            remote::isolate()?;
        }
        ensure!(
            steps.iter().filter(|s| matches!(s, Step::Capture)).count() <= 32,
            "too many frames"
        );
        let directory = root.join("evidence");
        let output = &mut fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            output.mode(0o700);
        }
        output.create(&directory)?;
        let log = File::create_new(directory.join("events.jsonl"))?;
        Ok(Some(Self {
            steps,
            directory,
            log,
        }))
    }

    pub(crate) fn start(mut self, desktop: &Entity<Desktop>, window: &mut Window, cx: &mut App) {
        cx.set_global(crate::peer::ArchiveProbe(action_target));
        cx.set_global(crate::inspector::ChildProbe(action_target));
        cx.set_global(crate::message::ReplyProbe(action_target));
        cx.set_global(crate::preferences::ArchiveProbe {
            open: |cx| archive_target(cx, ArchiveControl::Open),
            restore: |cx| archive_target(cx, ArchiveControl::SettingsRestore),
        });
        if self.steps.iter().any(|s| matches!(s, Step::ReleaseEditor)) {
            desktop.update(cx, |d, _| d.editor_probe = Some(EditorProbe::default()));
        }
        render::install(window, cx);
        visible::install(window, cx);
        cx.set_global(crate::clipboard::CopyDigest(None));
        let desktop = desktop.downgrade();
        window.spawn(cx, async move |cx| {
            let result = self.run(&desktop, cx).await;
            let record = match result {
                Ok(()) => json!({"kind":"native_driver","result":"passed"}),
                Err(error) => json!({"kind":"native_driver","result":"failed","error":format!("{error:#}")}),
            };
            eprintln!("{record}");
            if let Err(error) = journal(&mut self.log, &record) {
                eprintln!("native_driver: {error}");
            }
            // The application's normal quit observer owns provider cleanup.
            gpui::AsyncApp::update(cx, |cx| crate::finish_quit(cx));
        }).detach();
    }

    async fn run(
        &mut self,
        desktop: &WeakEntity<Desktop>,
        cx: &mut AsyncWindowContext,
    ) -> Result<()> {
        cx.update(|window, cx| -> Result<()> {
            ensure!(
                cx.graphical_environment().is_some(),
                "headless GPUI session"
            );
            raw_window_handle::HasWindowHandle::window_handle(window)
                .ok()
                .context("no native window")?;
            Ok(())
        })??;
        let mut files = files::Samples::default();
        let mut held = None;
        let mut delivery_probe = None;
        let mut delivery_events: Vec<Value> = Vec::new();
        let mut queue_wait = None;
        let mut first_wait = None;
        let mut first_receipt = None;
        let mut copy_permit = None;
        let mut recall_context: Option<super::Draft> = None;
        let mut removed_session = None;
        let mut history_hold = None;
        let mut read_permits = None;
        let mut intake_permit = None;
        let mut pairing_feed = None;
        let mut sample_history = None;
        let mut batch_card = None;
        let background =
            env::var_os("BYTEBITE_CODE_NATIVE_BACKGROUND").as_deref() == Some("1".as_ref());
        let start = Instant::now();
        for (index, step) in self.steps.iter().enumerate() {
            let timeout = match step {
                Step::Wait {
                    timeout_ms: Some(ms),
                    ..
                } => {
                    ensure!((1..=35000).contains(ms), "invalid wait timeout");
                    Duration::from_millis(*ms)
                }
                _ => Duration::from_secs(15),
            };
            let deadline = (Instant::now() + timeout).min(start + Duration::from_secs(240));
            let op = serde_json::to_value(step)?["op"].clone();
            ensure!(
                Instant::now() < deadline,
                "driver exceeded total time limit"
            );
            // A wait crosses an actual frame before checking state. A pointer
            // interaction requires a current hit map. Observation markers and
            // timers must not force a paint or add a frame of their own.
            if index == 0
                || matches!(
                    step,
                    Step::Wait { .. }
                        | Step::CheckDraft { .. }
                        | Step::CheckSideDraft { .. }
                        | Step::Capture
                        | Step::ClickGenerated { .. }
                        | Step::Click { .. }
                        | Step::ClickReplyImage
                        | Step::PanelPointer { .. }
                        | Step::Pointer { .. }
                        | Step::Scroll { .. }
                        | Step::Text {
                            immediate: false,
                            ..
                        }
                        | Step::InsertLongMessage
                        | Step::BranchSearch { .. }
                        | Step::Input { .. }
                        | Step::Files { .. }
                        | Step::DropAndQuit
                        | Step::PasteSample
                        | Step::Key { .. }
                )
            {
                frame(cx, deadline, index == 0)
                    .await
                    .with_context(|| format!("before step {index}"))?;
                if index == 0 && background {
                    // The normal host waits for a visible frame. A hidden
                    // driver has rendered one offscreen and only owns the
                    // scripted peer. Never use it to test launch or timing.
                    cx.update(|w, cx| -> Result<()> {
                        ensure!(!w.is_visible() && !w.is_window_active());
                        desktop.read_with(cx, |d, _| {
                            if !d.model.read(cx).storage_unavailable() && !d.closing() {
                                d.host.window_ready();
                            }
                        })?;
                        Ok(())
                    })??;
                }
            }
            #[cfg(target_os = "linux")]
            if index == 0 && env::var_os("BYTEBITE_CODE_DRIVER_XVFB_PID").is_some() {
                cx.update(|w, _| x11::focus(w))??;
                while !cx.update(|w, _| w.is_window_active())? {
                    ensure!(Instant::now() < deadline, "GPUI did not receive Xvfb focus");
                    frame(cx, deadline, true).await?;
                }
            }
            let mut observed = None;
            let mut capture = None;
            let mut pending_image = None;
            let mut retry_offset = None;
            let mut pending_id = None;
            let mut fork_attempt = None;
            let mut painted_output = None;
            let mut repeated = None;
            match step {
                Step::HoldReconnect | Step::ReleaseReconnect => {
                    cx.update(|window, cx| -> Result<()> {
                        desktop.update(cx, |d, cx| -> Result<()> {
                            ensure!(
                                !d.submissions.read(cx).online && !d.recovery.connecting(),
                                "no offline retry to control"
                            );
                            if matches!(step, Step::HoldReconnect) {
                                d.recovery.cancel_wait();
                            } else {
                                d.reconnect(window, cx);
                            }
                            Ok(())
                        })?
                    })??;
                }
                Step::WaitOfflineTaskStop => {
                    // Observe the durable end without advancing the disconnected
                    // window. Its next subscription must repair the open menu.
                    let (workspace, session, job) = cx.update(|_, cx| -> Result<_> {
                        desktop.read_with(cx, |d, _| -> Result<_> {
                            ensure!(!d.submissions.read(cx).online, "expected a disconnected window");
                            let [first, _] = task_pair(d, cx).context("expected two tasks")?;
                            let id = d.summary(d.state(cx).active, cx).context("missing session")?.id.clone();
                            Ok((d.host.workspace.clone(), id, first.id.clone()))
                        })?
                    })??;
                    tokio::task::spawn_blocking(move || -> Result<()> {
                        loop {
                            let tasks = workspace
                                .read_background_tasks_for_task(&session, &job)
                                .map_err(|e| anyhow::anyhow!(e.message))?;
                            if tasks.tasks.iter().any(|task| {
                                task.id == job && matches!(
                                    task.state,
                                    bytebite_code_contracts::BackgroundTaskState::Ended { .. }
                                )
                            }) {
                                return Ok(());
                            }
                            ensure!(Instant::now() < deadline, "offline task did not end");
                            std::thread::sleep(Duration::from_millis(25));
                        }
                    })
                    .await??;
                }
                Step::SubscriptionGaps => {
                    let injected = cx.update(|_, cx| {
                        desktop.read_with(cx, |d, _| d._connection.lose_events())
                    })??;
                    ensure!(injected, "could not interrupt subscription");
                }
                Step::CheckSavedAccess => {
                    let root = self.directory.parent().context("missing driver root")?;
                    let profile = root.join("store/remote-host.json");
                    ensure!(
                        root.join("control/offline-grant").is_file()
                            && profile.symlink_metadata()?.is_file()
                            && profile.canonicalize()? == profile,
                        "expected the private offline sample"
                    );
                    let mut expected: Value = serde_json::from_slice(include_bytes!(
                        "../../../crates/bytebite-code-native-client/src/host/disabled-host.json"
                    ))?;
                    expected["revocations"] = json!([expected["grants"][0]["clientId"]]);
                    expected["grants"] = json!([]);
                    let bytes = fs::read(profile)?;
                    let saved: Value = serde_json::from_slice(&bytes)?;
                    ensure!(saved == expected, "unexpected saved access");
                    File::create_new(self.directory.join("saved-access.json"))?
                        .write_all(&bytes)?;
                }
                Step::OpenNotification { missing } => {
                    // Exercise the desktop route after OS activation without stealing focus.
                    cx.update(|window,cx| -> Result<()> {
                        desktop.update(cx, |d,cx| -> Result<()> {
                            let open = d.state(cx).session.clone();
                            let session = match d.model.read(cx).snapshot.sessions.as_slice() {
                                [session] => session,
                                [a, b] => if open.as_ref() == Some(&a.id) { b } else { a },
                                _ => anyhow::bail!("expected one or two local sessions"),
                            };
                            let id = if *missing { "deleted-session".to_owned() } else { session.id.clone() };
                            d.open_notification(id,window,cx);
                            Ok(())
                        })?
                    })??;
                }
                Step::CheckQuitPrompt { expected } => {
                    // Ask the real final-risk collector without opening a system modal.
                    let prompt =
                        cx.update(|_, cx| desktop.update(cx, |d, cx| d.would_prompt_on_quit(cx)))??;
                    ensure!(
                        prompt == *expected,
                        "unexpected Quit confirmation: {prompt}"
                    );
                }
                Step::HoldIntake => {
                    ensure!(intake_permit.is_none(), "intake already held");
                    intake_permit = Some(INTAKE.try_acquire()?);
                }
                Step::ReleaseEditor => {
                    ensure!(
                        cx.update(|_, cx| desktop.read_with(cx, |d, _| d.driver_release_editor()))??,
                        "no pending editor request to release"
                    );
                }
                Step::ReleaseIntake => {
                    drop(intake_permit.take().context("intake not held")?);
                }
                #[cfg(target_os = "macos")]
                Step::HideAndReopen => {
                    let app = objc2_app_kit::NSApplication::sharedApplication(
                        objc2::MainThreadMarker::new().expect("main window thread"),
                    );
                    cx.update(|w, cx| desktop.update(cx, |d, cx| d.request_close(false, w, cx)))??;
                    // A hidden window has no frames. Wait on AppKit itself.
                    while !app.isHidden() {
                        ensure!(Instant::now() < deadline, "close did not hide the app");
                        pause(cx).await;
                    }
                    cx.update(|w, cx| {
                        cx.activate(true);
                        w.activate_window();
                    })?;
                }
                #[cfg(target_os = "macos")]
                Step::SystemQuit => {
                    use objc2_foundation::NSObjectNSThreadPerformAdditions;
                    let app = objc2_app_kit::NSApplication::sharedApplication(
                        objc2::MainThreadMarker::new().expect("main window thread"),
                    );
                    // AppKit waits for the termination reply in a nested run
                    // loop. Start it from that loop, outside the main dispatch
                    // queue that must run both the desktop and this driver.
                    // SAFETY: NSApplication implements terminate: with a nullable sender.
                    unsafe {
                        app.performSelectorOnMainThread_withObject_waitUntilDone(
                            objc2::sel!(terminate:),
                            None,
                            false,
                        );
                    }
                }
                #[cfg(target_os = "macos")]
                Step::CancelQuit => loop {
                    let cancelled = cx.update(|window, cx| {
                        desktop.update(cx, |d, cx| {
                            let asked = d.close_phase == super::lifetime::Phase::Confirming;
                            if asked {
                                d.answer_question(false, window, cx);
                            }
                            asked
                        })
                    })?;
                    if cancelled? {
                        break;
                    }
                    ensure!(Instant::now() < deadline, "no Quit confirmation");
                    pause(cx).await;
                },
                Step::HoldHistory => {
                    ensure!(history_hold.is_none(), "history publication already held");
                    history_hold = Some(HISTORY.try_acquire().context("history publication busy")?);
                }
                Step::ReleaseHistory => {
                    drop(history_hold.take().context("history publication not held")?);
                }
                Step::HoldPageReads => {
                    ensure!(read_permits.is_none(), "page reads already held");
                    read_permits = Some(Desktop::hold_page_reads().context("page read in flight")?);
                }
                Step::ReleasePageReads { fail } => {
                    FAIL_PAGE.store(*fail, std::sync::atomic::Ordering::Release);
                    drop(read_permits.take().context("page reads not held")?);
                }
                Step::HoldMessageCopy => {
                    ensure!(copy_permit.is_none(), "message copy already held");
                    copy_permit =
                        Some(Desktop::hold_message_copy().context("message copy already running")?);
                }
                Step::ReleaseMessageCopy => {
                    drop(copy_permit.take().context("no message copy held")?);
                }
                Step::LoseFollowup | Step::LoseAnswer => {
                    ensure!(delivery_probe.is_none(), "delivery probe already armed");
                    delivery_probe = cx.update(|_, cx| {
                        desktop.read_with(cx, |d, _| {
                            if matches!(step, Step::LoseAnswer) {
                                d.submissions.read(cx).driver().lose_answer()
                            } else {
                                d.submissions.read(cx).driver().lose_followup()
                            }
                        })
                    })??;
                    ensure!(delivery_probe.is_some(), "could not arm delivery probe");
                }
                Step::HoldQueueReceipt => {
                    ensure!(queue_wait.is_none() && first_wait.is_none(), "receipt already armed");
                    queue_wait = cx.update(|_, cx| {
                        desktop.read_with(cx, |d, cx| d.submissions.read(cx).driver().hold_receipt(|cmd| matches!(cmd, super::Command::EditQueuedMessage { .. })))
                    })??;
                    ensure!(queue_wait.is_some(), "could not hold queued edit");
                }
                Step::ReleaseQueueReceipt => {
                    let mut wait = queue_wait.take().context("queue receipt not armed")?;
                    let held = wait.try_recv().context("accepted edit must precede dispatch")?;
                    ensure!(held.release(), "could not return the queued edit receipt");
                }
                Step::HoldFirstReceipt => {
                    ensure!(
                        queue_wait.is_none() && first_wait.is_none() && first_receipt.is_none(),
                        "first receipt already armed"
                    );
                    first_wait = cx.update(|_, cx| {
                        desktop.read_with(cx, |d, cx| d.submissions.read(cx).driver().hold_receipt(|cmd| matches!(cmd, super::Command::StartSession { .. })))
                    })??;
                    ensure!(first_wait.is_some(), "could not arm first receipt");
                }
                Step::WaitFirstReceipt { working } => {
                    use tokio::sync::oneshot::error::TryRecvError;
                    let mut wait = first_wait.take().context("first receipt not armed")?;
                    let held = loop {
                        match wait.try_recv() {
                            Ok(value) => break value,
                            Err(TryRecvError::Closed) => anyhow::bail!("first receipt cancelled"),
                            Err(TryRecvError::Empty) => {}
                        }
                        ensure!(Instant::now() < deadline, "no accepted first receipt");
                        pause(cx).await;
                    };
                    let receipt = held.receipt();
                    let session = receipt
                        .session_id
                        .as_deref()
                        .context("no accepted Session")?;
                    ensure!(receipt.turn_id.is_some(), "no accepted Turn");
                    // The lost-result journeys still require completion before shutdown.
                    // A live Stop journey must collect the receipt while work is ongoing.
                    let expected = if *working {
                        super::TurnStatus::Working
                    } else {
                        super::TurnStatus::Completed
                    };
                    while !cx.update(|_, cx| {
                        desktop.read_with(cx, |d, _| {
                            d.model.read(cx)
                                .session(session)
                                .is_some_and(|row| row.latest_turn_status == expected)
                        })
                    })?? {
                        ensure!(
                            Instant::now() < deadline,
                            "admitted Turn did not reach {expected:?}"
                        );
                        pause(cx).await;
                    }
                    first_receipt = Some(held);
                }
                Step::ReleaseFirstReceipt => {
                    ensure!(
                        first_receipt
                            .take()
                            .context("no accepted receipt held")?
                            .release(),
                        "could not return the first receipt to the result channel"
                    );
                }
                Step::HoldOrdinary | Step::HoldControl => {
                    ensure!(held.is_none(), "dispatch already held");
                    held = cx.update(|_, cx| {
                        desktop.read_with(cx, |d, _| {
                            d.submissions.read(cx).driver().hold_lane(matches!(step, Step::HoldControl))
                        })
                    })??;
                    ensure!(held.is_some(), "could not hold dispatch");
                }
                Step::DeleteDuringGap => {
                    let (workspace, id) = cx.update(|_, cx| {
                        desktop.read_with(cx, |d, _| -> Result<_> {
                            ensure!(!d.submissions.read(cx).online && !d.recovery.connecting(), "expected an offline window");
                            let [row] = d.model.read(cx).snapshot.sessions.as_slice() else {
                                anyhow::bail!("expected one local session")
                            };
                            ensure!(
                                row.side_chat_parent_id.is_none() && !row.latest_turn_status.is_active(),
                                "expected a settled local session"
                            );
                            Ok((d.host.workspace.clone(), row.id.clone()))
                        })
                    })???;
                    workspace.delete_during_gap(id.clone()).await.map_err(anyhow::Error::msg)?;
                    removed_session = Some(id);
                }
                Step::CheckRemovedSession => {
                    let id = removed_session.as_deref().context("missing deletion")?;
                    loop {
                        let settled = cx.update(|_, cx| {
                            desktop.read_with(cx, |d, _| -> Result<bool> {
                                ensure!(d.submissions.read(cx).online && d.model.read(cx).session(id).is_none(), "stale subscription");
                                ensure!(
                                    d.tabs.values().map(|view|view.read(cx)).all(|tab| tab.session.as_deref() != Some(id)),
                                    "deleted session still open"
                                );
                                ensure!(
                                    d.composers.removed_composer_empty(id).map_err(anyhow::Error::msg)?,
                                    "deleted session retained its saved draft or pending delivery"
                                );
                                Ok(!d.panel_store.unsaved() && d.panel_store.get(id).is_none()
                                    && d.model.read(cx).setting(crate::inspector::PANEL_SETTING)
                                        .is_none_or(|panels| panels.get(id).is_none()))
                            })
                        })???;
                        if settled {
                            break;
                        }
                        ensure!(Instant::now() < deadline, "deleted session retained its panel");
                        pause(cx).await;
                    }
                }
                Step::RearchiveSession => {
                    ensure!(held.is_some(), "hold Restore before the competing writes");
                    let workspace =
                        cx.update(|_, cx| desktop.read_with(cx, |d, _| d.host.workspace.clone()))??;
                    tokio::task::spawn_blocking(move || {
                        workspace
                            .rearchive_only_session()
                            .map_err(anyhow::Error::msg)
                    })
                    .await??;
                }
                Step::ReleaseDispatch => {
                    held.take()
                        .context("dispatch not held")?
                        .send(())
                        .map_err(|_| anyhow::anyhow!("dispatch hold expired"))?;
                }
                Step::FillOrdinary => {
                    ensure!(held.is_some(), "hold dispatch before filling the lane");
                    ensure!(
                        cx.update(
                            |_, cx| desktop.read_with(cx, |d, cx| d.submissions.read(cx).driver().fill_ordinary())
                        )??,
                        "ordinary lane was not full"
                    );
                }
                Step::Panic => {
                    // Exercise the real hook, then exit without GPUI or engine
                    // shutdown even if the platform catches task panics.
                    let _ = std::panic::catch_unwind(|| panic!("private driver panic payload"));
                    std::process::exit(101);
                }
                Step::Mark { name } => ensure!(valid_marker(name), "invalid marker"),
                Step::Sleep { ms } => {
                    ensure!(
                        *ms <= 65000
                            && start.elapsed() + Duration::from_millis(*ms)
                                <= Duration::from_secs(240),
                        "sleep exceeds the observation window"
                    );
                    cx.background_executor()
                        .timer(Duration::from_millis(*ms))
                        .await;
                }
                Step::AwaitSignal { name } => {
                    ensure!(valid_marker(name), "invalid signal");
                    let path = self
                        .directory
                        .parent()
                        .context("scratch root")?
                        .join("control")
                        .join(name);
                    let until = (Instant::now() + Duration::from_secs(30))
                        .min(start + Duration::from_secs(240));
                    while !path
                        .symlink_metadata()
                        .is_ok_and(|metadata| metadata.is_file())
                    {
                        ensure!(Instant::now() < until, "signal {name} did not arrive");
                        pause(cx).await;
                    }
                }
                Step::FocusPeerComposer => cx.update(|w, cx| -> Result<()> {
                    let focus = desktop.read_with(cx, |d, cx| {
                        d.focused_peer(cx)?.read(cx).driver_composer(cx).map(|c| c.focus)
                    })?.context("remote composer unavailable")?;
                    focus.focus(w, cx);
                    Ok(())
                })??,
                Step::DropPeerFiles { .. } | Step::CheckNoComposer | Step::CheckNoPeerRestore | Step::CheckMessageCollapsed | Step::CheckDiffCollapsed => {
                    let key = cx.update(|_, cx| desktop.read_with(cx, |d, cx| d.state(cx).active))??;
                    let control = if matches!(step, Step::CheckNoPeerRestore) {
                        Control::Sidebar(SidebarControl::RestorePeer)
                    } else if matches!(step, Step::CheckDiffCollapsed) {
                        Control::Output(OutputControl::Diff)
                    } else if matches!(step, Step::CheckMessageCollapsed) {
                        Control::Output(OutputControl::Message)
                    } else {
                        Control::Archive(ArchiveControl::Composer)
                    };
                    let action_id = cx.update(|_,cx| desktop.read_with(cx,|d,cx| {
                        if matches!(step,Step::CheckNoPeerRestore) {
                            control.action_id(d,cx)
                        } else {
                            d.focused_peer(cx).map(|v| format!("peer-composer-{}", v.entity_id()))
                        }
                    }))??;
                    if matches!(step,Step::CheckNoPeerRestore) {
                        ensure!(action_id.is_some(),"missing archived Session for Restore check");
                    }
                    cx.update(|window, cx| {
                        cx.set_global(ControlTarget {
                            control,
                            window: window.window_handle(),
                            key,
                            action_id,
                            center: None,
                            hitbox: None,
                        })
                    })?;
                    frame(cx, deadline, true).await?;
                    let center = cx.update(|_, cx| cx.remove_global::<ControlTarget>().center)?;
                    let painted = center.is_some();
                    if let Step::DropPeerFiles { alternate } = step {
                        let point = center.context("remote composer was not painted")?;
                        let enter = if *alternate { files::Gesture::EnterAlternate } else { files::Gesture::Enter };
                        for gesture in [enter, files::Gesture::Drop] {
                            cx.update(|w, cx| -> Result<()> {
                                ensure!(desktop.read_with(cx, |d, cx| {
                                    d.focused_peer(cx).is_some_and(|v| v.read(cx).driver_composer(cx).is_some_and(|c| c.project_template.is_none()))
                                })?, "remote composer unavailable");
                                files.perform_at(&gesture, &self.directory, point, w, cx)
                            })??;
                            frame(cx, deadline, true).await?;
                        }
                    } else if matches!(step, Step::CheckNoPeerRestore) {
                        ensure!(!painted,"read-only computer painted Restore");
                    } else if matches!(step, Step::CheckDiffCollapsed) {
                        ensure!(painted, "The collapsed diff card did not return");
                    } else if matches!(step, Step::CheckMessageCollapsed) {
                        ensure!(painted, "Show full text did not return after Show less");
                    } else {
                        ensure!(
                            !painted,
                            "the archived conversation painted a message composer"
                        );
                    }
                }
                Step::WaitPageError | Step::WaitOutput { .. } => {
                    let (expected, retry, command, receipt) = match step {
                        Step::WaitOutput {
                            retry,
                            page,
                            pages,
                            sha256,
                            command,
                            receipt,
                        } => (
                            Some(json!({"page": page, "pages": pages, "sha256": sha256})),
                            *retry,
                            *command,
                            receipt.as_slice(),
                        ),
                        // A new committed revision cannot inherit the live
                        // text, even if its length and preview happen to agree.
                        _ => (None, true, false, &[][..]),
                    };
                    loop {
                        let key = cx.update(|_, cx| desktop.read_with(cx, |d, cx| d.state(cx).active))??;
                        cx.update(|window, cx| {
                            cx.set_global(OutputFrame {
                                command,
                                retry: false,
                                receipt: (!receipt.is_empty()).then(Vec::new),
                                key,
                                window: window.window_handle(),
                                value: None,
                            })
                        })?;
                        frame(cx, deadline, true).await?;
                        let observed = cx.update(|_, cx| cx.remove_global::<OutputFrame>())?;
                        let actual = observed.value;
                        let fields = observed.receipt.unwrap_or_default();
                        if actual == expected
                            && fields.ends_with(receipt)
                            && (!retry || observed.retry)
                        {
                            painted_output = actual;
                            if let Some(value) = &mut painted_output
                                && !receipt.is_empty()
                            {
                                value["receipt"] = json!(&fields[fields.len() - receipt.len()..]);
                            }
                            break;
                        }
                        ensure!(
                            Instant::now() + Duration::from_millis(100) < deadline,
                            "expected output {expected:?}, painted {actual:?} with fields {fields:?}"
                        );
                        pause(cx).await;
                    }
                }
                Step::Wait { state, timeout_ms } => {
                    ensure!(!state.is_empty(), "empty wait");
                    loop {
                        // The full snapshot is for the journal. Building it 40 times
                        // a second would show up in a scored stream.
                        let near = desktop.read_with(cx, |d, cx| {
                            state.iter().all(|(key, val)| {
                                polled(d, key, cx).is_none_or(|actual| actual == *val)
                            })
                        })?;
                        if near || Instant::now() >= deadline {
                            let actual = cx.update(|w, cx| snapshot(desktop, w, cx))??;
                            if state.iter().all(|(key, val)| actual.get(key) == Some(val)) {
                                observed = Some(actual);
                                break;
                            }
                            ensure!(
                                Instant::now() < deadline,
                                "step {index} timed out waiting for {state:?}, observed {actual}"
                            );
                        }
                        if background {
                            frame(cx, deadline, false).await?;
                        } else if timeout_ms.is_some_and(|ms| ms > 15_000) {
                            cx.background_executor()
                                .timer(Duration::from_millis(250))
                                .await;
                        } else {
                            pause(cx).await;
                        }
                    }
                }
                Step::Resize { width, height } => {
                    ensure!(
                        (800..=1920).contains(width) && (600..=1200).contains(height),
                        "resize outside limits"
                    );
                    let target = size(px(*width as f32), px(*height as f32));
                    #[cfg(windows)]
                    if env::var("BYTEBITE_CODE_NATIVE_SECONDARY").as_deref() == Ok("passive") {
                        resize_without_activation(cx, target)?;
                    } else {
                        cx.update(|w, _| w.resize(target))?;
                    }
                    #[cfg(not(windows))]
                    cx.update(|w, _| w.resize(target))?;
                }
                Step::Capture => {
                    let (image, source, state) = cx.update(|w, cx| -> Result<_> {
                        #[cfg(target_os = "linux")]
                        let (image, source) = x11::capture(w)?;
                        #[cfg(not(target_os = "linux"))]
                        let (image, source) = {
                            let image = w.render_to_image()?;
                            let source = json!({
                                "source":"gpui","width":image.width(),"height":image.height()
                            });
                            (image, source)
                        };
                        Ok((image, source, snapshot(desktop, w, cx)?))
                    })??;
                    observed = Some(state);
                    capture = Some(source);
                    pending_image = Some(image);
                }
                Step::QuoteSidePassage { passage } => cx.update(|w, cx| -> Result<()> {
                    desktop.update(cx, |d, cx| -> Result<()> {
                        let key = d.state(cx).active;
                        ensure!(d.driver_side_editor(w, cx) && d.side_of(key, cx).is_none(),
                            "expected a focused new Side chat");
                        let history = d.tabs[&key].read(cx).history.as_ref().context("missing main history")?;
                        let turn = history.control.latest_turn.as_ref().context("missing main Turn")?;
                        ensure!(!passage.is_empty() && history.items.get(&turn.id).into_iter().flatten()
                            .any(|item| item.kind == ItemKind::AssistantMessage
                                && item.text.preview.contains(passage.as_str())), "passage unavailable");
                        ensure!(d.start_side_quote(key, passage, w, cx), "Side quote rejected");
                        Ok(())
                    })?
                })??,
                Step::CheckSideDraft { text, quote } => cx.update(|_, cx| -> Result<()> {
                    desktop.read_with(cx, |d, cx| -> Result<()> {
                        let key = d.side_of(d.state(cx).active, cx).context("missing Side chat")?;
                        let tab = d.tab(key,cx).context("missing Side editor")?;
                        let mut expected = super::Draft { text: text.clone(), ..Default::default() };
                        if let Some(quote) = quote {
                            expected.comments.push(super::edits::ReviewComment::Reply {
                                quote: quote.clone(), comment: String::new(),
                            });
                        }
                        ensure!(tab.draft == expected && tab.input.read(cx).value().as_ref() == text.as_str(),
                            "wrong Side editor text or structured quote");
                        Ok(())
                    })?
                })??,
                Step::AddRecallQuote => cx.update(|w, cx| -> Result<()> {
                    require_editor(desktop, w, cx)?;
                    desktop.update(cx, |d, cx| -> Result<()> {
                        let key = d.state(cx).active;
                        d.tabs[&key].update(cx, |tab, cx| tab.save_quote("A local passage", "Keep this comment", cx))
                            .map_err(anyhow::Error::msg)?;
                        let draft = &d.tabs[&key].read(cx).draft;
                        ensure!(draft.text.is_empty() && draft.attachment_ids.is_empty()
                            && matches!(draft.skills.as_slice(), [s] if s.name == "fixture-review")
                            && matches!(draft.comments.as_slice(), [super::edits::ReviewComment::Reply {quote, comment}]
                                if quote == "A local passage" && comment == "Keep this comment"),
                            "missing local recall context");
                        recall_context = Some(draft.clone());
                        cx.notify();
                        Ok(())
                    })??;
                    Ok(())
                })??,
                Step::CheckDraft {
                    text,
                    long_prefix,
                    queued_text,
                    review,
                    new_session,
                    recalled_files,
                    dropped_files,
                    pending_first,
                    pending_fork,
                } => loop {
                    let saved = cx.update(|_, cx| -> Result<bool> {
                        desktop.read_with(cx, |d, cx| -> Result<bool> {
                            let tab = d.tab(d.state(cx).active,cx).context("missing active tab")?;
                            ensure!(tab.session.is_none() == *new_session, "wrong draft target");
                            if let Some(queued) = queued_text {
                                let session = d.summary(d.state(cx).active, cx).context("missing queue owner")?;
                                ensure!(
                                    matches!(session.queue.entries.as_slice(), [entry]
                                        if entry.delivery_turn_id.is_none() && &entry.text == queued),
                                    "unexpected queued message"
                                );
                            }
                            if tab.saving.pending() || (!*pending_first && tab.sending.is_some()) {
                                return Ok(false);
                            }
                            let mut expected = super::Draft {
                                text: if *long_prefix { long_message() + text } else { text.clone() },
                                ..recall_context.clone().unwrap_or_default()
                            };
                            if let Some(review) = review {
                                expected.comments.push(review.clone());
                            }
                            if *recalled_files || *dropped_files {
                                expected
                                    .attachment_ids
                                    .clone_from(&tab.draft.attachment_ids);
                            }
                            ensure!(tab.draft == expected, "composer draft changed");
                            ensure!(
                                tab.input.read(cx).value().as_ref() == expected.text.as_str(),
                                "editor content changed"
                            );
                            let (stored, pending) = d
                                .composers
                                .saved_edit(&tab.editor)
                                .map_err(anyhow::Error::msg)?;
                            ensure!(stored == expected, "saved draft changed");
                            if *pending_first {
                                ensure!(*new_session && pending, "missing pending first send");
                                let commands = d.composers.pending_messages(&tab.editor).map_err(anyhow::Error::msg)?;
                                let [bytebite_code_contracts::Command::StartSession { command_id, .. }] =
                                    commands.as_slice() else {
                                        anyhow::bail!("expected exactly one pending first send")
                                    };
                                if let Some(held) = &first_receipt {
                                    ensure!(tab.sending.as_ref() == Some(command_id)
                                        && held.receipt().command_id == *command_id, "wrong held attempt");
                                } else {
                                    ensure!(tab.sending.is_none() && tab.uncertain, "expected explicit retry");
                                }
                                pending_id = Some(command_id.clone());
                            } else if *pending_fork {
                                ensure!(pending && tab.uncertain, "missing pending fork send");
                                let commands = d.composers.pending_messages(&tab.editor).map_err(anyhow::Error::msg)?;
                                let [bytebite_code_contracts::Command::SendMessage { command_id, session_id, text: sent }] =
                                    commands.as_slice() else {
                                        anyhow::bail!("expected one unresolved fork message")
                                    };
                                ensure!(tab.session.as_ref() == Some(session_id) && sent == text, "wrong earlier fork message");
                                fork_attempt = Some(command_id.clone());
                            } else {
                                ensure!(!pending && !tab.uncertain, "delivery still unresolved");
                            }
                            if *recalled_files {
                                files::check_recall(d, tab)?;
                            }
                            if *dropped_files {
                                files::check_drop(d, tab)?;
                            }
                            Ok(true)
                        })?
                    })??;
                    if saved {
                        break;
                    }
                    ensure!(Instant::now() < deadline, "draft did not settle");
                    pause(cx).await;
                },
                Step::ClickStop
                | Step::TaskRow { .. }
                | Step::ClickCheckDelivery
                | Step::ClickCheckSide
                | Step::ClickReopenSideDraft
                | Step::ClickSideStop
                | Step::ClickSideEdit
                | Step::ClickSideDelivery
                | Step::ClickSideRetry
                | Step::ClickEditStopped
                | Step::ClickEditQueued
                | Step::ClickQueueEditor
                | Step::ClickRemoveQueued
                | Step::ClickSteerQueued
                | Step::ClickEditReview
                | Step::ClickRemoveReview
                | Step::ClickApproval { .. }
                | Step::ClickQuestion { .. }
                | Step::ClickChild { .. }
                | Step::ClickArchive { .. }
                | Step::Sidebar { .. }
                | Step::ClickOutput { .. }
                | Step::ClickGenerated { .. }
                | Step::ClickRetry
                | Step::ClickResumeLimit
                | Step::ClickReplyImage
                | Step::ClickDetailImage
                | Step::ClickExport
                | Step::ClickRefresh
                | Step::ClickWorkspace
                | Step::HoverWorkspaceNotice
                | Step::ClickPermissions
                | Step::ClickModel
                | Step::ClickSidePanel
                | Step::ClickFork
                | Step::PanelPointer { .. }
                | Step::Pointer { .. }
                | Step::Click { .. } => {
                    let point = if let Step::Click { x, y } | Step::Pointer { x, y, .. } = step {
                        let point = gpui::point(px(*x as f32), px(*y as f32));
                        let viewport = cx.update(|w, _| w.viewport_size())?;
                        ensure!(
                            point.x < viewport.width && point.y < viewport.height,
                            "click outside test window"
                        );
                        point
                    } else if let Step::PanelPointer { tab, action } = step {
                        cx.update(|_, cx| desktop.read_with(cx, |d, cx| {
                            let mut point = d.inspector.read(cx).driver_panel_tab(tab)?;
                            // Start the gesture within the tab, away from its nested Close.
                            if matches!(action, Pointer::Press) {
                                point.x -= px(12.);
                            }
                            Some(point)
                        }))??.context("expected one visible panel tab")?
                    } else if matches!(step, Step::ClickReplyImage) {
                        cx.update(|_, cx| desktop.read_with(cx, |d, cx| {
                            d.tab(d.state(cx).active,cx)?.media.read(cx).driver_thumbnail.get()
                        }))??.context("no painted reply thumbnail")?
                    } else if let Step::ClickGenerated { file } = step {
                        cx.update(|w, cx| desktop.read_with(cx, |d, cx| {
                            let points = visible::generated(d, w, cx)?;
                            let mut hits = points.into_iter().filter(|(name, _)| *name == file.as_str());
                            let (_, point) = hits.next()?;
                            hits.next().is_none().then_some(point)
                        }))??.context("expected one visible generated file control")?
                    } else {
                        let control = match step {
                            Step::ClickStop => Control::Stop,
                            Step::TaskRow { control } => Control::TaskRow(*control),
                            Step::ClickCheckDelivery => Control::CheckDelivery,
                            Step::ClickCheckSide => Control::CheckSide,
                            Step::ClickReopenSideDraft => Control::ReopenSideDraft,
                            Step::ClickSideStop => Control::SideStop,
                            Step::ClickSideEdit => Control::SideEdit,
                            Step::ClickSideDelivery => Control::SideDelivery,
                            Step::ClickSideRetry => Control::SideRetry,
                            Step::ClickEditStopped => Control::EditStopped,
                            Step::ClickEditQueued => Control::EditQueued,
                            Step::ClickQueueEditor => Control::QueueEditor,
                            Step::ClickRemoveQueued => Control::RemoveQueued,
                            Step::ClickSteerQueued => Control::SteerQueued,
                            Step::ClickEditReview => Control::EditReview,
                            Step::ClickRemoveReview => Control::RemoveReview,
                            Step::ClickApproval { control } => Control::Approval(*control),
                            Step::ClickQuestion { control } => Control::Question(*control),
                            Step::ClickChild { control } => Control::Child(*control),
                            Step::ClickArchive { control, .. } => Control::Archive(*control),
                            Step::Sidebar { control } => Control::Sidebar(*control),
                            Step::ClickOutput { control } => Control::Output(*control),
                            Step::ClickRetry => Control::Retry,
                            Step::ClickResumeLimit => Control::ResumeLimit,
                            Step::ClickDetailImage => Control::DetailImage,
                            Step::ClickExport => Control::ExportCommand,
                            Step::ClickRefresh => Control::HistoryCheck,
                            Step::ClickWorkspace => Control::Workspace,
                            Step::HoverWorkspaceNotice => Control::WorkspaceNotice,
                            Step::ClickPermissions => Control::Permissions,
                            Step::ClickModel => Control::Model,
                            Step::ClickSidePanel => Control::SidePanel,
                            Step::ClickFork => Control::Fork,
                            _ => unreachable!(),
                        };
                        let (key, action_id) = cx.update(|_, cx| {
                            desktop.read_with(cx, |d, cx| (d.state(cx).active, control.action_id(d, cx)))
                        })??;
                        cx.update(|window, cx| {
                            cx.set_global(ControlTarget {
                                control,
                                window: window.window_handle(),
                                key,
                                action_id,
                                center: None,
                                hitbox: None,
                            })
                        })?;
                        // A worker can still be drawing a diagram, or a closing
                        // dialog can still shield the button beneath it. Wait
                        // for the target, then dispatch exactly one click.
                        loop {
                            frame(cx, deadline, true).await?;
                            if !matches!(
                                control,
                                Control::Output(
                                    OutputControl::Receipt | OutputControl::MessageRetry
                                    | OutputControl::DiagramExpand | OutputControl::InlineMarkdown
                                ) | Control::TaskRow(_) | Control::Child(_) | Control::Approval(_)
                                    | Control::SideStop | Control::SideEdit | Control::SideDelivery | Control::SideRetry
                                    | Control::Archive(
                                    ArchiveControl::Open | ArchiveControl::SettingsRestore
                                        | ArchiveControl::AfterTasks | ArchiveControl::StopTasks | ArchiveControl::CancelWait
                                )
                            ) || cx
                                .update(|window, cx| cx.global::<ControlTarget>().ready(window))?
                            {
                                break;
                            }
                            ensure!(Instant::now() < deadline, "{control:?} was not painted");
                        }
                        cx.update(|_, cx| -> Result<Point<Pixels>> {
                            let target = cx.remove_global::<ControlTarget>();
                            let point = target
                                .center
                                .with_context(|| format!("{control:?} was not painted"))?;
                            let enabled = desktop.read_with(cx, |d, cx| {
                                d.state(cx).active == key
                                    && control.action_id(d, cx) == target.action_id
                                    && d.state(cx).settings
                                        == matches!(
                                            control,
                                            Control::Archive(
                                                ArchiveControl::Open
                                                    | ArchiveControl::SettingsRestore
                                            )
                                        )
                                    && !d.state(cx).onboarding()
                                    && (d.search.is_none()
                                        || (d.visible_find(cx)
                                            && matches!(
                                                control,
                                                Control::Sidebar(_)
                                                    | Control::Archive(ArchiveControl::Archive)
                                            ))
                                        || control == Control::QueueEditor
                                        || control == Control::Output(OutputControl::ReplyCopy))
                                    && control.enabled(d, cx)
                            })?;
                            ensure!(enabled, "{control:?} unavailable");
                            Ok(point)
                        })??
                    };
                    let rearm = matches!(step, Step::ClickArchive {
                        control: ArchiveControl::CancelWait, rearm: true,
                    });
                    if rearm {
                        let (workspace, session) = cx.update(|w, cx| -> Result<_> {
                            w.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                                position: point, ..Default::default()
                            }), cx);
                            w.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                                position: point, button: MouseButton::Left, click_count: 1, ..Default::default()
                            }), cx);
                            desktop.read_with(cx, |d, _| {
                                let parent = d.summary(d.state(cx).active, cx).context("missing parent")?;
                                Ok((d.host.workspace.clone(), parent.id.clone()))
                            })?
                        })??;
                        let through = tokio::task::spawn_blocking(move || {
                            workspace.replace_archive_wait(&session).map_err(anyhow::Error::msg)
                        }).await??;
                        while cx.update(|_, cx| desktop.read_with(cx, |d, _| d.model.read(cx).snapshot.sequence))?? < through {
                            ensure!(Instant::now() < deadline, "replacement wait not observed");
                            pause(cx).await;
                        }
                        frame(cx, deadline, true).await?;
                    }
                    cx.update(|w, cx| -> Result<()> {
                        if matches!(step, Step::ClickRetry | Step::ClickSideRetry) {
                            // Split the real append-only wire log at the user action.
                            let root = self.directory.parent().context("missing driver root")?;
                            retry_offset =
                                Some(fs::metadata(root.join("trace/codex.jsonl"))?.len());
                        }
                        let pointer = match step {
                            Step::Pointer { action, .. } | Step::PanelPointer { action, .. } => Some(action),
                            _ => None,
                        };
                        if matches!(pointer, Some(Pointer::Exit)) {
                            w.dispatch_event(PlatformInput::MouseExited(gpui::MouseExitEvent {
                                position: point,
                                ..Default::default()
                            }), cx);
                            return Ok(());
                        }
                        let held = rearm || matches!(pointer, Some(Pointer::Drag | Pointer::Release));
                        w.dispatch_event(
                            PlatformInput::MouseMove(MouseMoveEvent {
                                position: point,
                                pressed_button: held.then_some(MouseButton::Left),
                                ..Default::default()
                            }),
                            cx,
                        );
                        let button = match step {
                            _ if matches!(pointer, Some(Pointer::Context)) => MouseButton::Right,
                            _ if matches!(pointer, Some(Pointer::Move | Pointer::Drag)) => return Ok(()),
                            Step::TaskRow { control: TaskControl::Hover }
                            | Step::HoverWorkspaceNotice => return Ok(()),
                            Step::Sidebar {
                                control: SidebarControl::Hover | SidebarControl::Status
                                    | SidebarControl::HoverCurrent | SidebarControl::HoverOther
                                    | SidebarControl::HoverActivity,
                            } => return Ok(()),
                            Step::Sidebar {
                                control: SidebarControl::Settings | SidebarControl::PeerArchiveIds | SidebarControl::HostAIds | SidebarControl::SourceMenu,
                            } => MouseButton::Right,
                            _ => MouseButton::Left,
                        };
                        if !held {
                            w.dispatch_event(
                                PlatformInput::MouseDown(MouseDownEvent {
                                    position: point,
                                    button,
                                    click_count: 1,
                                    ..Default::default()
                                }),
                                cx,
                            );
                        }
                        if matches!(pointer, Some(Pointer::Press)) {
                            return Ok(());
                        }
                        if matches!(step, Step::ClickStop) {
                            render::begin(render::Input::Stop, desktop, w, cx)?;
                        }
                        w.dispatch_event(
                            PlatformInput::MouseUp(MouseUpEvent {
                                position: point,
                                button,
                                click_count: 1,
                                ..Default::default()
                            }),
                            cx,
                        );
                        Ok(())
                    })??;
                }
                Step::Scroll {
                    x,
                    y,
                    delta,
                    across,
                } => {
                    cx.update(|w, cx| scroll(*x, *y, (*across, *delta), w, cx))??;
                }
                Step::Repeat {
                    count,
                    every_ms,
                    input,
                } => {
                    let count = u32::from(*count);
                    ensure!(
                        (1..=128).contains(&count)
                            && (16..=1000).contains(every_ms)
                            && start.elapsed() + Duration::from_millis(*every_ms) * count
                                <= Duration::from_secs(240),
                        "repeated input outside limits"
                    );
                    let began = Instant::now();
                    let latencies = Rc::new(RefCell::new(vec![None; count as usize]));
                    let mut seen = Vec::with_capacity(count as usize);
                    for turn in 0..count {
                        cx.update(|w, cx| {
                            input.perform(turn, desktop, latencies.clone(), w, cx)
                        })??;
                        // Absolute times: one late wake must not stretch the series.
                        let due = Duration::from_millis(*every_ms) * (turn + 1);
                        cx.background_executor()
                            .timer(due.saturating_sub(began.elapsed()))
                            .await;
                        seen.push(desktop.read_with(cx, |d, cx| input.outcome(d, cx))?);
                    }
                    repeated = Some(json!({"seen": seen, "latency_ms": *latencies.borrow()}));
                }
                Step::Input {
                    target,
                    text,
                    submit,
                } => cx.update(|w, cx| -> Result<()> {
                    ensure!(
                        text.len() <= 1024 && !text.contains(char::is_control),
                        "unexpected field input"
                    );
                    let peer_focus = if matches!(target, InputTarget::Peer) {
                        desktop.read_with(cx, |d, cx| {
                            d.focused_peer(cx)?.read(cx).driver_composer(cx).map(|c| c.focus)
                        })?
                    } else {
                        None
                    };
                    let valid = |w: &Window, cx: &App| {
                        desktop
                            .read_with(cx, |d, cx| match target {
                                InputTarget::Peer => !*submit
                                    && d.state(cx).on_remote_tab()
                                    && peer_focus.as_ref().is_some_and(|f| f.is_focused(w)),
                                InputTarget::Answer => {
                                    d.active_tab(cx).and_then(|t| t.driver_question(w, cx)).is_some_and(|q| q.editing)
                                }
                                InputTarget::Review => !*submit && d.inspector.read(cx).driver_review_focused(w,cx),
                                InputTarget::ReplaceSavedReview => d.driver_saved_review_bytes(w, cx).is_some(),
                                InputTarget::Side => d.driver_side_editor(w, cx),
                                InputTarget::Queue => d.active_tab(cx).is_some_and(|t| t.queue_edit_focused(w, cx)),
                                InputTarget::Search => {
                                    d.search.as_ref().is_some_and(|s| s.read(cx).focused(w, cx))
                                }
                                InputTarget::DocumentNumber => {
                                    d.inspector.read(cx).driver_document_edit(w, cx).is_some()
                                }
                                InputTarget::PanelSearch => w
                                    .context_stack()
                                    .iter()
                                    .any(|c| c.contains("DriverPanelSearch")),
                                InputTarget::FileTree => {
                                    !*submit
                                        && w.context_stack()
                                            .iter()
                                            .any(|c| c.contains("DriverFileTree"))
                                }
                            })
                            .unwrap_or(false)
                    };
                    ensure!(valid(w, cx), "test field is not focused");
                    if matches!(target, InputTarget::ReplaceSavedReview | InputTarget::DocumentNumber) {
                        let select = if cfg!(target_os = "macos") { "cmd-a" } else { "ctrl-a" };
                        ensure!(w.dispatch_keystroke(Keystroke::parse(select)?, cx), "select all ignored");
                    }
                    for ch in text.chars() {
                        ensure!(valid(w, cx), "test field lost focus");
                        let key = if ch == ' ' {
                            "space".into()
                        } else {
                            ch.to_string()
                        };
                        ensure!(
                            w.dispatch_keystroke(
                                Keystroke {
                                    key,
                                    key_char: Some(ch.to_string()),
                                    modifiers: Default::default()
                                },
                                cx
                            ),
                            "field input ignored"
                        );
                    }
                    if *submit {
                        ensure!(valid(w, cx), "submission target changed");
                        w.dispatch_keystroke(Keystroke::parse("enter")?, cx);
                    }
                    Ok(())
                })??,
                Step::AnswerQuestionBatch { first } => {
                    // Codex requires every answer. Cross at most 32 ordinary card
                    // steps per batch. Leave both endpoints to explicit clicks.
                    ensure!(matches!(*first, 2 | 34 | 66 | 98), "invalid question batch");
                    for expected in *first..(*first + 32).min(129) {
                        frame(cx, deadline, false).await?;
                        cx.update(|w, cx| -> Result<()> {
                            let q = desktop
                                .read_with(cx, |d, cx| d.active_tab(cx).and_then(|t| t.driver_question(w, cx)))?
                                .context("missing active question")?;
                            let card = q.focused_card.context("question lost focus")?;
                            ensure!(
                                q.step == expected
                                    && q.count == 129
                                    && !q.locked
                                    && q.choices.is_empty()
                                    && q.bytes == 0
                                    && batch_card.get_or_insert_with(|| card.clone()).as_str() == card,
                                "question changed at step {expected}"
                            );
                            // Pick, then advance before the single-choice timer.
                            for key in ["1", "enter"] {
                                let keystroke = Keystroke::parse(key)?;
                                w.dispatch_keystroke(keystroke.clone(), cx);
                                w.dispatch_event(
                                    PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }),
                                    cx,
                                );
                            }
                            Ok(())
                        })??;
                    }
                }
                Step::InsertLongMessage => {
                    use gpui::EntityInputHandler as _;
                    let text = long_message();
                    cx.update(|w, cx| -> Result<()> {
                        require_editor(desktop, w, cx)?;
                        let input =
                            desktop.read_with(cx, |d, _| d.tabs[&d.state(cx).active].read(cx).input.clone())?;
                        input.update(cx, |editor, cx| {
                            editor.replace_text_in_range(None, &text, w, cx);
                        });
                        Ok(())
                    })??;
                }
                Step::Text { text, .. } | Step::BranchSearch { text } => {
                    ensure!(
                        !text.is_empty() && text.len() <= 1024 && !text.contains(char::is_control),
                        "expected short printable text"
                    );
                    if text == "x"
                        && matches!(step, Step::Text { .. })
                        && let Some(delay) = cx.update(|_, cx| render::phase(cx))?
                    {
                        cx.background_executor().timer(delay).await;
                    }
                    cx.update(|window, cx| -> Result<()> {
                        if matches!(step, Step::BranchSearch { .. }) {
                            require_branch_search(desktop, window, cx)?;
                        } else {
                            require_editor(desktop, window, cx)?;
                        }
                        for ch in text.chars() {
                            let key = if ch == ' ' {
                                "space".to_owned()
                            } else {
                                ch.to_string()
                            };
                            let stroke = Keystroke {
                                key,
                                key_char: Some(ch.to_string()),
                                modifiers: Default::default(),
                            };
                            if text == "x" && matches!(step, Step::Text { .. }) {
                                render::begin(render::Input::Key, desktop, window, cx)?;
                            }
                            ensure!(
                                window.dispatch_keystroke(stroke, cx),
                                "text was not handled"
                            );
                        }
                        Ok(())
                    })??;
                }
                Step::Files { gesture } => {
                    cx.update(|w, cx| files.perform(gesture, &self.directory, w, cx))??
                }
                // Keep the drop and Quit in the same event-loop turn. The
                // background read cannot return to the editor in between.
                Step::DropAndQuit => cx.update(|w, cx| -> Result<()> {
                    files.perform(&files::Gesture::Drop, &self.directory, w, cx)?;
                    desktop.update(cx, |d, cx| -> Result<()> {
                        ensure!(
                            d.tabs[&d.state(cx).active].read(cx).intake.preparing(),
                            "drop did not start intake"
                        );
                        ensure!(d.can_finish_close(true, cx), "intake prevented hiding");
                        // Avoid opening a system modal on a broken build.
                        ensure!(
                            !d.can_finish_close(false, cx),
                            "Quit admitted unfinished attachments"
                        );
                        d.request_close(true, w, cx);
                        ensure!(!d.closing(), "Quit started during intake");
                        Ok(())
                    })??;
                    Ok(())
                })??,
                Step::PasteSample => cx.update(|w, cx| -> Result<()> {
                    require_editor(desktop, w, cx)?;
                    let sample =
                        gpui::ClipboardItem::new_string("Local acceptance sample.\n".repeat(4800));
                    let handled = desktop
                        .update(cx, |d, cx| d.tabs[&d.state(cx).active].update(cx, |tab, cx| tab.paste_attachments(&sample, w, cx)))?;
                    ensure!(handled, "large paste was not handled");
                    Ok(())
                })??,
                Step::SampleHistory { settled } => {
                    let file = files::history(&self.directory, *settled)?;
                    if *settled && self.steps.iter().any(|s| matches!(s, Step::ExtendSampleHistory)) {
                        sample_history = Some(file);
                    }
                }
                Step::ExtendSampleHistory => {
                    files::extend_history(sample_history.take().context("missing settled sample")?)?;
                }
                Step::FocusDocumentNumber => cx.update(|w, cx| -> Result<()> {
                    for _ in 0..128 {
                        w.focus_next(cx);
                        if desktop.read_with(cx, |d, cx| {
                            d.inspector.read(cx).driver_document_edit(w, cx).is_some()
                        })? {
                            return Ok(());
                        }
                    }
                    anyhow::bail!("document number not in tab order")
                })??,
                Step::FocusTabActions
                | Step::FocusSidebarToggle
                | Step::FocusCurrentClose
                | Step::FocusCurrentPaneClose
                | Step::FocusBeforeOtherSession
                | Step::FocusExtensionAsk
                | Step::FocusNewPanel
                | Step::FocusPanelSearch
                | Step::FocusAccess { .. }
                | Step::FocusReviewLines
                | Step::FocusAddReview
                | Step::FocusOpenFiles
                | Step::FocusFileTree
                | Step::FocusWrapLines
                | Step::FocusPreferredEditor
                | Step::FocusExpandFile
                | Step::FocusNextPage
                | Step::FocusPreviewHtml
                | Step::FocusExpandHtml
                | Step::FocusExpandReply
                | Step::FocusOpenLog
                | Step::FocusSessionsPage
                | Step::FocusLargerConversation
                | Step::FocusContinue
                | Step::FocusResume
                | Step::FocusRetryContinue
                | Step::FocusPanelTabClose => cx.update(|window, cx| -> Result<()> {
                    let context = match step {
                        Step::FocusTabActions => "DriverTabMenu",
                        Step::FocusSidebarToggle => "DriverSidebarToggle",
                        Step::FocusCurrentClose => "DriverCurrentClose",
                        Step::FocusCurrentPaneClose => "DriverCurrentPaneClose",
                        Step::FocusBeforeOtherSession => "DriverOtherSession",
                        Step::FocusExtensionAsk => "DriverExtensionAsk",
                        Step::FocusNewPanel => "DriverNewPanel",
                        Step::FocusPanelSearch => "DriverPanelSearch",
                        Step::FocusAccess { control } => match control {
                            AccessControl::Manage => "DriverAccessManage",
                            AccessControl::Toggle => "DriverAccessToggle",
                            AccessControl::Revoke => "DriverAccessRevoke",
                            AccessControl::Confirm => "DriverAccessConfirm",
                            AccessControl::Cancel => "DriverAccessCancel",
                            AccessControl::Retry => "DriverAccessRetry",
                        },
                        Step::FocusReviewLines => "DriverReviewLines",
                        Step::FocusAddReview => "DriverAddReview",
                        Step::FocusOpenFiles => "DriverOpenFiles",
                        Step::FocusFileTree => "DriverFileTree",
                        Step::FocusPreferredEditor => {
                            let state = desktop.read_with(cx, |d, cx| d.driver_editor_state(cx))?;
                            ensure!(state.is_object(), "isolated editor probe is not installed");
                            if state["editor_failure"] == true {
                                "DriverRetryEditor"
                            } else {
                                "DriverFileActions"
                            }
                        }
                        // Both are items of the same menu.
                        Step::FocusWrapLines | Step::FocusExpandFile => "DriverFileActions",
                        Step::FocusNextPage => "DriverNextPage",
                        Step::FocusPreviewHtml => "DriverPreviewHtml",
                        Step::FocusExpandHtml => "DriverExpandHtml",
                        Step::FocusExpandReply => "DriverExpandReply",
                        Step::FocusOpenLog => "DriverOpenLog",
                        Step::FocusSessionsPage => "DriverSessionsPage",
                        Step::FocusLargerConversation => "DriverLargerConversation",
                        Step::FocusContinue => "DriverContinue",
                        Step::FocusResume => "DriverResume",
                        Step::FocusRetryContinue => "DriverRetryContinue",
                        Step::FocusPanelTabClose => "PanelTabClose",
                        _ => unreachable!(),
                    };
                    for _ in 0..128 {
                        window.focus_next(cx);
                        if window.context_stack().iter().any(|c| c.contains(context)) {
                            if matches!(step, Step::FocusBeforeOtherSession) {
                                // Park one stop earlier. The journey sends an actual Tab.
                                window.focus_prev(cx);
                            }
                            return Ok(());
                        }
                    }
                    anyhow::bail!("{context} not in tab order")
                })??,
                Step::SamplePairing { device } => cx.update(|w, cx| -> Result<()> {
                    use bytebite_code_contracts::{RemotePairRequest, RemoteScope};
                    ensure!(!background, "pairing focus requires a visible window");
                    let prefs = desktop.read_with(cx, |d, _| d.preferences.clone())?;
                    let feed = pairing_feed.get_or_insert_with(|| {
                        prefs.update(cx, |view, cx| view.driver_pairing_feed(w, cx))
                    });
                    let sample = device.map(|number| RemotePairRequest {
                        request_id: format!("driver-request-{number}"),
                        host_id: "driver-host".into(),
                        client_id: format!("driver-phone-{number}"),
                        label: format!("Test phone {number}"),
                        digits: format!("12345{number:03}"),
                        scopes: vec![RemoteScope::Read, RemoteScope::Operate],
                        expires_at_ms: chrono::Utc::now().timestamp_millis() as u64 + 120_000,
                    });
                    feed.send_replace(sample.into_iter().collect());
                    Ok(())
                })??,
                Step::DesktopPair { phase } => {
                    let phase = *phase;
                    let (remote, mounted) = cx.update(|_, cx| {
                        desktop.read_with(cx, |d, cx| {
                            let mounted = if matches!(phase, desktop_pair::Phase::RevokeSibling)
                                && d.remote_tab_count() == 2
                                && matches!((sibling_rows(d,cx), sibling_editors(d, cx)),
                                    (Some([a, b]), Some([left, right])) if [left, right] == [b, a])
                            {
                                d.readers.selected(d.state(cx).remote).map(|(peer, _)| peer.clone())
                            } else {
                                None
                            };
                            (d.remote.clone(), mounted)
                        })
                    })??;
                    let remaining = (start + Duration::from_secs(235))
                        .saturating_duration_since(Instant::now());
                    let limit = if matches!(
                        phase,
                        desktop_pair::Phase::Host
                            | desktop_pair::Phase::HostA
                            | desktop_pair::Phase::HostB
                            | desktop_pair::Phase::HostSibling
                            | desktop_pair::Phase::HostArchive
                            | desktop_pair::Phase::HostRestore
                    ) {
                        remaining
                    } else {
                        remaining.min(Duration::from_secs(30))
                    };
                    tokio::spawn(async move {
                        tokio::time::timeout(limit, desktop_pair::run(phase, remote, mounted)).await
                    })
                    .await
                    .context("desktop pairing driver stopped")?
                    .context("desktop pairing driver timed out")??;
                }
                Step::RemoteHost => {
                    let (host, remote) = cx.update(|_, cx| {
                        desktop.read_with(cx, |d, _| (d.host.clone(), d.remote.clone()))
                    })??;
                    let remaining = (start + Duration::from_secs(235))
                        .saturating_duration_since(Instant::now());
                    tokio::spawn(async move {
                        tokio::time::timeout(remaining, remote::run(host, remote)).await
                    })
                    .await
                    .context("Remote host driver stopped")?
                    .context("Remote host driver timed out")??;
                }
                Step::RefreshUsage | Step::CompactSidebar | Step::PinMissingSession => {
                    let submitted = cx.update(|_, cx| {
                        desktop.update(cx, |d, cx| match step {
                            Step::RefreshUsage => bytebite_code_native::usage::submit(
                                &d.status_requests,
                                bytebite_code_native::dispatch::StatusAction::RefreshUsage,
                                cx,
                            ),
                            Step::CompactSidebar => d.preferences.update(cx, |prefs, cx| {
                                prefs.driver_compact_sidebar(cx)
                            }),
                            Step::PinMissingSession => d.submissions.send(
                                super::Purpose::Other,
                                super::Command::PinSession {
                                    command_id: super::id(),
                                    session_id: super::id(),
                                    pinned: true,
                                },
                                cx,
                            ),
                            _ => unreachable!(),
                        })
                    })??;
                    ensure!(submitted, "submission refused before engine admission");
                }
                Step::AddProject | Step::AddRemoteProject => {
                    cx.update(|_, cx| -> Result<()> {
                        let folder = self
                            .directory
                            .parent()
                            .context("missing driver root")?
                            .join("workspace");
                        let folder = if matches!(step, Step::AddRemoteProject) {
                            let project = folder.join("remote-workbench");
                            ensure!(project.is_dir() && project.canonicalize()? == project);
                            project
                        } else {
                            folder
                        };
                        let folder = folder.to_str().context("workspace name")?.to_owned();
                        let sent = desktop.update(cx, |d, cx| {
                            d.submissions.send(super::Purpose::WorkSettings,
                                super::Command::AddProject {
                                    command_id: super::id(),
                                    folder,
                                },
                                cx,
                            )
                        })?;
                        ensure!(sent, "could not add the isolated project");
                        Ok(())
                    })??
                }
                Step::Key { key } => cx.update(|w, cx| -> Result<()> {
                    let name = match key {
                        Key::Digit(n) => *["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"]
                            .get(*n as usize)
                            .context("expected one digit")?,
                        Key::Enter => {
                            require_editor(desktop, w, cx)?;
                            "enter"
                        }
                        Key::ModifiedEnter => {
                            require_editor(desktop, w, cx)?;
                            if cfg!(target_os = "macos") {
                                "cmd-enter"
                            } else {
                                "ctrl-enter"
                            }
                        }
                        Key::PopupEnter => {
                            ensure!(w.context_stack().iter().any(|c| c.contains("PopupMenu")), "expected a popup menu");
                            "enter"
                        }
                        Key::GalleryEnter => {
                            ensure!(desktop.read_with(cx, |d, cx| d.visible_gallery(cx).is_some())?, "expected the image gallery");
                            "enter"
                        }
                        Key::DialogEnter => {
                            ensure!(w.has_active_dialog(cx), "expected a dialog");
                            "enter"
                        }
                        Key::MenuEnter => {
                            ensure!(
                                w.context_stack().iter().any(|c| c.contains("DriverTabMenu")
                                    || c.contains("DriverRename")
                                    || c.contains("DriverPin")),
                                "not a session menu control"
                            );
                            "enter"
                        }
                        Key::PanelEnter
                        | Key::PanelDelete
                        | Key::HoldPanelDelete
                        | Key::MovePanelLeft => {
                            ensure!(panel_tab_focused(w), "expected the focused panel tab");
                            match key {
                                Key::PanelEnter => "enter",
                                Key::PanelDelete | Key::HoldPanelDelete => "delete",
                                _ => "alt-shift-left",
                            }
                        }
                        Key::ChooseBranch => {
                            require_branch_search(desktop, w, cx)?;
                            "enter"
                        }
                        Key::Preedit => {
                            use gpui::EntityInputHandler as _;
                            use gpui_component::{WindowExt as _, input::AnyInputState};
                            match w.focused_input(cx).context("no focused input")? {
                                AnyInputState::Input(input) => input.update(cx, |s, cx| {
                                    s.replace_and_mark_text_in_range(None, "に", Some(1..1), w, cx)
                                }),
                                AnyInputState::Textarea(input) => input.update(cx, |s, cx| {
                                    s.replace_and_mark_text_in_range(None, "に", Some(1..1), w, cx)
                                }),
                                _ => anyhow::bail!("expected a text field"),
                            }
                            return Ok(());
                        }
                        Key::Backspace => "backspace",
                        Key::Up => "up",
                        Key::Down => "down",
                        Key::ReviewEnter | Key::ShiftDown => {
                            ensure!(desktop.read_with(cx, |d, cx| d.inspector.read(cx).driver_diff_focused(w))?, "diff is not focused");
                            if matches!(key, Key::ReviewEnter) { "enter" } else { "shift-down" }
                        }
                        Key::SessionUp if cfg!(target_os = "macos") => "cmd-up",
                        Key::SessionDown if cfg!(target_os = "macos") => "cmd-down",
                        Key::SessionUp => "ctrl-up",
                        Key::SessionDown => "ctrl-down",
                        Key::Home => "home",
                        Key::PageUp => "pageup",
                        Key::PageDown => "pagedown",
                        Key::Equals => "=",
                        Key::Minus => "-",
                        Key::CopyDocument => {
                            ensure!(desktop.read_with(cx, |d,cx| d.inspector.read(cx).driver_pdf_focused(w, cx))?, "PDF selection is not focused");
                            if cfg!(target_os = "macos") { "cmd-c" } else { "ctrl-c" }
                        }
                        Key::End => "end",
                        Key::Left => "left",
                        Key::Right => "right",
                        Key::Escape | Key::EscapeRepeat => "escape",
                        Key::Tab => "tab",
                        Key::ShiftTab => "shift-tab",
                        Key::Space => "space",
                        Key::ShiftSpace => {
                            ensure!(
                                w.context_stack()
                                    .iter()
                                    .any(|c| c.contains("DriverExtensionAsk")
                                        || c.contains("PanelTabClose")),
                                "expected the focused panel or extensions button"
                            );
                            "shift-space"
                        }
                    };
                    let keystroke = Keystroke::parse(name)?;
                    if matches!(key, Key::Enter) {
                        render::begin(render::Input::Send, desktop, w, cx)?;
                    }
                    w.dispatch_keystroke(keystroke.clone(), cx);
                    if matches!(key, Key::HoldPanelDelete) {
                        w.dispatch_event(
                            PlatformInput::KeyDown(gpui::KeyDownEvent {
                                keystroke: keystroke.clone(),
                                is_held: true,
                                prefer_character_input: false,
                            }),
                            cx,
                        );
                    }
                    if matches!(key, Key::EscapeRepeat) {
                        // Some native input methods replay KeyDown without the repeat flag.
                        w.dispatch_keystroke(keystroke.clone(), cx);
                    }
                    w.dispatch_event(PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }), cx);
                    Ok(())
                })??,
                Step::Action { action } => cx.update(|w, cx| {
                    let action: Box<dyn gpui::Action> = match action {
                        Action::Quit => Box::new(crate::Quit),
                        Action::NewSession => Box::new(crate::NewSession),
                        Action::NewTab => Box::new(crate::NewTab),
                        Action::PreviousTab => Box::new(crate::PreviousTab),
                        Action::NextTab => Box::new(crate::NextTab),
                        Action::CloseTab => Box::new(crate::CloseTab),
                        Action::Split => Box::new(crate::Split),
                        Action::Settings => Box::new(crate::Settings),
                        Action::Search => Box::new(crate::Search),
                        Action::KeyboardShortcuts => Box::new(crate::KeyboardShortcuts),
                        Action::Find => Box::new(crate::Find),
                        Action::TogglePanel => Box::new(crate::TogglePanel),
                        Action::ToggleSidebar => Box::new(crate::ToggleSidebar),
                    };
                    w.dispatch_action(action, cx);
                })?,
            }
            let mut state = match observed {
                Some(state) => state,
                None => cx.update(|window, cx| snapshot(desktop, window, cx))??,
            };
            let at = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_millis() as u64;
            if capture.is_some() && state["peer_edit_files"] == 2 {
                let samples = cx.update(|_, cx| {
                    desktop.read_with(cx, |d, cx| {
                        use sha2::{Digest, Sha256};
                        let c = d.focused_peer(cx)?.read(cx).driver_composer(cx)?;
                        Some(
                            c.files
                                .iter()
                                .map(|file| {
                                    let digest = Sha256::digest(file.bytes.as_slice());
                                    json!({"name":file.name, "sha256":format!("{digest:x}")})
                                })
                                .collect::<Vec<_>>(),
                        )
                    })
                })??;
                state["peer_samples"] = json!(samples);
            }
            if let Some(events) = &delivery_probe {
                while let Ok(event) = events.try_recv() {
                    delivery_events.push(event);
                }
                state["delivery_events"] = json!(delivery_events);
            }
            if let Some(command) = fork_attempt {
                state["pending_fork"] = json!(command);
            }
            if let Some(command) = pending_id {
                state["pending_first"] = json!(command);
            }
            if let Some(held) = &first_receipt {
                let receipt = held.receipt();
                state["held_first"] = json!({
                    "command_id": receipt.command_id,
                    "session_id": receipt.session_id,
                    "turn_id": receipt.turn_id
                });
            }
            if let Some(output) = painted_output {
                state["painted_output"] = output;
            }
            if let Step::Sidebar { control } = step {
                state["sidebar_action"] = json!(control);
            }
            if let Some(repeated) = repeated {
                state["repeated"] = repeated;
            }
            if let Some(offset) = retry_offset {
                state["wire_bytes_before_retry"] = json!(offset);
            }
            if let Step::Mark { name } = step
                && matches!(
                    name.as_str(),
                    "tasks-observed" | "release-b" | "before-stop"
                )
            {
                let root = self.directory.parent().context("missing driver root")?;
                let field = if name == "before-stop" {
                    "wire_bytes_before_stop"
                } else if name == "release-b" {
                    "wire_bytes_before_followup"
                } else {
                    "wire_bytes_before_quit"
                };
                state[field] = json!(fs::metadata(root.join("trace/codex.jsonl"))?.len());
            }
            if matches!(step, Step::Mark { name } if name == "before-send") {
                let root = self.directory.parent().context("missing driver root")?;
                state["wire_bytes_before_send"] =
                    json!(fs::metadata(root.join("trace/codex.jsonl"))?.len());
            }
            // Encoding can yield to other updates. Freeze the observation before it does.
            if let Some(image) = pending_image {
                let first = image.pixels().next().context("empty frame")?;
                ensure!(image.pixels().any(|p| p != first), "uniform frame");
                let path = self.directory.join(format!("{index:03}.png"));
                let mut file = File::create_new(path)?;
                cx.background_executor()
                    .spawn(async move { image.write_to(&mut file, image::ImageFormat::Png) })
                    .await?;
            }
            journal(
                &mut self.log,
                &json!({"kind":"native_driver","protocol":PROTOCOL,"index":index,"op":op,"state":state,"capture":capture,
                    "at":at,
                    "name":match step {Step::Mark{name}|Step::AwaitSignal{name}=>Some(name),_=>None}}),
            )?;
        }
        if let Some(probe) = cx.update(|_, cx| render::take(cx))? {
            journal(&mut self.log, &probe)?;
        }
        Ok(())
    }
}

// One write per record. Formatting JSON straight into the file makes a system
// call per token, which measured runs then count as work of the app.
fn journal(log: &mut File, record: &Value) -> Result<()> {
    let mut line = serde_json::to_vec(record)?;
    line.push(b'\n');
    Ok(log.write_all(&line)?)
}

impl Paced {
    fn perform(
        self,
        turn: u32,
        desktop: &WeakEntity<Desktop>,
        latencies: Rc<RefCell<Vec<Option<f64>>>>,
        w: &mut Window,
        cx: &mut App,
    ) -> Result<()> {
        match self {
            Self::ToggleSidebar => w.dispatch_action(Box::new(crate::ToggleSidebar), cx),
            Self::Scroll { x, y, delta } => scroll(x, y, (0, delta), w, cx)?,
            Self::Type => {
                require_editor(desktop, w, cx)?;
                // Words, so the text also wraps and breaks.
                let (key, typed) = match turn % 6 {
                    5 => ("space".to_owned(), ' '),
                    _ => ("e".to_owned(), 'e'),
                };
                let stroke = Keystroke {
                    key,
                    key_char: Some(typed.to_string()),
                    modifiers: Default::default(),
                };
                let sent = Instant::now();
                ensure!(w.dispatch_keystroke(stroke, cx), "text was not handled");
                // The first callback runs before the frame that draws the
                // character, the second one after it.
                w.on_next_frame(move |w, _| {
                    w.on_next_frame(move |_, _| {
                        latencies.borrow_mut()[turn as usize] =
                            Some(sent.elapsed().as_secs_f64() * 1_000.);
                    });
                });
            }
        }
        Ok(())
    }

    fn outcome(self, d: &Desktop, cx: &App) -> Value {
        let tab = d.tab(d.state(cx).active, cx);
        match self {
            Self::ToggleSidebar => json!(d.state(cx).sidebar),
            Self::Type => json!(tab.map(|t| t.input.read(cx).value().len())),
            // The Turn, not its index: older pages arrive above it meanwhile.
            Self::Scroll { .. } => json!(tab.and_then(|t| {
                let top = t.list.logical_scroll_top().item_ix;
                Some(&t.history.as_ref()?.turns.get(top)?.id)
            })),
        }
    }
}

fn scroll(x: u16, y: u16, (across, delta): (i16, i16), w: &mut Window, cx: &mut App) -> Result<()> {
    let position = gpui::point(px(x.into()), px(y.into()));
    let viewport = w.viewport_size();
    ensure!(
        position.x < viewport.width
            && position.y < viewport.height
            && delta.unsigned_abs() <= 2048
            && across.unsigned_abs() <= 2048,
        "invalid scroll"
    );
    w.dispatch_event(
        PlatformInput::MouseMove(MouseMoveEvent {
            position,
            ..Default::default()
        }),
        cx,
    );
    w.dispatch_event(
        PlatformInput::Scroll(gpui::ScrollEvent {
            position,
            delta: gpui::ScrollDelta::Pixels(gpui::point(
                px(f32::from(across)),
                px(f32::from(delta)),
            )),
            ..Default::default()
        }),
        cx,
    );
    Ok(())
}

// Fail a transcript read before the collection is touched. Engine control,
// dispatch, provider I/O and receipts still use the real application paths.
pub(super) fn side_history_fault() -> bool {
    history_fault("unavailable-side-history")
}

pub(super) fn main_history_fault() -> bool {
    history_fault("unavailable-main-history")
}

fn history_fault(marker: &str) -> bool {
    env::var_os("BYTEBITE_CODE_CODEX_CONTROL_DIR")
        .is_some_and(|dir| PathBuf::from(dir).join(marker).is_file())
}

fn valid_marker(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn branch_search(d: &Desktop, w: &Window, cx: &App) -> bool {
    d.state(cx).popover == Some(super::Popover::Checkout)
        && d.checkout
            .as_ref()
            .is_some_and(|v| v.read(cx).workspace_search_focused(w, cx))
}

fn require_branch_search(desktop: &WeakEntity<Desktop>, w: &Window, cx: &App) -> Result<()> {
    ensure!(
        desktop.read_with(cx, |d, cx| branch_search(d, w, cx))?,
        "draft branch search is not focused"
    );
    Ok(())
}

fn panel_tab_focused(window: &Window) -> bool {
    let stack = window.context_stack();
    stack.iter().any(|c| c.contains("DriverPanelTab"))
        && !stack.iter().any(|c| c.contains("PanelTabClose"))
}

// One native insertion. Finish a multi-byte scalar beyond the 2 MiB
// history display budget without a large script or the system clipboard.
fn long_message() -> String {
    let mut line = "0123456789abcdef".repeat(8);
    line.pop();
    line.push('\n');
    let mut text = line.repeat(16 * 1024);
    text.pop();
    text.push_str("🦈é");
    text
}

fn require_editor(desktop: &WeakEntity<Desktop>, w: &Window, cx: &App) -> Result<()> {
    ensure!(
        desktop.read_with(cx, |d, cx| editor_focused(d, w, cx))?,
        "composer is not focused"
    );
    Ok(())
}

fn editor_focused(d: &Desktop, w: &Window, cx: &App) -> bool {
    !d.state(cx).settings
        && !d.state(cx).onboarding()
        && d.search.is_none()
        && d.state(cx).popover.is_none()
        && d.tab(d.state(cx).active, cx)
            .is_some_and(|t| t.input.focus_handle(cx).is_focused(w))
}

// GPUI's Win32 resize calls SetWindowPos without SWP_NOACTIVATE, even
// for a no-op resize. Preserve both focus and stacking on a shared desktop.
#[cfg(windows)]
fn resize_without_activation(
    cx: &mut AsyncWindowContext,
    target: gpui::Size<Pixels>,
) -> Result<()> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::{
        Foundation::{HWND, RECT},
        UI::WindowsAndMessaging::{
            GetWindowRect, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
        },
    };
    let (handle, current, scale) = cx.update(|window, _| -> Result<_> {
        let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window)?.as_raw()
        else {
            anyhow::bail!("expected Win32 driver window")
        };
        Ok((handle.hwnd, window.viewport_size(), window.scale_factor()))
    })??;
    if current == target {
        return Ok(());
    }
    let hwnd = HWND(handle.get() as *mut _);
    let delta = |a: Pixels, b: Pixels| ((a - b).as_f32() * scale).round() as i32;
    let mut rect = RECT::default();
    // SAFETY: The driver is on the window thread. No yield separates
    // reading our live HWND and resizing it outside the GPUI borrow.
    unsafe {
        GetWindowRect(hwnd, &mut rect)?;
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            rect.right - rect.left + delta(target.width, current.width),
            rect.bottom - rect.top + delta(target.height, current.height),
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
        )?;
    }
    Ok(())
}

fn snapshot(desktop: &WeakEntity<Desktop>, w: &mut Window, cx: &mut App) -> Result<Value> {
    #[cfg(windows)]
    if env::var_os("BYTEBITE_CODE_NATIVE_SECONDARY").is_some() {
        let primary = cx.primary_display().context("missing primary display")?;
        let current = w.display(cx).context("missing test display")?;
        ensure!(
            current.id() != primary.id(),
            "test moved to the primary display"
        );
    }
    let composing = super::chrome::composing(w, cx);
    let mut state = desktop.read_with(cx, |d, cx| inspect(d, w, cx, composing))?;
    state["dialog"] = json!(w.has_active_dialog(cx));
    Ok(state)
}

// Projects exposes both fixtures under one computer. Pick by stable ID so
// read acknowledgements or reordering cannot change the requested sibling.
fn sibling_rows<'a>(d: &Desktop, cx: &'a App) -> Option<[&'a str; 2]> {
    use super::sidebar::Row;
    if d.sidebar.read(cx).activity
        || !matches!(
            d.sidebar.read(cx).sidebar_rows.first(),
            Some(Row::Computer { source: 0 })
        )
    {
        return None;
    }
    let mut rows = d
        .sidebar
        .read(cx)
        .sidebar_rows
        .iter()
        .filter_map(|row| match row {
            Row::Session {
                source: 1, session, ..
            } => Some(session.as_str()),
            _ => None,
        });
    let mut ids = [rows.next()?, rows.next()?];
    ids.sort_unstable();
    (rows.next().is_none() && ids[0] != ids[1]).then_some(ids)
}

fn sibling_editors<'a>(d: &'a Desktop, cx: &'a App) -> Option<[&'a str; 2]> {
    let (peer, selected) = d.readers.selected(d.state(cx).remote)?;
    let epoch = selected.epoch.as_deref()?;
    let mut panes = d.state(cx).layout.panes.iter().map(|pane| {
        let view = d.reader_for(pane.current)?.read(cx);
        let editor = view.driver_composer(cx)?;
        view.showing(peer, epoch, editor.session)
            .then_some(editor.session)
    });
    let ids = [panes.next()??, panes.next()??];
    (panes.next().is_none() && ids[0] != ids[1]).then_some(ids)
}

/// The keys a scored stream polls for. They mean the same as in `inspect`.
fn polled(d: &Desktop, key: &str, cx: &App) -> Option<Value> {
    let tab = d.tab(d.state(cx).active, cx);
    match key {
        "status" => Some(json!(tab.and_then(latest_turn).map(|t| t.status))),
        "reply_bytes" => Some(json!(reply_bytes(tab))),
        "draft_bytes" => Some(json!(tab.map(|t| t.draft.text.len()))),
        _ => None,
    }
}

fn latest_turn(tab: &super::Conversation) -> Option<&bytebite_code_contracts::TurnOverview> {
    let control = tab.control()?;
    control.latest_turn.as_ref().filter(|turn| {
        tab.session.as_ref() == Some(&control.session_id) && turn.session_id == control.session_id
    })
}

fn reply_bytes(tab: Option<&super::Conversation>) -> usize {
    tab.and_then(|t| t.history.as_ref())
        .zip(tab.and_then(latest_turn))
        .and_then(|(history, turn)| history.items.get(&turn.id))
        .into_iter()
        .flatten()
        .filter(|item| item.kind == ItemKind::AssistantMessage)
        .map(|item| item.text.preview.len())
        .sum()
}

fn inspect(d: &Desktop, w: &Window, cx: &App, composing: bool) -> Value {
    let tab = d.tab(d.state(cx).active, cx);
    let history = tab.and_then(|t| t.history.as_ref());
    let side = d
        .side_of(d.state(cx).active, cx)
        .and_then(|key| d.tab(key, cx));
    let turn = tab.and_then(latest_turn);
    let session = turn.and_then(|t| d.model.read(cx).session(&t.session_id));
    let undo = &d.sidebar.read(cx).sidebar_state.undo;
    let offer = d.sidebar.read(cx).driver_offer();
    let active_peer = d.sidebar.read(cx).driver_activity_archive(None, cx);
    let replies = history.zip(turn).and_then(|(h, t)| h.items.get(&t.id));
    let text_bytes = reply_bytes(tab);
    let viewport = w.viewport_size();
    let peer_group = d.sidebar.read(cx).driver_archive_group();
    let peer_edit = d
        .focused_peer(cx)
        .and_then(|peer| peer.read(cx).driver_composer(cx));
    let peer_hit = d
        .focused_peer(cx)
        .and_then(|peer| peer.read(cx).driver_search_hit());
    let remote_page = d
        .focused_peer(cx)
        .and_then(|peer| peer.read(cx).driver_archived_page());
    let mut state = json!({
        "visible":w.is_visible(),"active_window":w.is_window_active(),"scale":w.scale_factor(),"dark":super::Palette::current(cx).dark,
        "reduce_motion":crate::theme::motion_reduced_from_settings(&d.model.read(cx).settings,cx.reduce_motion()),
        "renders":d.render_count, "sidebar_list_renders":d.sidebar.read(cx).session_rows.read(cx).renders,
        "reading_resources":d.usage_watch.reading_resources,
        "resource_sample":d.model.read(cx).resources.as_ref().filter(|_| !d.usage_watch.awaiting_sample).map(|s| json!({
            "generation":s.generation,"sequence":s.sequence,"rows":s.rows.len(),
            "cpu":s.total.as_ref().is_some_and(|total| total.cpu_percent.is_some())
        })),
        "text_sizes":[super::Palette::current(cx).ui_size as u8, super::Palette::current(cx).chat_size as u8, super::Palette::current(cx).code_size as u8],
        "scene":d.scene.read(cx).measurements(), "activity":d.sidebar.read(cx).activity,
        "sidebar_rows":d.sidebar.read(cx).sidebar_rows.len(),"pages":d.pages.read(cx).evidence(),
        "page_starts":d.pages.read(cx).driver_starts,
        "panel_covers_editor":d.panel_covers_editor(w, cx),
        "focus_rendered":w.focused(cx).is_some_and(|focus| focus.is_rendered(w)),
        "reply_expand_focused":w.context_stack().iter().any(|c| c.contains("DriverExpandReply")),
        "target_blocked":d.submissions.read(cx).configuration.blocked(tab.and_then(|tab|tab.session.as_deref())).is_some(),
        "project_selected":d.model.read(cx).snapshot.draft.as_ref().is_some_and(|draft|draft.project_id.is_some()),
        "projects":d.model.read(cx).snapshot.projects.len(),
        "model_ready":d.tab(d.state(cx).active, cx).and_then(|t| t.selection(cx)).is_some() && d.check(d.state(cx).active, cx).is_some_and(|c|c.availability.is_some()),
        "draft_provider":d.model.read(cx).snapshot.draft.as_ref().map(|draft|draft.provider_instance.as_str()),
        "session_provider":d.summary(d.state(cx).active, cx).map(|session|session.provider_instance.as_str()),
        "primary_signed_out":d.model.read(cx).check("default").is_some_and(|c|!c.checking && c.failure==Some(bytebite_code_contracts::ProviderCheckFailure::SignedOut)),
        "second_ready":d.model.read(cx).check("second").is_some_and(|c|!c.checking && c.error.is_none() && c.availability.is_some()),
        "width":f32::from(viewport.width).round() as u32,
        "height":f32::from(viewport.height).round() as u32,
        "online":d.submissions.read(cx).online,"onboarding":d.state(cx).onboarding(),"settings":d.state(cx).settings,
        "setup_step":d.state(cx).onboarding().then(||d.preferences.read(cx).onboarding_step()),
        "setup_focused":d.state(cx).onboarding() && d.preferences.read(cx).setup_heading_focused(w),
        "storage_blocked":d.model.read(cx).storage_unavailable(),
        "removing_provider":d.preferences.read(cx).removing_provider(),
        "reviewed_sessions":d.preferences.read(cx).reviewed_session_count(),
        "default_removed":d.model.read(cx).snapshot.removed_providers.iter().any(|p|p.provider_instance=="default"),
        "setup_dark":d.model.read(cx).setting(bytebite_code_contracts::APPEARANCE_SETTING_KEY).and_then(|v|v.get("mode")).and_then(Value::as_str)==Some("dark"),
        "cursor_editor":d.model.read(cx).setting("editor").and_then(Value::as_str)==Some("cursor"),
        "settings_page":d.state(cx).settings.then(||d.preferences.read(cx).active_page().label()),
        "menu":d.state(cx).popover.as_ref().map(|menu|match menu{
            super::Popover::Model(_)=>"model",super::Popover::Permissions(_)=>"permissions",
            super::Popover::Workspace(_)=>"workspace",super::Popover::Session(_)=>"session",
            super::Popover::Project(_)=>"project",
            super::Popover::Usage=>"usage",super::Popover::Resources=>"resources",
            super::Popover::PeerSession(_)|super::Popover::ReaderSession(..)=>"peer_session",
            super::Popover::Updates=>"updates",super::Popover::Activity=>"activity",super::Popover::ArchiveIds(..)=>"archive_ids",
            super::Popover::Shortcuts=>"shortcuts",super::Popover::Awake=>"awake",
            super::Popover::Checkout=>"checkout",super::Popover::Environment=>"environment",
        }),
    });
    if let Some(values) = state.as_object_mut() {
        #[cfg(target_os = "macos")]
        {
            let (asked, long, longest) =
                gpui_platform_apple::metal_renderer::drawable_waits::totals();
            // A frame must never hold the main thread for a free drawable.
            let waits =
                json!({"asked":asked,"over_2_ms":long,"longest_ms":longest.as_secs_f64() * 1e3});
            values.insert("drawable_waits".into(), waits);
            let (kept, drawables) = gpui_platform_apple::metal_renderer::frame_targets::totals();
            let delays = gpui_platform_apple::metal_renderer::kept_frame_delays::totals();
            // Kept frames appear once the main thread is free after drawing.
            let frames = json!({
                "kept":kept,"drawables":drawables,
                "delayed":delays.frames,"delayed_over_16_ms":delays.over_16_ms,
                "median_delay_ms":delays.median.as_secs_f64() * 1e3,
                "longest_delay_ms":delays.longest.as_secs_f64() * 1e3,
            });
            values.insert("window_frames".into(), frames);
        }
        values.extend([
            ("accessibility_active".into(), json!(w.is_a11y_active())),
            ("transcript_renders".into(), json!(d.transcript_renders.get())),
            ("composer_renders".into(), json!(d.composer_renders.get())),
            ("receipts".into(),json!(d.receipt_log.iter().map(|(purpose,accepted)|format!("{purpose:?} {accepted}")).collect::<Vec<_>>())),
            ("sidebar_folds".into(), {
                let mut folds: Vec<_> = d.sidebar.read(cx).collapsed.iter().collect();
                folds.sort();
                json!(folds)
            }),
            ("side_background".into(),json!(side.is_some_and(|tab|tab.session.as_ref().is_some_and(|id|d.model.read(cx).snapshot.background_task_sessions.iter().flatten().any(|s|s==id))))),
            ("ordinary_full".into(), json!(d.submissions.read(cx).driver().ordinary_full())),
            ("settings_archive".into(), d.preferences.read(cx).archive_evidence(w, cx)),
            ("output_retention".into(), d.preferences.read(cx).output_retention()),
            ("settings_log".into(), d.preferences.read(cx).log_evidence(w)),
            ("unattended".into(), d.preferences.read(cx).unattended_evidence()),
            ("settings_access".into(), d.preferences.read(cx).access_evidence()),
            ("tab_actions_focused".into(), json!(w.context_stack().iter().any(|c| c.contains("DriverTabMenu")))),
            ("close_focused".into(), json!(w.context_stack().iter().any(|c| c.contains("DriverCurrentClose")))),
            ("sidebar_toggle_focused".into(), json!(w.context_stack().iter().any(|c| c.contains("DriverSidebarToggle")))),
            ("rename_focused".into(), json!(w.context_stack().iter().any(|c| c.contains("DriverRename")))),
            ("pin_focused".into(), json!(w.context_stack().iter().any(|c| c.contains("DriverPin")))),
            ("delete_focused".into(), json!(w.context_stack().iter().any(|c| c.contains("DriverDelete")))),
            ("session_pinned".into(), json!(session.map(|s| s.pinned))),
            ("session_editing".into(), json!(d.sidebar.read(cx).editing_session())),
            ("archive_refused".into(), json!(d.sidebar.read(cx).archive_refused())),
            (
                "selected_suggestion".into(),
                json!(d.suggestions.read(cx).driver_selected_suggestion()),
            ),
            (
                "suggestions".into(),
                json!(d.suggestions.read(cx).is_open()),
            ),
            ("question".into(), json!(d.active_tab(cx).and_then(|t| t.driver_question(w, cx)))),
            (
                "live_reply_bytes".into(),
                json!(
                    replies
                        .into_iter()
                        .flatten()
                        .find(|item| item.kind == ItemKind::AssistantMessage
                            && !item.completed
                            && !item.text.complete)
                        .map(|item| &item.text.byte_length)
                ),
            ),
            (
                "copy_sha256".into(),
                json!(cx.global::<crate::clipboard::CopyDigest>().0),
            ),
            (
                "saved_diff".into(),
                json!(
                    replies
                        .into_iter()
                        .flatten()
                        .find(|item| item.kind == ItemKind::FileChange)
                        .and_then(|item| history?.changes(&item.id)?.entries.first())
                        .map(|file| (&file.diff.byte_length, file.diff.complete))
                ),
            ),
            (
                "command_bytes".into(),
                json!(
                    replies
                        .into_iter()
                        .flatten()
                        .find(|item| item.kind == ItemKind::CommandExecution)
                        .and_then(|item| item.work.as_ref())
                        .map(|work| &work.output.byte_length)
                ),
            ),
            (
                "final_reply_bytes".into(),
                json!(
                    history
                        .zip(turn)
                        .and_then(|(h, t)| h.turns.iter().find(|row| row.id == t.id))
                        .and_then(|row| row.final_assistant_message.as_ref())
                        .filter(|item| item.kind == ItemKind::AssistantMessage && item.completed)
                        .map(|item| &item.text.byte_length)
                ),
            ),
            ("session_id".into(), json!(turn.map(|t| &t.session_id))),
            ("archive_pending".into(), json!(undo.driver_pending())),
            ("archive_undo".into(), json!(offer.is_some())),
            ("peer_undo".into(),json!(offer.is_some_and(|(_,_,peer)|peer))),
            ("archive_undo_id".into(), json!(offer.map(|(session, _,_)| session))),
            ("archive_open".into(), json!(d.archive.read(cx).tray().is_some())),
            ("archive_heading_focused".into(), json!(d.sidebar.read(cx).archive_heading.is_focused(w))),
            ("tray_restoring".into(), json!(d.archive.read(cx).tray().is_some_and(|page| page.rows.iter().any(|row| d.archive.read(cx).restoring(&row.details.session_id))))),
            ("peer_active_id".into(),json!(active_peer.as_ref().map(|(_,id)|*id))),
            ("both_hosts".into(), json!([desktop_pair::HOST, desktop_pair::OTHER]
                .iter().all(|label| d.sidebar.read(cx).driver_activity_archive(Some(label), cx).is_some()))),
            ("peer_active".into(),json!(active_peer.is_some())),
            ("peer_view".into(), json!(d.state(cx).on_remote_tab())),
            ("selecting".into(), json!(d.navigation.selecting())),
            ("palette_retry".into(), json!(d.search.as_ref().is_some_and(|s| s.read(cx).driver_palette_retry()))),
            ("palette_messages".into(), json!(d.search.as_ref().and_then(|s| s.read(cx).driver_palette_messages()))),
            ("only_session_unread".into(), json!(match d.model.read(cx).snapshot.sessions.as_slice() {
                [row] => Some(row.unread), _ => None
            })),
            ("host_a_project_unread".into(), json!(d.sidebar.read(cx).driver_project_heading(desktop_pair::HOST).map(|(_, unread)| unread))),
            ("peer_edit_starting".into(), json!(peer_edit.as_ref().map(|c| c.project_template.is_some()))),
            ("peer_source_unread".into(), json!(peer_edit.as_ref().map(|c| c.source_unread))),
            ("peer_template_sha256".into(), json!(peer_edit.as_ref().and_then(|c| c.project_template.as_deref()))),
            ("peer_edit_session".into(), json!(peer_edit.as_ref().map(|c| c.session))),
            ("peer_edit_files".into(), json!(peer_edit.as_ref().map(|c| c.files.len()))),
            ("peer_edit_focused".into(), json!(peer_edit.as_ref().is_some_and(|c| c.focus.is_focused(w)))),
            ("peer_edit_sha256".into(), json!(peer_edit.as_ref().map(|c| {
                use sha2::{Digest, Sha256};
                format!("{:x}", Sha256::digest(c.text.as_bytes()))
            }))),
            ("peer_hit_session".into(), json!(peer_hit.map(|(session, _)| session))),
            ("peer_hit_sha256".into(), json!(peer_hit.map(|(_, text)| {
                use sha2::{Digest, Sha256};
                format!("{:x}", Sha256::digest(text.as_bytes()))
            }))),
            ("peer_archive".into(), json!(peer_group.as_ref().map(|(name,rows,manage,_)|json!({"label":name,"rows":rows,"manage":manage})))),
            ("peer_archived_id".into(), json!(peer_group.as_ref().and_then(|(_,_,_,row)|match row.as_ref()? {
                super::sidebar::ArchiveTarget::Peer(row) => Some(&row.session),
                _ => None
            }))),
            ("local_attachment_copies".into(), json!(d.focused_peer(cx).and_then(|p| p.read(cx).driver_local_files()))),
            ("peer_archive_turns".into(), json!(remote_page.map(|(_,turns)| turns))),
            ("peer_archive_open_id".into(), json!(remote_page.map(|(id,_)| id))),
            ("only_session".into(),json!(match d.model.read(cx).snapshot.sessions.as_slice() { [row] => Some(&row.id), _ => None })),
            ("archived_rows".into(), json!(d.archive.read(cx).tray().filter(|page| !page.loading).map(|page| page.rows.len()))),
            ("archived_id".into(), json!(d.archive.read(cx).tray().and_then(|page| page.rows.first()).map(|row| &row.details.session_id))),
            ("session_read".into(), json!(session.map(|s| !s.unread))),
            ("idle_only".into(), json!(d.sidebar.read(cx).sidebar_state.driver_idle_only())),
            ("activity_kept".into(), json!(session.is_some_and(|s| d.sidebar.read(cx).sidebar_state.driver_kept(&s.id)))),
            (
                "activity_current".into(),
                json!(d.sidebar.read(cx).activity && session.is_some_and(|s| d.sidebar.read(cx).sidebar_rows.iter().any(|row| {
                    matches!(row, super::sidebar::Row::Session { source: 0, session, .. } if session == &s.id)
                }))),
            ),
            (
                "last_activity_ms".into(),
                json!(session.map(|s| s.last_activity_at_ms)),
            ),
            (
                "archive_tab".into(),
                json!(tab.is_some_and(|t| t.archive.is_some())),
            ),
            (
                "archive_history".into(),
                json!(history.is_some_and(|h| h.control.summary.archive.is_some())),
            ),
            (
                "stop_pending".into(),
                json!(
                    tab.and_then(|t| t.active_turn())
                        .is_some_and(|t| d.submissions.read(cx).stops.stopping_turn_id(&t.session_id, t).is_some())
                ),
            ),
            (
                "sending".into(),
                json!(tab.is_some_and(|t| t.sending.is_some())),
            ),
            ("can_go_back".into(), json!(d.can_go_back(cx))),
            (
                "can_go_forward".into(),
                json!(d.navigation_target(false, cx).is_some()),
            ),
            (
                "queued".into(),
                json!(d.summary(d.state(cx).active, cx).map(|s| s.queue.entries.len())),
            ),
            (
                "queue_editor".into(),
                json!(d.active_tab(cx).is_some_and(|t| t.queue_edit_focused(w, cx))),
            ),
            ("editing_queue".into(), json!(d.tab(d.state(cx).active, cx).is_some_and(|t| t.editing_queue()))),
            ("stop_armed".into(), json!(d.escape.is_some())),
            (
                "queued_id".into(),
                json!(d.summary(d.state(cx).active, cx).and_then(|s| s.queue.entries.first()).map(|m| &m.id)),
            ),
            (
                "queued_bytes".into(),
                json!(
                    d.summary(d.state(cx).active, cx)
                        .and_then(|s| s.queue.entries.first())
                        .map(|m| m.text.len())
                ),
            ),
            (
                "queue_waiting".into(),
                json!(Control::RemoveQueued.enabled(d, cx)),
            ),
            (
                "runtime_present".into(),
                json!(history.map(|h| h.control.runtime_present)),
            ),
            (
                "draft_files".into(),
                json!(tab.map(|t| t.draft.attachment_ids.len())),
            ),
            (
                "waiting_for_files".into(),
                json!(tab.is_some_and(|t| t.intake.waiting())),
            ),
            (
                "preparing_files".into(),
                json!(tab.is_some_and(|t| t.intake.busy())),
            ),
            (
                "recalling".into(),
                json!(tab.is_some_and(|t| t.recalling())),
            ),
            (
                "retry_preparing".into(),
                json!(tab.is_some_and(|t| t.retry_preparing())),
            ),
            ("import".into(), json!(d.import_state())),
            (
                "permission".into(),
                json!(d.tab(d.state(cx).active, cx).and_then(|t| t.work_modes(cx)).map(|m| m.runtime_mode)),
            ),
            ("read_only".into(), json!(d.tab(d.state(cx).active, cx).is_none_or(|t| t.composer_read_only(cx)))),
            ("file_drag".into(), json!(d.file_drag_over(d.state(cx).active))),
            ("details".into(), json!(d.driver_details(cx).is_some())),
            ("details_files".into(), json!(d.driver_details(cx).and_then(|v| v.driver_files(cx)))),
            (
                "workspace_ready".into(),
                json!(
                    d.checkout
                        .as_ref()
                        .is_some_and(|v| v.read(cx).workspace_ready())
                ),
            ),
            (
                "workspace_list".into(),
                json!(
                    d.checkout
                        .as_ref()
                        .and_then(|v| v.read(cx).workspace_list())
                ),
            ),
            ("branch_search".into(), json!(branch_search(d, w, cx))),
            (
                "pending_branch".into(),
                json!(tab.and_then(|t| t.pending_branch.as_ref()).map(|r| (
                    &r.branch,
                    r.create,
                    r.confirmed
                ))),
            ),
            (
                "worktree_base".into(),
                json!(
                    d.model.read(cx)
                        .snapshot
                        .draft
                        .as_ref()
                        .and_then(|v| match &v.workspace_choice {
                            Some(bytebite_code_contracts::WorkspaceChoice::NewWorktree {
                                base,
                            }) => Some(base),
                            _ => None,
                        })
                ),
            ),
            ("export".into(), json!(d.driver_details(cx).and_then(|v| v.export_state(cx)))),
            ("attachment_content".into(), json!(d.attachment_content(cx))),
            ("reply_thumbnail".into(), json!(tab.is_some_and(|t| t.media.read(cx).driver_thumbnail.get().is_some()))),
            ("thumbnail_focus".into(), json!(w.context_stack().iter().any(|c| c.contains("DriverReplyImage")))),
            ("gallery".into(), json!(d.visible_gallery(cx).is_some())),
            ("gallery_position".into(), json!(tab.map(|t| t.media.read(cx).driver_gallery_position()))),
            ("gallery_focus".into(), json!(d.visible_gallery(cx).is_some_and(|m| m.read(cx).driver_gallery_focused(w, cx)))),
        ]);
    }
    d.inspector.read(cx).driver_panel_strip(w, &mut state);
    let panel = d.inspector.read(cx).driver_state(cx);
    if let Value::Object(base) = &mut state {
        if let Value::Object(editor) = d.driver_editor_state(cx) {
            base.extend(editor);
        }
        let summary = d.driver_details(cx).and_then(|v| v.changes(cx));
        base.extend([
            ("panel_kind".into(), panel["kind"].clone()),
            ("panel_loaded".into(), panel["loaded"].clone()),
            ("panel_changes".into(), panel["changes"].clone()),
            ("panel_diffs".into(), panel["diffs"].clone()),
            (
                "detail_changes".into(),
                json!(summary.as_ref().map(|s| &s.label)),
            ),
            ("detail_lines".into(), json!(summary.and_then(|s| s.lines))),
            ("panel_review".into(), panel["review"].clone()),
            ("panel_error".into(), panel["error"].clone()),
            ("child_detail".into(), panel["child"].clone()),
            ("child_report".into(), panel["child"]["report"].clone()),
            ("child_followup".into(), panel["child"]["followup"].clone()),
            ("child_links".into(), panel["child_links"].clone()),
            ("tree_name".into(), panel["tree_name"].clone()),
            ("file_match".into(), panel["file_match"].clone()),
            ("file_open".into(), panel["file_open"].clone()),
            ("document_percent".into(), panel["document_percent"].clone()),
            (
                "document_edit".into(),
                json!(d.inspector.read(cx).driver_document_edit(w, cx)),
            ),
            (
                "visible_document".into(),
                json!(d.inspector.read(cx).driver_document(cx)),
            ),
            ("table_sample".into(), panel["table_sample"].clone()),
            ("file_first_line".into(), panel["file_first_line"].clone()),
            ("file_wrap".into(), panel["file_wrap"].clone()),
            ("preview_id".into(), json!(d.inspector.read(cx).html_id())),
            (
                "video_ready".into(),
                json!(d.inspector.read(cx).video_ready()),
            ),
            (
                "window_size".into(),
                json!(w.window_bounds().get_bounds().size),
            ),
            (
                "file_expanded".into(),
                json!(d.inspector.read(cx).expanded_file()),
            ),
            (
                "file_viewer".into(),
                json!(d.file_viewer.driver_state(cx).map(|shown| json!({
                    "file":shown["file_open"],"loaded":shown["loaded"],"table":shown["table_sample"]
                }))),
            ),
            ("panel_tab_focused".into(), json!(panel_tab_focused(w))),
            ("panel".into(), panel),
            (
                "pairing_sample".into(),
                json!(d.preferences.read(cx).driver_pairing_sample()),
            ),
        ]);
    }
    let details = json!({
        "side_editor":d.driver_side_editor(w,cx),
        "side_draft_loaded": side.is_some_and(|t| t.editor.loaded()),
        "side_draft_bytes": side.map(|t| t.draft.text.len()),
        "side_input_bytes": side.map(|t| t.input.read(cx).value().len()),
        "side_history":side.is_some_and(|t|t.history.is_some()),
        "side_status":side.and_then(|t|t.control()?.latest_turn.as_ref().map(|turn|turn.status)),
        "details_ready":d.driver_details(cx).is_some_and(|v| v.ready(cx)), "attachment_open":d.attachment_open(cx),
        "side_confirm":d.side_confirming(cx), "side_undo":d.side_undo_available(cx),
        "composing":composing,
        "search_match":d.search.as_ref().is_some_and(|s|s.read(cx).driver_match()),
        "search_field":d.search.as_ref().is_some_and(|s|s.read(cx).focused(w,cx)),
        "panel_saved": !d.panel_store.unsaved() && tab.and_then(|t| t.session.as_deref())
            .is_some_and(|id| d.model.read(cx).setting(crate::inspector::PANEL_SETTING)
                .is_some_and(|panels| panels.get(id).is_some())),
        "inspector":d.show_inspector,"side_chat":d.side_shown(d.state(cx).active, cx),
        "side_loaded":side.is_some(),"side_focus":d.side_focused(w,cx),"extensions":d.state(cx).library,
        "extension_page":d.state(cx).library.then(|| d.extensions.read(cx).driver_page()),
        "search":d.search.is_some(),"sidebar":d.state(cx).sidebar,"editor":editor_focused(d,w,cx),
        "sessions":d.model.read(cx).snapshot.sessions.len(),"tabs":d.tabs.len(),"panes":d.state(cx).layout.panes.len(),
        "active":d.state(cx).active,"session":tab.is_some_and(|t| t.session.is_some()),
        "draft_bytes":tab.map(|t| t.draft.text.len()),
        "saved_review_bytes":d.driver_saved_review_bytes(w, cx),
        "draft_skills":tab.map(|t| t.draft.skills.len()),
        "history_opening":tab.is_some_and(|t| t.opening.is_some()),
        "history":history.is_some(),"turns":history.map(|h| h.turns.len()),
        "turn_id":turn.map(|t| &t.id),
        "status":turn.map(|t| t.status),"reply_bytes":text_bytes,"reply":text_bytes > 0,
        "closing":d.closing(),
        "notice":d.notices.read(cx).text,

        "fault":d.notices.read(cx).text.is_some() || tab.is_some_and(|t| t.fault.is_some()),
    });
    if let (Value::Object(base), Value::Object(rest)) = (&mut state, details) {
        base.extend(rest);
    }
    state["delivery_deferred"] = json!(tab.is_some_and(|t| t.deferred_delivery.is_some()));
    if let Some(exchanges) = history.and_then(files::sample_exchanges) {
        state["sample_exchanges"] = json!(exchanges.len());
        state["sample_ids"] = json!(exchanges);
        state["sample_command_sha256"] = json!(
            d.driver_details(cx)
                .and_then(|v| v.export_command_digest(cx))
        );
    }
    if let Some(token) = d.active_tab(cx).and_then(|t| t.driver_question_retry(cx)) {
        state["question_retry"] = json!(true);
        state["question_retry_token"] = json!(token);
    }
    if let Some(parent) = session.filter(|s| {
        s.archive.is_none() && s.delegated_by.is_none() && s.running_delegated_tasks == Some(2)
    }) {
        let children: Vec<_> = d
            .model
            .read(cx)
            .snapshot
            .sessions
            .iter()
            .filter_map(|child| {
                let link = child.delegated_by.as_ref()?;
                (link.parent_session_id == parent.id
                    && child.archive.is_none()
                    && child.latest_turn_status == super::TurnStatus::Working)
                    .then_some((&child.id, &link.task_id))
            })
            .collect();
        state["working_children"] = json!(children.len());
        state["delegate_ids"] = json!(children);
        state["archive_wait"] = json!(parent.archive_wait);
        state["waiting_for_children"] = json!(parent.archive_wait.as_ref().is_some_and(|wait| {
            wait.state == bytebite_code_contracts::ArchiveWaitState::Waiting
                && wait.turn_id.as_deref() == turn.map(|t| t.id.as_str())
        }));
    }
    if state["working_children"] == 2
        && env::var("BYTEBITE_CODE_CODEX_SCENARIO").as_deref() == Ok("delegate-approvals")
        && let Some(cards) = d.active_tab(cx).and_then(|t| t.driver_child_approvals(cx))
    {
        state["open_child_approvals"] = json!(cards.len());
        state["child_approvals"] = Value::Array(
            cards
                .iter()
                .map(|card| {
                    json!({
                        "session": card.owner, "origin": card.origin, "turn": card.request.turn_id,
                        "request": card.request.id, "command": card.request.subject
                    })
                })
                .collect(),
        );
    }
    // Scripted Claude echoes updatedInput.answers as the completed tool output.
    // Record only the comparison, never arbitrary tool text.
    if env::var("BYTEBITE_CODE_CLAUDE_SCENARIO").as_deref() == Ok("question")
        && let Some(turn) = turn
    {
        let expected = json!({"Choose a format":"Brief","Which sections?":["Header","Findings"]});
        let mut outputs = replies
            .into_iter()
            .flatten()
            .filter(|item| {
                item.session_id == turn.session_id
                    && item.turn_id == turn.id
                    && item.completed
                    && item.child_item_id.is_none()
                    && item.kind == ItemKind::Tool
            })
            .filter_map(|item| item.work.as_ref().map(|work| &work.output));
        state["multi_answer_exact"] = json!(
            outputs.next().is_some_and(|output| output.complete
                && output.preview.len() <= 256
                && serde_json::from_str::<Value>(&output.preview).ok().as_ref() == Some(&expected))
                && outputs.next().is_none()
        );
    }
    state["approval"] = Value::Null;
    if let Some((_, request)) = d.active_tab(cx).and_then(|t| t.driver_approval(cx)) {
        state["approval_id"] = json!(request.id);
        state["approval"] = json!(if bytebite_code_native::answers::actionable(request) {
            "open"
        } else if request.response_submitted && !request.uncertain {
            request
                .options
                .iter()
                .find(|option| Some(&option.id) == request.selected_option.as_ref())
                .map_or("unknown", |option| option.label.as_str())
        } else {
            "sending"
        });
    }
    if let Some((history, turn)) = history.zip(turn)
        && let Some(rows) = history.requests.get(&turn.id)
        && let [row] = rows.as_slice()
        && row.turn_id == turn.id
        && !row.is_question
        && row.has_selected_option
        && row.response_submitted
        && !row.uncertain
        && row.status == bytebite_code_contracts::RequestStatus::Resolved
        && let Some(label) = row
            .selected_option_label
            .as_ref()
            .filter(|label| label.complete)
    {
        state["saved_approval"] = json!(label.preview);
        state["saved_approval_id"] = json!(row.id);
    }
    if let Some([one, two]) = task_pair(d, cx) {
        use bytebite_code_contracts::{BackgroundTaskEnd, BackgroundTaskState};
        state["task_ids"] = json!([one.id, two.id]);
        state["task_items"] = json!([one.item_id, two.item_id]);
        state["task_turns"] = json!([one.turn_id, two.turn_id]);
        state["both_running"] = json!(
            matches!(one.state, BackgroundTaskState::Running)
                && matches!(two.state, BackgroundTaskState::Running)
        );
        state["first_stop_unconfirmed"] = json!(
            matches!(one.state, BackgroundTaskState::Stopping { timed_out: true })
                && matches!(two.state, BackgroundTaskState::Running)
        );
        state["only_second_running"] = json!(
            matches!(
                one.state,
                BackgroundTaskState::Ended {
                    reason: BackgroundTaskEnd::Stopped,
                    ..
                }
            ) && matches!(two.state, BackgroundTaskState::Running)
        );
    }
    if d.attachment_open(cx) {
        d.driver_saved_image(cx, &mut state);
        let stack = w.context_stack();
        let focused = [
            ("DriverAttachmentClose", "close"),
            ("DriverAttachmentCopy", "copy"),
            ("DriverAttachmentRetry", "retry"),
        ]
        .into_iter()
        .find_map(|(context, name)| stack.iter().any(|c| c.contains(context)).then_some(name));
        state["attachment_focus"] = json!(focused);
    }
    if let Some(id) = d.driver_focused_task(w, cx) {
        state["task_focused"] = json!(true);
        state["focused_task_id"] = json!(id);
    }
    if d.state(cx).sidebar && sibling_rows(d, cx).is_some() {
        state["sibling_rows"] = json!(true);
    }
    // Local editor bookkeeping omits remote tabs. Read the actual strip and
    // current pane keys, including parked tabs without a mounted reader.
    let remote_tabs = d.remote_tab_count();
    if remote_tabs == 0
        && d.state(cx).sidebar
        && !d.sidebar.read(cx).activity
        && d.tabs.len() == 1
        && d.model.read(cx).snapshot.sessions.len() == 1
    {
        use super::sidebar::Row;
        if matches!(d.state(cx).layout.panes.as_slice(),
            [p] if p.current == d.state(cx).active && p.tabs.as_slice() == [d.state(cx).active])
            && d.sidebar
                .read(cx)
                .sidebar_rows
                .iter()
                .any(|row| matches!(row, Row::Session { source: 0, .. }))
            && !d.sidebar.read(cx).sidebar_rows.iter().any(|row| {
                matches!(
                    row,
                    Row::Computer { .. }
                        | Row::Heading { source: 1.., .. }
                        | Row::Session { source: 1.., .. }
                )
            })
        {
            state["local_only"] = json!(true);
            state["focused_key"] = json!(d.state(cx).focused_tab().to_string());
        }
    }
    if remote_tabs > 0 {
        let panes = d.state(cx).layout.panes.iter().map(|pane| pane.current);
        state["remote_tabs"] = json!(remote_tabs);
        state["focused_key"] = json!(d.state(cx).focused_tab().to_string());
        state["strip_keys"] = json!(
            d.state(cx)
                .layout
                .keys()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        );
        state["visible_readers"] = json!(
            panes
                .clone()
                .filter(|&key| d.reader_for(key).is_some())
                .count()
        );
        if remote_tabs == 2
            && let Some(ids) = sibling_editors(d, cx)
        {
            state["sibling_ready"] = json!(true);
            state["sibling_sessions"] = json!(ids);
        }
        state["pane_keys"] = json!(panes.map(|key| key.to_string()).collect::<Vec<_>>());
    }
    if let Some(t) = side {
        state["side_session_id"] = json!(&t.session);
        state["side_turn_id"] = json!(
            t.control()
                .and_then(|c| c.latest_turn.as_ref())
                .map(|turn| &turn.id)
        );
        state["side_queued"] = json!(
            d.side_of(d.state(cx).active, cx)
                .and_then(|key| d.summary(key, cx))
                .map(|s| s.queue.entries.len())
        );
        state["side_sending"] = json!(t.sending.is_some());
        state["side_uncertain"] = json!(t.uncertain);
    }
    if let Some(h) = history
        && let Some(fork) = &h.control.summary.fork
    {
        state["fork_source"] = json!([fork.source_id, fork.turn_id]);
        state["fork_bound"] = json!(h.control.summary.provider_conversation_reference.is_some());
    }
    state["other_session_focused"] = json!(
        w.context_stack()
            .iter()
            .any(|c| c.contains("DriverOtherSession"))
    );
    state["session_preview"] = match d.sidebar.read(cx).sidebar_state.driver_preview() {
        None => Value::Null,
        Some(card) => match card.painted_excerpt() {
            None => json!("pending"),
            Some((prompt, reply)) => {
                use sha2::{Digest, Sha256};
                json!(format!(
                    "{:x}",
                    Sha256::new()
                        .chain_update(prompt)
                        .chain_update([0u8])
                        .chain_update(reply)
                        .finalize()
                ))
            }
        },
    };
    state["delivery_uncertain"] = json!(tab.is_some_and(|t| t.uncertain));
    state["checking_delivery"] = json!(tab.is_some_and(|t| t.checking_delivery));
    state["delivery_token"] = json!(tab.and_then(|t| t.sending.as_deref()));
    state["distinct_modes"] = json!(tab.is_some_and(|_| {
        let (primary, modified) = d.tabs[&d.state(cx).active].read(cx).follow_up_modes(cx);
        primary != modified
    }));
    visible::inspect(d, w, cx, &mut state);
    let shown = d.sidebar.read(cx).sidebar_state.grouping(d.model.read(cx));
    let saved = crate::activity::sidebar_grouping(&d.model.read(cx).settings);
    state["activity_groups"] = json!([shown.attention, shown.last_activity]);
    state["dragging"] = json!(cx.has_active_drag());
    state["sidebar_peek"] =
        json!(d.state(cx).peeking() && d.sidebar.read(cx).sidebar_state.peek_visible.get());
    state["saved_activity"] = json!(super::sidebar::activity_view(d.model.read(cx)));
    state["saved_groups"] = json!([saved.attention, saved.last_activity]);
    state["activity_worktree"] = json!(
        d.summary(d.state(cx).active, cx)
            .and_then(|session| d.sidebar.read(cx).activity_worktree(&session.workspace))
    );
    state
}

#[derive(Serialize)]
pub(super) struct QuestionState {
    #[serde(skip)]
    pub focused_card: Option<String>,
    pub step: usize,
    pub count: usize,
    pub locked: bool,
    pub choices: Vec<usize>,
    pub bytes: usize,
    pub editing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ApprovalControl {
    ChildOnce,
    ChildDeny,
    Details,
    Once,
    Deny,
    Clock,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum QuestionControl {
    Step(usize),
    Choice(usize),
    Field,
    Advance,
    Retry,
}

pub(super) fn question_target(key: TabId, control: QuestionControl) -> impl IntoElement {
    control_target(key, Control::Question(control))
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum OutputControl {
    Run,
    Call,
    Next,
    Receipt,
    ReceiptNext,
    Message,
    MessageNext,
    MessageRetry,
    PageRetry,
    MessageLess,
    ReplyCopy,
    DiagramExpand,
    TableExpand,
    TableSort,
    TableReset,
    TableCsv,
    TableMarkdown,
    InlineMarkdown,
    Activity,
    Diff,
    DiffNext,
    DiffCopy,
    DiffLess,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum AccessControl {
    Retry,
    Manage,
    Toggle,
    Revoke,
    Confirm,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ChildControl {
    Agents,
    Group,
    Timeline,
    Expand,
    Select,
    Back,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ArchiveControl {
    Archive,
    AfterTasks,
    StopTasks,
    CancelWait,
    Open,
    SettingsRestore,
    Activity,
    Command,
    Restore,
    Composer,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum SidebarControl {
    Activity,
    Settings,
    Attention,
    LastActivity,
    Status,
    Hover,
    HoverCurrent,
    HoverOther,
    HoverActivity,
    QuickArchive,
    SourceMenu,
    MarkSourceUnread,
    NewInHostA,
    HostAIds,
    HostBMenu,
    CopyPeerSession,
    OpenHostA,
    OpenHostB,
    OpenSiblingA,
    OpenSiblingB,
    QuickPeerArchive,
    SessionMenu,
    Undo,
    Archived,
    ReadArchived,
    ReadPeerArchive,
    PeerArchiveIds,
    CopyArchiveSession,
    RestorePeer,
    ThisComputer,
    LocalDrafts,
    Restore,
    Open,
}

fn archive_target(cx: &App, control: ArchiveControl) -> Option<gpui::AnyElement> {
    let target = cx.try_global::<ControlTarget>()?;
    (target.control == Control::Archive(control))
        .then(|| control_target(target.key, target.control).into_any_element())
}

pub(super) static HISTORY: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

pub(super) static INTAKE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

static FAIL_PAGE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(super) fn page_fault() -> bool {
    FAIL_PAGE.load(std::sync::atomic::Ordering::Acquire)
}

struct OutputFrame {
    retry: bool,
    command: bool,
    receipt: Option<Vec<String>>,
    key: TabId,
    window: gpui::AnyWindowHandle,
    value: Option<Value>,
}
impl Global for OutputFrame {}

// Observe the exact string sent to the visible text view on a requested frame.
pub(super) fn output_body(
    key: TabId,
    index: usize,
    count: usize,
    text: &str,
) -> impl IntoElement + use<> {
    painted_text(key, Some((index, count)), text)
}

pub(super) fn measuring_receipt(cx: &App) -> bool {
    cx.try_global::<OutputFrame>()
        .is_some_and(|frame| frame.receipt.is_some())
}

pub(super) fn painted_text(
    key: TabId,
    page: Option<(usize, usize)>,
    text: &str,
) -> impl IntoElement + use<> {
    use sha2::{Digest, Sha256};
    let sha256 = format!("{:x}", Sha256::digest(text.as_bytes()));
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            if cx.has_global::<OutputFrame>() {
                let frame = cx.global_mut::<OutputFrame>();
                if key == frame.key
                    && window.window_handle() == frame.window
                    && window.content_mask().bounds.contains(&bounds.center())
                {
                    if let Some(fields) = &mut frame.receipt {
                        fields.push(sha256.clone());
                    }
                    if let Some((index, count)) = page {
                        frame.value = Some(json!({"page":index + 1,"pages":count,"sha256":sha256}));
                    }
                }
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

pub(super) fn measuring_output(cx: &App) -> bool {
    cx.try_global::<OutputFrame>()
        .is_some_and(|frame| !frame.command)
}

pub(super) fn measuring_command(cx: &App) -> bool {
    cx.try_global::<OutputFrame>()
        .is_some_and(|frame| frame.command)
}

pub(super) fn next_output_target(cx: &App, id: &str) -> Option<(TabId, Control)> {
    let target = cx.try_global::<ControlTarget>()?;
    match target.control {
        Control::Output(OutputControl::Next) if id.starts_with("output-") => {}
        Control::Output(OutputControl::DiffNext) if id.starts_with("large-") => {}
        Control::Output(OutputControl::ReceiptNext | OutputControl::MessageNext)
            if id.starts_with("text-") => {}
        _ => return None,
    }
    Some((target.key, target.control))
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum TaskControl {
    Hover,
    Stop,
    Show,
    End,
}

// The scripted peer names its jobs. The task IDs and their display order
// are assigned at runtime. Reject missing or ambiguous origins.
fn task_pair<'a>(
    d: &Desktop,
    cx: &'a App,
) -> Option<[&'a bytebite_code_contracts::BackgroundTask; 2]> {
    let tasks = d.driver_details(cx)?.driver_tasks(cx)?;
    if tasks.len() != 2 {
        return None;
    }
    let job = |label: &str| tasks.iter().find(|t| t.label == label);
    let one = job("fixture background command job-1")?;
    let two = job("fixture background command job-2")?;
    (one.id != two.id
        && one.turn_id.as_ref()? == two.turn_id.as_ref()?
        && one.item_id.as_ref()? != two.item_id.as_ref()?)
    .then_some([one, two])
}

// Measure only the requested control in the active tab during this frame.
// This absolute canvas has no hitbox, layout contribution or visible content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Control {
    Approval(ApprovalControl),
    Question(QuestionControl),
    TaskRow(TaskControl),
    Output(OutputControl),
    Archive(ArchiveControl),
    Child(ChildControl),
    Sidebar(SidebarControl),
    Stop,
    CheckDelivery,
    CheckSide,
    ReopenSideDraft,
    SideStop,
    SideEdit,
    SideDelivery,
    SideRetry,
    EditStopped,
    EditQueued,
    QueueEditor,
    RemoveQueued,
    SteerQueued,
    EditReview,
    RemoveReview,
    Retry,
    ResumeLimit,
    DetailImage,
    ExportCommand,
    HistoryCheck,
    Workspace,
    WorkspaceNotice,
    SidePanel,
    Fork,
    Permissions,
    Model,
}

impl Control {
    // Resolve the sole local row again after painting, before dispatching
    // input. A peer with the same Session ID never has this control name.
    fn action_id(self, d: &Desktop, cx: &App) -> Option<String> {
        let control = match self {
            Self::ResumeLimit => {
                let key = d.state(cx).active;
                let session = &d.summary(key, cx)?.id;
                return Some(format!("recovery-{:?}-{session}-Resume", Some(key)));
            }
            Self::Output(OutputControl::PageRetry) => {
                return d.pages.read(cx).missing_reply_retry(d.state(cx).active);
            }
            Self::Output(OutputControl::DiagramExpand) => return Some("expand-diagram".into()),
            Self::Output(OutputControl::TableExpand) => return Some("expand-table".into()),
            Self::Output(OutputControl::TableSort) => return Some("sort-table-first".into()),
            Self::Output(OutputControl::TableReset) => return Some("reset-table".into()),
            Self::Output(OutputControl::TableCsv) => return Some("table-csv".into()),
            Self::Output(OutputControl::TableMarkdown) => return Some("table-markdown".into()),
            Self::Output(OutputControl::InlineMarkdown) => return Some("inline-markdown".into()),
            Self::Approval(action) => {
                use bytebite_code_contracts::ApprovalOptionKind::{AllowOnce, Deny};
                let (slot, request) = match action {
                    ApprovalControl::ChildOnce | ApprovalControl::ChildDeny => {
                        let cards = d
                            .active_tab(cx)
                            .and_then(|t| t.driver_child_approvals(cx))?;
                        let expected = if action == ApprovalControl::ChildOnce {
                            2
                        } else {
                            1
                        };
                        if cards.len() != expected {
                            return None;
                        }
                        let card = cards.last()?;
                        (card.slot, card.request)
                    }
                    _ => d.active_tab(cx).and_then(|t| t.driver_approval(cx))?,
                };
                let key = d.state(cx).active;
                if action == ApprovalControl::Details {
                    return Some(format!("approval-details-{key}-{slot}"));
                }
                let mut matching =
                    request
                        .options
                        .iter()
                        .enumerate()
                        .filter(|(_, option)| match action {
                            ApprovalControl::Once | ApprovalControl::ChildOnce => {
                                option.kind == Some(AllowOnce) && option.label == "Run once"
                            }
                            ApprovalControl::Deny | ApprovalControl::ChildDeny => {
                                option.kind == Some(Deny) && option.label == "Decline"
                            }
                            ApprovalControl::Clock => {
                                request.selected_option.as_ref() == Some(&option.id)
                            }
                            ApprovalControl::Details => false,
                        });
                let (index, _) = matching.next()?;
                if matching.next().is_some() {
                    return None;
                }
                let prefix = if action == ApprovalControl::Clock {
                    "approval-clock"
                } else {
                    "approval"
                };
                return Some(format!("{prefix}-{key}-{slot}-{index}"));
            }
            Self::TaskRow(TaskControl::End) => {
                let history = d.tab(d.state(cx).active, cx)?.history.as_ref()?;
                let job = history
                    .tasks
                    .headers()
                    .iter()
                    .find(|t| t.label == "fixture background command job-1")?;
                return Some(format!("task-end-{}-{}", d.state(cx).active, job.id));
            }
            Self::TaskRow(action) => {
                let [first, second] = task_pair(d, cx)?;
                let job = if action == TaskControl::Show {
                    second
                } else {
                    first
                };
                if !job.state.can_request_stop() {
                    return None;
                }
                let prefix = if action == TaskControl::Stop {
                    "details-stop"
                } else {
                    "details-task"
                };
                return Some(format!("{prefix}-{}", job.id));
            }
            Self::CheckDelivery => {
                return Some(format!("check-attachment-delivery-{}", d.state(cx).active));
            }
            Self::CheckSide => return Some(format!("check-side-{}", d.state(cx).active)),
            Self::ReopenSideDraft => {
                return Some(format!(
                    "reopen-draft-{}",
                    d.side_of(d.state(cx).active, cx)?
                ));
            }
            Self::SideStop => {
                return Some(format!("side-stop-{}", d.side_of(d.state(cx).active, cx)?));
            }
            Self::SideDelivery => {
                return Some(format!("side-retry-{}", d.side_of(d.state(cx).active, cx)?));
            }
            Self::SideEdit => {
                return Some(format!(
                    "edit-stopped-{}",
                    d.side_of(d.state(cx).active, cx)?
                ));
            }
            Self::SideRetry => {
                let key = d.side_of(d.state(cx).active, cx)?;
                let turn = d.tab(key, cx)?.control()?.latest_turn.as_ref()?;
                return Some(format!("retry-turn-{key}-{}", turn.id));
            }
            Self::EditReview | Self::RemoveReview => {
                let [super::edits::ReviewComment::Diff { .. }] =
                    d.tab(d.state(cx).active, cx)?.draft.comments.as_slice()
                else {
                    return None;
                };
                let action = if self == Self::EditReview {
                    "edit"
                } else {
                    "remove"
                };
                return Some(format!("{action}-review-{}-0", d.state(cx).active));
            }
            Self::EditStopped => return Some(format!("edit-stopped-{}", d.state(cx).active)),
            Self::Model => return Some(format!("model-{}", d.state(cx).active)),
            Self::SidePanel => {
                return Some(format!(
                    "side-panel-{}",
                    d.state(cx).layout.pane(d.state(cx).active)?.slot
                ));
            }
            Self::DetailImage => {
                let item = d
                    .tab(d.state(cx).active, cx)?
                    .control()?
                    .latest_turn
                    .as_ref()?
                    .user_message
                    .as_ref()?;
                let file = item
                    .attachments
                    .as_ref()?
                    .iter()
                    .find(|file| file.name == "Chart.png")?;
                return Some(format!("details-file-{}", file.id));
            }
            Self::Fork => return Some("session-fork".into()),
            Self::Permissions => return Some(format!("permissions-{}", d.state(cx).active)),
            Self::Child(action) => {
                let listed = action == ChildControl::Agents;
                if (listed && d.driver_details(cx).is_none())
                    || (!listed && !d.show_inspector)
                    || d.state(cx).popover.is_some()
                    || d.state(cx).covered()
                {
                    return None;
                }
                // Use the unique scripted brief to resolve the actual parent Item.
                // The runner independently checks the endpoint's second receipt.
                let tab = d.tab(d.state(cx).active, cx)?;
                let turn = tab.control()?.latest_turn.as_ref()?;
                let history = tab.history.as_ref()?;
                let mut matching = history.items.get(&turn.id)?.iter().filter(|item| {
                    item.session_id == turn.session_id
                        && item.subagent.as_ref().is_some_and(|s| {
                            matches!(
                                s.brief.as_deref(),
                                Some("Hold archive child B" | "Follow up B")
                            )
                        })
                });
                let item = matching.next()?;
                if matching.next().is_some() {
                    return None;
                }
                let prefix = match action {
                    ChildControl::Group => {
                        let first = history.launches(&turn.id).first()?;
                        return Some(format!("children-{}-{first}", d.state(cx).active));
                    }
                    ChildControl::Timeline => {
                        return Some(format!("child-{}-work-{}", d.state(cx).active, item.id));
                    }
                    ChildControl::Expand => "child-row",
                    ChildControl::Select => "child-activity",
                    ChildControl::Back => "child-back",
                    ChildControl::Open => "open-child",
                    ChildControl::Agents => return Some(format!("details-agent-{}", item.id)),
                };
                return Some(format!(
                    "{prefix}-{}-{}",
                    d.model.read(cx).snapshot.epoch,
                    item.id
                ));
            }
            Self::Archive(ArchiveControl::StopTasks) => return Some("stop-and-archive".into()),
            Self::Archive(ArchiveControl::AfterTasks) => return Some("archive-after".into()),
            Self::Archive(ArchiveControl::CancelWait) => {
                let session = d.summary(d.state(cx).active, cx)?;
                let wait = session.archive_wait.as_ref()?;
                let anchor = wait.turn_id.as_deref();
                if wait.state != bytebite_code_contracts::ArchiveWaitState::Waiting
                    || anchor?
                        != d.tab(d.state(cx).active, cx)?
                            .control()?
                            .latest_turn
                            .as_ref()?
                            .id
                            .as_str()
                {
                    return None;
                }
                return Some(format!(
                    "cancel-archive-{}-{}-{}-{}",
                    d.state(cx).active,
                    d.model.read(cx).snapshot.epoch,
                    session.id,
                    d.model.read(cx).archive_wait_observed(&session.id)?
                ));
            }
            Self::Sidebar(control) => control,
            _ => return None,
        };
        use SidebarControl::*;
        if matches!(control, OpenSiblingA | OpenSiblingB) {
            if !d.state(cx).sidebar
                || !d.submissions.read(cx).online
                || d.closing()
                || d.state(cx).popover.is_some()
                || d.search.is_some()
                || d.state(cx).settings
                || d.state(cx).library
                || d.external.is_some()
                || d.state(cx).switching_peer
            {
                return None;
            }
            let sessions = sibling_rows(d, cx)?;
            return d
                .sidebar
                .read(cx)
                .driver_sibling_row(sessions[usize::from(control == OpenSiblingB)], cx);
        }
        if control == LocalDrafts {
            let reader = d.focused_peer(cx)?;
            return reader
                .read(cx)
                .driver_archived_page()
                .map(|_| format!("local-work-{}", reader.entity_id()));
        }
        if control == ThisComputer {
            let reader = d.focused_peer(cx)?;
            return (reader.read(cx).can_close(cx) && !d.closing())
                .then(|| format!("return-local-{}", reader.entity_id()));
        }
        if !d.state(cx).sidebar
            || (d.state(cx).covered() && !d.visible_find(cx))
            || !d.submissions.read(cx).online
            || d.closing()
        {
            return None;
        }
        let tab = d.tab(d.state(cx).active, cx)?;
        let rows = &d.model.read(cx).snapshot.sessions;
        match control {
            Activity | HoverActivity
                if !d.sidebar.read(cx).activity && d.state(cx).popover.is_none() =>
            {
                Some("sidebar-Activity".into())
            }
            HoverCurrent | HoverOther if d.state(cx).popover.is_none() => {
                let current = tab.session.as_ref()?;
                let mut matching = rows
                    .iter()
                    .filter(|row| (&row.id == current) == (control == HoverCurrent));
                let id = &matching.next()?.id;
                matching.next().is_none().then(|| format!("session-{id}"))
            }
            Settings if d.sidebar.read(cx).activity && d.state(cx).popover.is_none() => {
                Some("sidebar-Activity".into())
            }
            Attention | LastActivity
                if d.state(cx).popover == Some(super::Popover::Activity)
                    && d.state(cx).menu_trigger.as_deref() == Some("activity-options") =>
            {
                Some(
                    if control == Attention {
                        "group-Attention"
                    } else {
                        "group-Last activity"
                    }
                    .into(),
                )
            }
            Status
                if d.state(cx).popover == Some(super::Popover::Activity)
                    && d.state(cx).menu_trigger.as_deref() == Some("activity-options") =>
            {
                Some("field-Status".into())
            }
            Archived if d.state(cx).popover.is_none() && rows.is_empty() => Some("archive".into()),
            Undo if d.state(cx).popover.is_none()
                && rows.is_empty()
                && !d.sidebar.read(cx).sidebar_state.undo.driver_pending() =>
            {
                let (_, token, _) = d.sidebar.read(cx).driver_offer()?;
                Some(format!("undo-archive-{token}"))
            }
            QuickPeerArchive if d.sidebar.read(cx).activity && d.state(cx).popover.is_none() => {
                Some(d.sidebar.read(cx).driver_activity_archive(None, cx)?.0)
            }
            SourceMenu | MarkSourceUnread
                if d.sidebar.read(cx).activity && tab.session.is_none() =>
            {
                let [row] = rows.as_slice() else { return None };
                if row.unread || row.project_id.is_none() {
                    return None;
                }
                match (&d.state(cx).popover, control) {
                    (None, SourceMenu) => Some(format!("session-{}", row.id)),
                    (Some(super::Popover::Session(id)), MarkSourceUnread) if id == &row.id => {
                        Some("session-mark".into())
                    }
                    _ => None,
                }
            }
            NewInHostA if d.state(cx).popover.is_none() => {
                let (key, _) = d
                    .sidebar
                    .read(cx)
                    .driver_project_heading(desktop_pair::HOST)?;
                Some(format!("new-in-{key}"))
            }
            OpenHostA | OpenHostB | HostAIds | HostBMenu if d.state(cx).popover.is_none() => {
                let label = if matches!(control, OpenHostA | HostAIds) {
                    desktop_pair::HOST
                } else {
                    desktop_pair::OTHER
                };
                let row = d
                    .sidebar
                    .read(cx)
                    .driver_activity_archive(Some(label), cx)?
                    .0;
                if control == HostBMenu {
                    Some(format!(
                        "session-menu-peer-{}",
                        row.strip_prefix("remote-session-")?
                    ))
                } else {
                    Some(row)
                }
            }
            CopyPeerSession => Some("copy-peer-session".into()),
            CopyArchiveSession
                if matches!(d.state(cx).popover, Some(super::Popover::ArchiveIds(..))) =>
            {
                Some("copy-archive-session".into())
            }
            ReadPeerArchive | PeerArchiveIds | RestorePeer if d.state(cx).popover.is_none() => {
                let (_, _, _, row) = d.sidebar.read(cx).driver_archive_group()?;
                let action = if control == RestorePeer {
                    "restore"
                } else {
                    "open-archived"
                };
                Some(format!("{action}-{}", row?.key()))
            }
            ReadArchived | Restore if d.state(cx).popover.is_none() && rows.is_empty() => {
                let page = d.archive.read(cx).tray().filter(|page| !page.loading)?;
                let [entry] = page.rows.as_slice() else {
                    return None;
                };
                let action = if control == Restore {
                    "restore"
                } else {
                    "open-archived"
                };
                Some(format!("{action}-{}", entry.details.session_id))
            }
            Hover | QuickArchive | SessionMenu | Open
                if d.sidebar.read(cx).activity && d.state(cx).popover.is_none() =>
            {
                let [row] = rows.as_slice() else { return None };
                if control == SessionMenu && tab.session.as_ref() != Some(&row.id) {
                    return None;
                }
                Some(match control {
                    QuickArchive => format!("session-archive-{}", row.id),
                    SessionMenu => format!("session-menu-{}", row.id),
                    _ => format!("session-{}", row.id),
                })
            }
            _ => None,
        }
    }

    fn enabled(self, d: &Desktop, cx: &App) -> bool {
        let Some(tab) = d.tab(d.state(cx).active, cx) else {
            return false;
        };
        match self {
            Self::Approval(_) => {
                !d.state(cx).covered()
                    && d.state(cx).popover.is_none()
                    && self.action_id(d, cx).is_some()
            }
            Self::Sidebar(_) | Self::TaskRow(_) | Self::Child(_) => self.action_id(d, cx).is_some(),
            Self::SidePanel => {
                !d.state(cx).covered()
                    && !d.state(cx).on_remote_tab()
                    && d.state(cx).popover.is_none()
                    && d.summary(d.state(cx).active, cx).is_some()
            }
            Self::Fork => {
                matches!(&d.state(cx).popover, Some(super::Popover::Session(id)) if tab.session.as_ref() == Some(id))
                    && !d.state(cx).covered()
                    && d.summary(d.state(cx).active, cx)
                        .and_then(|s| d.menu_fork_target(s, cx))
                        .is_some()
            }
            Self::WorkspaceNotice => {
                !d.state(cx).covered()
                    && d.state(cx).popover.is_none()
                    && tab.archive.is_none()
                    && tab.control().is_some_and(|c| {
                        tab.session.as_ref() == Some(&c.session_id)
                            && c.summary.project_id.is_none()
                            && !c.summary.workspace.is_empty()
                    })
            }
            Self::Workspace | Self::Permissions | Self::Model => {
                d.state(cx).popover.is_none() && tab.session.is_none() && !d.state(cx).covered()
            }
            Self::Archive(
                ArchiveControl::AfterTasks | ArchiveControl::StopTasks | ArchiveControl::CancelWait,
            ) => {
                d.submissions.read(cx).online
                    && !d.state(cx).covered()
                    && tab.archive.is_none()
                    && d.summary(d.state(cx).active, cx).is_some_and(|s| {
                        s.archive.is_none() && s.running_delegated_tasks == Some(2)
                    })
                    && if self != Self::Archive(ArchiveControl::CancelWait) {
                        d.sidebar.read(cx).editing_session()
                            && matches!(&d.state(cx).popover, Some(super::Popover::Session(id)) if tab.session.as_ref() == Some(id))
                    } else {
                        d.state(cx).popover.is_none() && self.action_id(d, cx).is_some()
                    }
            }
            Self::Archive(ArchiveControl::Archive) => {
                matches!(&d.state(cx).popover, Some(super::Popover::Session(id)) if tab.session.as_ref() == Some(id))
                    && (!d.state(cx).covered() || d.visible_find(cx))
                    && tab.archive.is_none()
            }
            Self::Archive(ArchiveControl::Open | ArchiveControl::SettingsRestore) => {
                d.state(cx).settings && d.state(cx).popover.is_none()
            }
            Self::Archive(ArchiveControl::Composer) => {
                tab.archive.is_none() && d.state(cx).popover.is_none() && !d.state(cx).covered()
            }
            Self::Archive(_) | Self::Output(OutputControl::Next | OutputControl::ReplyCopy)
                if tab.archive.is_some() =>
            {
                d.state(cx).popover.is_none()
                    && !d.state(cx).covered()
                    && d.state(cx).visible_tabs(&d.tabs).count() == 1
                    && tab
                        .history
                        .as_ref()
                        .is_some_and(|h| h.control.summary.archive.is_some())
            }
            Self::Archive(_) => false,
            Self::Output(OutputControl::PageRetry) => {
                d.state(cx).popover.is_none()
                    && !d.state(cx).covered()
                    && !d.show_inspector
                    && tab.archive.is_none()
                    && self.action_id(d, cx).is_some()
            }
            Self::Output(
                OutputControl::Activity
                | OutputControl::Diff
                | OutputControl::DiffNext
                | OutputControl::DiffLess
                | OutputControl::ReplyCopy
                | OutputControl::DiagramExpand
                | OutputControl::TableExpand
                | OutputControl::TableSort
                | OutputControl::TableReset
                | OutputControl::TableCsv
                | OutputControl::TableMarkdown
                | OutputControl::InlineMarkdown
                | OutputControl::DiffCopy,
            ) => {
                d.state(cx).popover.is_none()
                    && tab.can_copy_conversation(cx)
                    && d.state(cx).visible_tabs(&d.tabs).count() == 1
                    && tab.archive.is_none()
                    && tab
                        .control()
                        .and_then(|control| control.latest_turn.as_ref())
                        .is_some_and(|turn| turn.status == super::TurnStatus::Completed)
            }
            Self::Output(
                OutputControl::Receipt
                | OutputControl::ReceiptNext
                | OutputControl::Message
                | OutputControl::MessageNext
                | OutputControl::MessageLess
                | OutputControl::MessageRetry,
            ) => {
                d.state(cx).popover.is_none()
                    && !d.state(cx).covered()
                    && d.state(cx).visible_tabs(&d.tabs).count() == 1
                    && tab.archive.is_none()
                    && tab.history.is_some()
            }
            Self::Output(_) => {
                d.state(cx).popover.is_none()
                    && !d.state(cx).covered()
                    && d.state(cx).visible_tabs(&d.tabs).count() == 1
                    && tab.active_turn().is_some()
            }
            Self::Question(QuestionControl::Retry) => {
                !d.state(cx).covered()
                    && d.state(cx).popover.is_none()
                    && d.active_tab(cx)
                        .and_then(|t| t.driver_question_retry(cx))
                        .is_some()
            }
            Self::Question(_) => {
                d.state(cx).popover.is_none()
                    && !d.state(cx).covered()
                    && d.submissions.read(cx).online
                    && tab.session.is_some()
            }
            Self::CheckDelivery => {
                !d.state(cx).covered()
                    && d.state(cx).popover.is_none()
                    && tab.uncertain
                    && tab.sending.is_none()
            }
            Self::CheckSide => {
                !d.state(cx).covered()
                    && d.state(cx).popover.is_none()
                    && d.side_shown(d.state(cx).active, cx)
                    && d.submissions.read(cx).online
            }
            Self::SideStop | Self::SideEdit | Self::SideDelivery | Self::SideRetry => {
                !d.state(cx).covered()
                    && d.state(cx).popover.is_none()
                    && d.side_shown(d.state(cx).active, cx)
                    && self.action_id(d, cx).is_some()
            }
            Self::ReopenSideDraft => {
                !d.state(cx).covered()
                    && d.state(cx).popover.is_none()
                    && d.side_of(d.state(cx).active, cx)
                        .and_then(|k| d.tab(k, cx))
                        .is_some_and(|t| !t.editor.loaded())
            }
            Self::EditStopped => {
                !d.state(cx).covered()
                    && d.state(cx).popover.is_none()
                    && d.tab(d.state(cx).active, cx)
                        .is_some_and(|t| !t.composer_read_only(cx))
                    && tab
                        .control()
                        .and_then(|c| c.latest_turn.as_ref())
                        .is_some_and(|turn| turn.status == super::TurnStatus::Interrupted)
            }
            Self::Stop => {
                d.state(cx).popover.is_none()
                    && tab
                        .active_turn()
                        .is_some_and(|turn| turn.status == super::TurnStatus::Working)
            }
            Self::QueueEditor => {
                d.visible_find(cx)
                    && d.tab(d.state(cx).active, cx)
                        .is_some_and(|t| t.editing_queue())
                    && Self::EditQueued.enabled(d, cx)
            }
            Self::EditReview | Self::RemoveReview => {
                !d.state(cx).covered()
                    && d.state(cx).popover.is_none()
                    && d.tab(d.state(cx).active, cx)
                        .is_some_and(|t| !t.composer_read_only(cx))
                    && self.action_id(d, cx).is_some()
            }
            Self::EditQueued | Self::RemoveQueued | Self::SteerQueued => {
                d.state(cx).popover.is_none()
                    && tab.sending.is_none()
                    && d.summary(d.state(cx).active, cx).is_some_and(|s| {
                        s.queue.entries.len() == 1 && s.queue.entries[0].delivery_turn_id.is_none()
                    })
            }
            Self::ResumeLimit | Self::Retry => {
                d.state(cx).popover.is_none()
                    && tab
                        .control()
                        .and_then(|c| c.latest_turn.as_ref())
                        .is_some_and(|turn| turn.status == super::TurnStatus::Failed)
            }
            Self::DetailImage => {
                d.driver_details(cx).is_some_and(|v| v.ready(cx)) && self.action_id(d, cx).is_some()
            }
            Self::ExportCommand | Self::HistoryCheck => d
                .driver_details(cx)
                .and_then(|v| v.export_state(cx))
                .is_some_and(|(can_refresh, _, _)| self == Self::ExportCommand || can_refresh),
        }
    }
}

struct ControlTarget {
    control: Control,
    window: gpui::AnyWindowHandle,
    key: TabId,
    action_id: Option<String>,
    center: Option<Point<Pixels>>,
    hitbox: Option<gpui::Hitbox>,
}
impl Global for ControlTarget {}

impl ControlTarget {
    fn ready(&self, window: &Window) -> bool {
        self.center.is_some_and(|point| {
            self.hitbox
                .as_ref()
                .is_none_or(|hit| hit.is_hovered_at(point, window))
        })
    }
}

pub(super) fn action_target(id: &str, cx: &App) -> Option<gpui::AnyElement> {
    if let Some(target) = visible::generated_target(id, cx) {
        return Some(target);
    }
    let target = cx.try_global::<ControlTarget>()?;
    (target.action_id.as_deref() == Some(id))
        .then(|| control_target(target.key, target.control).into_any_element())
}

pub(super) fn stop_target(key: TabId) -> impl IntoElement {
    control_target(key, Control::Stop)
}

pub(super) fn retry_target(key: TabId) -> impl IntoElement {
    control_target(key, Control::Retry)
}

pub(super) fn control_target(key: TabId, control: Control) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            (control == Control::Output(OutputControl::InlineMarkdown))
                .then(|| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal))
        },
        move |bounds, hitbox, window, cx| {
            if control == Control::Output(OutputControl::MessageRetry)
                && cx.has_global::<OutputFrame>()
                && window.content_mask().bounds.contains(&bounds.center())
            {
                let frame = cx.global_mut::<OutputFrame>();
                if key == frame.key && window.window_handle() == frame.window {
                    frame.retry = true;
                }
            }
            if cx.has_global::<ControlTarget>() {
                let target = cx.global_mut::<ControlTarget>();
                if target.control == control
                    && target.window == window.window_handle()
                    && target.key == key
                {
                    let center = bounds.center();
                    if window.content_mask().bounds.contains(&center) {
                        target.center = Some(center);
                        target.hitbox = hitbox;
                    }
                }
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

async fn pause(cx: &AsyncWindowContext) {
    cx.background_executor()
        .timer(Duration::from_millis(25))
        .await;
}

async fn frame(cx: &mut AsyncWindowContext, deadline: Instant, refresh: bool) -> Result<()> {
    // A hidden real window has no display link. A separate opt-in mode can
    // inspect that window's rendered scene and exercise input while occluded.
    // Its frames are never evidence of presentation or timing.
    if env::var_os("BYTEBITE_CODE_NATIVE_OCCLUDED").as_deref() == Some("1".as_ref())
        && !cx.update(|w, _| w.is_visible())?
    {
        pause(cx).await;
        if !cx.update(|w, _| w.is_visible())? {
            cx.update(|w, cx| {
                if env::var_os("BYTEBITE_CODE_NATIVE_BACKGROUND").as_deref() == Some("1".as_ref()) {
                    w.simulate_next_frame(cx);
                }
                w.refresh();
                w.draw(cx).clear(cx);
            })?;
            return Ok(());
        }
    }
    // GPUI runs next-frame callbacks before the draw. The following
    // callback crosses that draw without a polling timer on the UI thread.
    let (done, rendered) = async_channel::bounded(1);
    cx.update(|w, _| {
        if refresh {
            w.refresh();
        }
        w.on_next_frame(move |w, _| {
            w.on_next_frame(move |_, _| {
                let _ = done.try_send(());
            })
        });
    })?;
    tokio::select! {
        result = rendered.recv() => result.context("window stopped during frame"),
        _ = cx.background_executor().timer(deadline.saturating_duration_since(Instant::now())) => {
            let (visible,active)=cx.update(|w,_|(w.is_visible(),w.is_window_active()))?;
            anyhow::bail!("no GPUI frame arrived (visible={visible}, active={active})");
        }
    }
}
