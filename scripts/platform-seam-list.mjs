// The lists `scripts/platform-seams.mjs` checks. See the platform seam rule in
// docs/workflows/platform-maintenance.md#platform-seams; a seam's files may name a
// platform. The two ledgers below it record what is not confined yet: each
// entry is debt with a reason, removed when the code no longer names a platform.

/** Places where behavior differs by operating system. */
export const SEAMS = [
  {
    seam: 'Private Remote gateway storage, socket and optional same-machine relay',
    files: [
      'services/remote/src/google.rs',
      'services/remote/src/ingress.rs',
      'services/remote/src/lib.rs',
      'services/remote/src/loopback.rs',
      'services/remote/src/socket.rs',
      'services/remote/src/web.rs'
    ]
  },
  {
    seam: 'Discover the authenticated same-user relay in a Linux runtime directory',
    files: ['crates/bytebite-code-remote/src/local_relay.rs']
  },
  {
    seam: 'Remote computer name and built-in battery detection',
    files: ['crates/bytebite-code-remote/src/computer.rs']
  },
  {
    seam: 'Remote device profiles and credential persistence',
    files: ['crates/bytebite-code-remote/src/profile.rs']
  },
  {
    seam: 'Remote pseudoterminal launch and lifecycle',
    files: [
      'crates/bytebite-code-runtime/src/bin/bytebite-code-launcher.rs',
      'crates/bytebite-code-runtime/src/bin/remote_pty/mod.rs',
      'crates/bytebite-code-remote-io/src/terminal.rs',
      'crates/bytebite-code-remote-io/src/terminal/unix.rs',
      'crates/bytebite-code-remote-io/src/terminal/windows.rs'
    ]
  },
  {
    seam: 'Remote transfer staging and platform integration tests',
    files: [
      'apps/desktop/src-tauri/src/remote_download.rs',
      'crates/bytebite-code-remote-io/src/files.rs',
      'crates/bytebite-code-remote-io/src/files/unix.rs',
      'crates/bytebite-code-remote-io/src/files/windows.rs',
      'crates/bytebite-code-remote-io/src/tests.rs'
    ]
  },
  {
    seam: 'Isolated page preview',
    files: ['apps/desktop/src-tauri/src/page_preview.rs', 'apps/desktop/src-tauri/src/page_preview/webview2.rs']
  },
  {
    seam: 'Owned process tree',
    files: [
      'crates/bytebite-code-runtime/src/lib.rs',
      'crates/bytebite-code-runtime/src/linux.rs',
      'crates/bytebite-code-runtime/src/linux/memory_arenas.rs',
      'crates/bytebite-code-runtime/src/linux/process.rs',
      'crates/bytebite-code-runtime/src/linux/supervisor.rs',
      'crates/bytebite-code-runtime/src/probe.rs',
      'crates/bytebite-code-runtime/src/root_exit.rs',
      'crates/bytebite-code-runtime/src/sign_in.rs',
      'crates/bytebite-code-runtime/src/windows.rs'
    ]
  },
  {
    seam: 'Starting helper processes',
    files: [
      'crates/bytebite-code-owned-process/src/command_line.rs',
      'crates/bytebite-code-owned-process/src/environment.rs',
      'crates/bytebite-code-owned-process/src/job.rs',
      'crates/bytebite-code-owned-process/src/lib.rs',
      'crates/bytebite-code-owned-process/src/start.rs',
      'crates/bytebite-code-owned-process/src/stdio.rs'
    ]
  },
  { seam: 'Process usage', files: ['crates/bytebite-code-runtime/src/process_usage.rs'] },
  { seam: 'Connection owner', files: ['crates/bytebite-code-runtime/src/connection_owner.rs'] },
  {
    seam: 'Provider executable and PATH',
    files: ['crates/bytebite-code-runtime/src/executable_search.rs', 'crates/bytebite-code-runtime/src/shell_path.rs']
  },
  {
    seam: 'Provider install and update detection',
    files: [
      'crates/bytebite-code-runtime/src/provider_installation.rs',
      'crates/bytebite-code-runtime/src/installed_version.rs'
    ]
  },
  {
    seam: 'Store ownership lock',
    files: ['crates/bytebite-code-engine/src/history_store.rs', 'crates/bytebite-code-engine/src/profile_copy.rs']
  },
  { seam: 'History storage volume', files: ['crates/bytebite-code-engine/src/history_space_volume.rs'] },
  {
    seam: 'Pinned workspace access',
    files: [
      'crates/bytebite-code-checkpoint/src/branches.rs',
      'crates/bytebite-code-checkpoint/src/capture.rs',
      'crates/bytebite-code-checkpoint/src/checkout.rs',
      'crates/bytebite-code-checkpoint/src/lib.rs',
      'crates/bytebite-code-checkpoint/src/object_store.rs',
      'crates/bytebite-code-checkpoint/src/pinned_folder.rs',
      'crates/bytebite-code-checkpoint/src/repository_identity.rs',
      'crates/bytebite-code-checkpoint/src/repository_identity/windows.rs',
      'crates/bytebite-code-checkpoint/src/tree_git_directories.rs',
      'crates/bytebite-code-checkpoint/src/turn_budget.rs',
      'crates/bytebite-code-checkpoint/src/turn_capture.rs',
      'crates/bytebite-code-checkpoint/src/turn_checkpoint.rs',
      'crates/bytebite-code-checkpoint/src/folder_link.rs',
      'crates/bytebite-code-checkpoint/src/working_changes.rs',
      'crates/bytebite-code-checkpoint/src/working_changes/current/unix.rs',
      'crates/bytebite-code-checkpoint/src/verified_files.rs',
      'crates/bytebite-code-checkpoint/src/working_file.rs',
      'crates/bytebite-code-checkpoint/src/workspace.rs',
      'crates/bytebite-code-checkpoint/src/workspace/windows.rs',
      'crates/bytebite-code-checkpoint/src/workspace_scan.rs',
      'crates/bytebite-code-checkpoint/src/workspace_tree.rs',
      'crates/bytebite-code-checkpoint/src/workspace_tree/unix.rs',
      'crates/bytebite-code-checkpoint/src/workspace_tree/windows/replacement.rs',
      'crates/bytebite-code-checkpoint/src/worktrees.rs',
      'crates/bytebite-code-checkpoint/src/worktrees/windows.rs',
      'crates/bytebite-code-engine/src/extensions.rs',
      'crates/bytebite-code-engine/src/extensions/edit.rs',
      'crates/bytebite-code-engine/src/extensions/skills.rs'
    ]
  },
  {
    seam: 'Git invocation',
    files: [
      'crates/bytebite-code-checkpoint/src/folder_junction.rs',
      'crates/bytebite-code-checkpoint/src/git_process.rs',
      'crates/bytebite-code-checkpoint/src/git_read.rs',
      'crates/bytebite-code-checkpoint/src/git_read/windows.rs',
      'crates/bytebite-code-checkpoint/src/read_context.rs'
    ]
  },
  {
    seam: 'Path spelling and display',
    files: [
      'crates/bytebite-code-checkpoint/src/path_spelling.rs',
      'crates/bytebite-code-checkpoint/src/path_spelling/windows.rs',
      'crates/bytebite-code-contracts/src/path_spelling.rs'
    ]
  },
  {
    seam: 'Private files',
    files: [
      'apps/desktop/src-tauri/src/private_data.rs',
      'crates/bytebite-code-engine/src/attachments.rs',
      'crates/bytebite-code-engine/src/attachments/publication.rs',
      'crates/bytebite-code-engine/src/attachments/removal.rs',
      'crates/bytebite-code-opencode/src/usage_limits.rs',
      'crates/bytebite-code-runtime/src/private_directory.rs',
      'crates/bytebite-code-native-client/src/drafts/attachments.rs',
      'crates/bytebite-code-native-client/src/drafts/database.rs',
      'crates/bytebite-code-native-client/src/host/store.rs',
      'crates/bytebite-code-native-client/src/host/transfer.rs',
      'crates/bytebite-code-native-client/src/host/crash.rs',
      'crates/bytebite-code-engine/src/local_errors.rs',
      'crates/bytebite-code-engine/src/provider_log.rs',
      'crates/bytebite-code-engine/src/provider_log/directory.rs',
      'crates/bytebite-code-engine/src/provider_profiles.rs',
      'crates/bytebite-code-engine/src/session_title.rs'
    ]
  },
  {
    seam: 'Native single-instance activation and reopen on Windows and Linux',
    files: [
      'crates/bytebite-code-native-client/src/host.rs',
      'crates/bytebite-code-native-client/src/host/activation.rs',
      'crates/bytebite-code-native-client/src/host/activation/windows.rs'
    ]
  },
  {
    seam: 'Open a link, folder or editor',
    files: [
      'crates/bytebite-code-runtime/src/editor.rs',
      'crates/bytebite-code-native-client/src/platform.rs',
      'crates/bytebite-code-desktop-platform/src/external_link.rs',
      'crates/bytebite-code-desktop-platform/src/folder_window.rs'
    ]
  },
  {
    seam: 'Notifications and badge',
    files: [
      'apps/native/src/notifications.rs',
      'apps/native/src/notifications/macos.rs',
      'apps/native/src/notifications/windows.rs',
      'apps/desktop/src-tauri/src/notifications.rs',
      'apps/desktop/src-tauri/src/notifications/windows.rs',
      'apps/desktop/src-tauri/src/notifications/linux.rs'
    ]
  },
  {
    seam: 'Exact clipboard text',
    files: [
      'apps/native/src/clipboard.rs',
      'apps/desktop/src-tauri/src/clipboard.rs',
      'apps/desktop/src-tauri/src/clipboard_gtk.rs'
    ]
  },
  { seam: 'Standalone Codex process environment', files: ['crates/bytebite-code-codex/src/runtime.rs'] },
  {
    seam: 'App update installation and relaunch',
    files: ['apps/desktop/src-tauri/src/app_updates.rs', 'apps/desktop/src-tauri/src/app_updates/linux.rs']
  },
  {
    seam: 'Keep awake',
    files: ['apps/desktop/src-tauri/src/keep_awake.rs', 'apps/native/src/awake.rs', 'apps/native/src/awake/platform.rs']
  },
  {
    seam: 'Window: frame, material, close and quit, single instance',
    files: [
      'apps/desktop/src-tauri/src/window_appearance.rs',
      'apps/desktop/src-tauri/src/window_appearance/frame.rs',
      'apps/desktop/src-tauri/src/window_appearance/gtk_frame.rs',
      'apps/desktop/src-tauri/src/window_close.rs',
      'apps/desktop/src-tauri/src/window_snap.rs'
    ]
  },
  {
    seam: 'GPUI window material, system frame, refresh rate and display placement',
    files: [
      'apps/native/src/appearance.rs',
      'apps/native/src/appearance/material.rs',
      'apps/native/src/desktop/display_rate.rs',
      'apps/native/src/desktop/region.rs',
      'apps/native/src/desktop/window_layout.rs',
      'apps/native/src/window_frame.rs'
    ]
  },
  {
    seam: 'Native close, quit and window visibility',
    files: [
      'apps/native/src/desktop/lifetime.rs',
      'apps/native/src/desktop/lifetime/quit.rs',
      'apps/native/src/mac_quit.rs'
    ]
  },
  {
    seam: 'Native shortcuts and terminal key translation',
    files: ['apps/native/src/desktop/menus/shortcuts.rs', 'apps/native/src/terminal/keyboard.rs']
  },
  {
    seam: 'Launch at login',
    files: ['apps/native/src/preferences/launch_at_login.rs']
  },
  {
    seam: 'Isolated native web content and the Linux page process',
    files: [
      'apps/native-page/src/main.rs',
      'apps/native/src/desktop/pages.rs',
      'apps/native/src/desktop/pages/runner.rs',
      'apps/native/src/preview.rs',
      'apps/native/src/preview/linux/launch.rs',
      'apps/native/src/preview/macos.rs',
      'apps/native/src/preview/windows.rs',
      'apps/native/src/preview/windows/isolation.rs',
      'apps/native/src/preview/windows/profile.rs',
      'apps/native/src/preview/windows/protocol.rs'
    ]
  },
  {
    seam: 'Private render process limits',
    files: ['apps/native/src/render_process.rs']
  },
  {
    seam: 'Open local files for the native peer and custom scene',
    files: ['apps/native/src/peer/files/local.rs', 'apps/native/src/scene/custom.rs']
  },
  {
    seam: 'Test drivers',
    files: [
      'apps/native/src/acceptance.rs',
      'apps/native/src/acceptance/x11.rs',
      'apps/native/src/page_probe.rs',
      'apps/desktop/src-tauri/src/acceptance.rs',
      'crates/bytebite-code-native-client/src/host/acceptance.rs',
      'crates/bytebite-code-codex/src/bin/bytebite-code-scripted-codex.rs',
      'crates/bytebite-code-provider-test-support/src/bin/bytebite-code-fake-provider.rs',
      'crates/bytebite-code-provider-test-support/src/bin/bytebite-code-scripted-claude.rs',
      'crates/bytebite-code-provider-test-support/src/bin/bytebite-code-scripted-opencode.rs',
      'crates/bytebite-code-provider-test-support/src/liveness.rs',
      'crates/bytebite-code-provider-test-support/src/staged_launch.rs',
      'crates/bytebite-code-provider-test-support/src/staged_provider.rs'
    ]
  }
]

/** Production code that names a platform outside a seam today, and where it belongs. */
export const CONFINED_LATER = [
  {
    file: 'crates/bytebite-code-remote/src/host.rs',
    reason: 'checks Windows terminal liveness in the host loop instead of the terminal expiry service'
  },
  {
    file: 'apps/native/src/desktop.rs',
    reason: 'connects taskbar, power and page lifecycle events that belong in the native window services'
  },
  {
    file: 'apps/native/src/desktop/chrome.rs',
    reason: 'accounts for system window controls and Linux page focus in the title bar'
  },
  {
    file: 'apps/native/src/desktop/details/export.rs',
    reason: 'chooses the macOS export handoff in the view instead of the platform service'
  },
  {
    file: 'apps/native/src/desktop/intake/files.rs',
    reason: 'opens Unix attachments without blocking, which belongs in pinned file access'
  },
  {
    file: 'apps/native/src/desktop/primitives.rs',
    reason: 'formats the shortcut modifier outside the keyboard map'
  },
  {
    file: 'apps/native/src/inspector/document/view/text_layer.rs',
    reason: 'selects the text shortcut modifier outside the keyboard map'
  },
  {
    file: 'apps/native/src/inspector/files.rs',
    reason: 'checks Windows path separators in the file tree instead of workspace path handling'
  },
  {
    file: 'apps/native/src/inspector/tabs.rs',
    reason: 'normalizes Windows links inside the tab model instead of workspace path handling'
  },
  {
    file: 'apps/native/src/main.rs',
    reason: 'wires platform-specific window, startup and shutdown services at the binary entry point'
  },
  {
    file: 'apps/native/src/media.rs',
    reason: 'recognizes Windows drive prefixes outside workspace path handling'
  },
  {
    file: 'apps/native/src/preferences/appearance.rs',
    reason: 'selects system appearance options in the view instead of the appearance service'
  },
  {
    file: 'apps/native/src/preferences/notifications.rs',
    reason: 'describes platform-specific behavior in the view instead of the notification service'
  },
  {
    file: 'apps/native/src/preferences/work.rs',
    reason: 'chooses keyboard labels and the macOS work setting in the view'
  },
  {
    file: 'apps/native/src/search/commands.rs',
    reason: 'selects shortcut labels outside the keyboard map'
  },
  {
    file: 'apps/native/src/startup.rs',
    reason: 'selects launch behavior and key bindings outside the window and shortcut services'
  },
  {
    file: 'apps/native/src/terminal/render.rs',
    reason: 'selects the system monospace font outside the appearance service'
  },
  {
    file: 'apps/native/src/theme.rs',
    reason: 'chooses macOS material colors outside the appearance service'
  },
  {
    file: 'apps/native/src/usage/ui.rs',
    reason: 'selects the system monospace font outside the appearance service'
  },
  {
    file: 'apps/desktop/src-tauri/src/main.rs',
    reason:
      'wires the macOS menu, terminate routing and the Windows and Linux single-instance guard; belongs to the window seam'
  },
  {
    file: 'apps/desktop/src-tauri/src/attachment_commands.rs',
    reason: 'opens a selected attachment without blocking on Unix; belongs with pinned file access'
  },
  {
    file: 'crates/bytebite-code-claude/src/runtime.rs',
    reason: 'a test module gated to macOS inside the adapter; belongs with the owned process tree tests'
  }
]

/**
 * Tests that run on one platform family only, grouped by why, with the Windows
 * phase slice that owes each group a run on Windows. Each group is what a
 * Windows run does not cover; a file leaves when its tests run on both.
 */
export const TESTS_OF_ONE_PLATFORM = [
  {
    reason: 'GPUI views with a macOS test gate only. All other platform references still fail',
    testGatesOnly: true,
    files: [
      'apps/native/src/desktop/branches/side.rs',
      'apps/native/src/desktop/choices/model.rs',
      'apps/native/src/desktop/choices/workspace.rs',
      'apps/native/src/desktop/composer/subagent_notch.rs',
      'apps/native/src/desktop/conversation/caret.rs',
      'apps/native/src/desktop/conversation/line.rs',
      'apps/native/src/desktop/conversation/loading.rs',
      'apps/native/src/desktop/conversation/navigator.rs',
      'apps/native/src/desktop/conversation/notices.rs',
      'apps/native/src/desktop/conversation/notices/proposal.rs',
      'apps/native/src/desktop/conversation/paging.rs',
      'apps/native/src/desktop/conversation/queue.rs',
      'apps/native/src/desktop/conversation/rows.rs',
      'apps/native/src/desktop/conversation/selection.rs',
      'apps/native/src/desktop/conversation/shown.rs',
      'apps/native/src/desktop/conversation/turn_files.rs',
      'apps/native/src/desktop/conversation/work.rs',
      'apps/native/src/desktop/conversation/work/diff.rs',
      'apps/native/src/desktop/details.rs',
      'apps/native/src/desktop/hidden_history.rs',
      'apps/native/src/desktop/intake.rs',
      'apps/native/src/desktop/pages/file.rs',
      'apps/native/src/desktop/repaint.rs',
      'apps/native/src/desktop/sidebar.rs',
      'apps/native/src/inspector.rs',
      'apps/native/src/inspector/changes/comment.rs',
      'apps/native/src/inspector/files/changed.rs'
    ]
  },
  {
    reason: 'macOS view, driver and frame cost checks',
    files: [
      'apps/native/src/desktop/conversation.rs',
      'apps/native/src/desktop/requests/tests.rs',
      'apps/native/src/desktop/sidebar/passed/tests.rs',
      'apps/native/src/inspector/changes.rs',
      'apps/native/src/scene/backdrop.rs',
      'apps/native/src/scene/frame.rs'
    ]
  },
  {
    reason: 'Windows and Linux clipboard error feedback',
    files: ['apps/native/src/message.rs']
  },
  {
    reason: 'Linux page sandbox isolation',
    files: ['apps/native-page/tests/sandbox.rs']
  },
  {
    reason: 'Unix checkpoint capture costs, file permissions and metadata changes',
    files: ['crates/bytebite-code-checkpoint/src/turn_capture/cost_tests.rs']
  },
  {
    reason: 'Skill ownership tests use the folder link implementation of the three supported desktop platforms',
    files: ['crates/bytebite-code-engine/src/extension_proposals_tests.rs']
  },
  {
    reason: 'Linux launch gates, reparenting, socket ownership and crash cleanup through the subreaper',
    files: ['crates/bytebite-code-runtime/tests/linux_owned_processes.rs']
  },
  {
    reason: 'the glibc memory arena limit the Linux host sets for itself and WebKit',
    files: ['crates/bytebite-code-runtime/tests/linux_memory_arenas.rs']
  },
  {
    reason:
      'the Windows twins of bytebite-code-runtime’s macOS tests on real processes: Job Object ownership, launch gate, cleanup and reaping; which process holds a connection; process usage; sign-in with its two streams joined; npm detection and update through node.exe (W2)',
    files: [
      'crates/bytebite-code-runtime/tests/windows_connection_owner.rs',
      'crates/bytebite-code-runtime/tests/windows_owned_processes.rs',
      'crates/bytebite-code-runtime/tests/windows_process_usage.rs',
      'crates/bytebite-code-runtime/tests/windows_provider_installation.rs',
      'crates/bytebite-code-runtime/tests/windows_sign_in.rs'
    ]
  },
  {
    reason: 'exercise directory-relative conditional configuration writes and symlink refusal on macOS and Linux',
    files: ['crates/bytebite-code-codex/tests/extensions.rs']
  },
  {
    reason: 'check redirected attachment storage with Unix symlinks or Windows junctions',
    files: [
      'crates/bytebite-code-engine/tests/junction/mod.rs',
      'crates/bytebite-code-engine/tests/message_attachments.rs'
    ]
  },
  {
    reason: 'exercise macOS provider launch and script fixtures that still need Windows staging',
    files: [
      'crates/bytebite-code-acp/tests/dropped_write.rs',
      'crates/bytebite-code-acp/tests/launch_environment.rs',
      'crates/bytebite-code-acp/tests/setting_update.rs',
      'crates/bytebite-code-engine/src/provider_runtime_tests.rs',
      'crates/bytebite-code-opencode/tests/process.rs'
    ]
  },
  {
    reason: 'read the login shell’s PATH, a macOS mechanism with no Windows twin (W2 covers the Windows search)',
    files: ['crates/bytebite-code-codex/tests/finder_path.rs']
  },
  {
    reason:
      'drive a scripted provider that is a POSIX shell script with mode bits, or read liveness and exit with POSIX signals; Windows needs native scripted peers (W3, W7)',
    files: [
      'crates/bytebite-code-engine/src/continuation_tests.rs',
      'crates/bytebite-code-engine/src/resource_usage_tests.rs',
      'crates/bytebite-code-engine/tests/command_catalog.rs',
      'crates/bytebite-code-engine/tests/process_lifecycle.rs',
      'crates/bytebite-code-engine/tests/provider_registry.rs',
      'crates/bytebite-code-engine/tests/provider_sign_in.rs',
      'crates/bytebite-code-engine/tests/provider_updates.rs'
    ]
  },
  {
    reason:
      'a few tests whose shell-script provider does what no Windows provider does: a re-pointed symlink to a rewritten script, a job-controlled background holder of its output, a trapped SIGTERM; the rest of each file runs on both',
    files: ['crates/bytebite-code-claude/tests/engine_sessions.rs', 'crates/bytebite-code-claude/tests/process.rs']
  },
  {
    reason:
      'a few Codex tests that cannot hold on Windows or wait on an open Windows defect: provider work outliving a crashed host (the Job Object ends it with the host), the macOS runtime record written before and after the spawn, a symlink substituted for the provider home, the verbatim workspace path Codex is given, and the start failure reported for a missing executable; the rest of each file runs on both',
    files: [
      'crates/bytebite-code-codex/tests/admission_checks.rs',
      'crates/bytebite-code-codex/tests/automatic_checks.rs',
      'crates/bytebite-code-codex/tests/runtime_ownership.rs',
      'crates/bytebite-code-codex/tests/work_modes.rs'
    ]
  },
  {
    reason:
      'swap the Codex the search finds by re-pointing a symlink, which Windows lets a test create only with a privilege it cannot count on, and hold its catalog in a Python proxy',
    files: ['crates/bytebite-code-codex/tests/discovery_lifecycle.rs']
  },
  {
    reason: 'exercise a checkpoint published into the repository, which Windows does not have yet',
    files: ['crates/bytebite-code-checkpoint/tests/real_git.rs']
  },
  {
    reason: 'worktree tests use junctions on Windows, symbolic links and a FIFO on Unix',
    files: [
      'crates/bytebite-code-checkpoint/tests/worktrees.rs',
      'crates/bytebite-code-engine/tests/session_worktrees.rs'
    ]
  },
  {
    reason:
      'branch switching uses SIGTERM on Unix and waits for the Windows Git job to finish, with junction tests on Windows',
    files: ['crates/bytebite-code-checkpoint/tests/branches.rs', 'crates/bytebite-code-engine/src/branches.rs']
  },
  {
    reason:
      'a few Turn Changes cases Windows cannot make (an executable bit, a symbolic link to a file, a folder made unreadable by its mode bits), a junction standing in for a folder link, and the Windows cases: line endings converted at checkout, junctions, paths over 260 characters, a file held without sharing; the rest runs on both',
    files: [
      'crates/bytebite-code-checkpoint/tests/turn_checkpoints.rs',
      'crates/bytebite-code-engine/tests/turn_changes.rs'
    ]
  },
  {
    reason:
      'a few workspace Changes fixtures Windows cannot make (a symbolic link, mode bits, a FIFO, a search-only folder, names with a tab, star, quote or colon, which get Windows stand-ins), and the Windows cases: line endings converted at checkout, the LFS filter Git for Windows defines system-wide, a global filter that must not run, junctions Git enters as folders, paths over 260 characters; the rest runs on both',
    files: [
      'crates/bytebite-code-checkpoint/tests/junction/mod.rs',
      'crates/bytebite-code-checkpoint/tests/windows_global_filters.rs',
      'crates/bytebite-code-checkpoint/tests/windows_working_changes.rs',
      'crates/bytebite-code-checkpoint/tests/working_changes.rs'
    ]
  },
  {
    reason:
      'a few Files browser fixtures Windows cannot make: a FIFO, a colon in a file name, and a symbolic link to a file, which needs a privilege (a junction stands in for a folder link); the rest of the file runs on both',
    files: ['crates/bytebite-code-engine/tests/workspace_files.rs']
  },
  {
    reason:
      'the paging measurement reads peak memory with getrusage, which only Unix has; process usage reports no peak on any platform, so Windows prints none',
    files: ['crates/bytebite-code-engine/src/history_paging_tests.rs']
  },
  {
    reason:
      'a fixture of POSIX absolute paths, which Windows does not count as absolute; needs drive paths (W3, path spelling)',
    files: ['crates/bytebite-code-codex/src/command_action.rs']
  },
  {
    reason:
      'delete a workspace while its provider runs in it; Windows keeps a process’s working folder in use, so it cannot vanish under a live runtime (W4, probe P10)',
    files: ['crates/bytebite-code-engine/tests/queue_questions.rs']
  },
  {
    reason:
      'an open Windows defect: a refusal closes the connection with the request body unread, Windows resets it and the client loses the answer (W3)',
    files: ['crates/bytebite-code-agent-endpoint/tests/endpoint.rs']
  },
  {
    reason: 'symlink-redirection tests use Unix symlinks, and the verbatim Windows CWD test runs only on Windows',
    files: [
      'apps/desktop/src-tauri/src/custom_scenes.rs',
      'crates/bytebite-code-codex/tests/external_sessions.rs',
      'crates/bytebite-code-engine/src/external_sessions/discovery/tests.rs',
      'crates/bytebite-code-engine/src/external_sessions/tests.rs',
      'crates/bytebite-code-engine/src/workspace_files/mentions.rs'
    ]
  }
]
