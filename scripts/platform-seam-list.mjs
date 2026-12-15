// The lists `scripts/platform-seams.mjs` checks. The seams follow the table in
// docs/plans/windows-phase.md ("Platform seams"); a seam's files may name a
// platform. The two ledgers below it record what is not confined yet: each
// entry is debt with a reason, removed when the code no longer names a platform.

/** Places where behavior differs by operating system. */
export const SEAMS = [
  {
    seam: 'Owned process tree',
    files: [
      'crates/sphyrna-runtime/src/lib.rs',
      'crates/sphyrna-runtime/src/probe.rs',
      'crates/sphyrna-runtime/src/sign_in.rs',
      'crates/sphyrna-runtime/src/windows.rs'
    ]
  },
  {
    seam: 'Starting helper processes',
    files: [
      'crates/sphyrna-owned-process/src/command_line.rs',
      'crates/sphyrna-owned-process/src/environment.rs',
      'crates/sphyrna-owned-process/src/job.rs',
      'crates/sphyrna-owned-process/src/lib.rs',
      'crates/sphyrna-owned-process/src/start.rs',
      'crates/sphyrna-owned-process/src/stdio.rs'
    ]
  },
  { seam: 'Process usage', files: ['crates/sphyrna-runtime/src/process_usage.rs'] },
  { seam: 'Connection owner', files: ['crates/sphyrna-runtime/src/connection_owner.rs'] },
  {
    seam: 'Provider executable and PATH',
    files: ['crates/sphyrna-runtime/src/executable_search.rs', 'crates/sphyrna-runtime/src/shell_path.rs']
  },
  { seam: 'Provider install and update detection', files: ['crates/sphyrna-runtime/src/provider_installation.rs'] },
  { seam: 'Store ownership lock', files: ['crates/sphyrna-engine/src/history_store.rs'] },
  {
    seam: 'Pinned workspace access',
    files: [
      'crates/sphyrna-checkpoint/src/branches.rs',
      'crates/sphyrna-checkpoint/src/capture.rs',
      'crates/sphyrna-checkpoint/src/checkout.rs',
      'crates/sphyrna-checkpoint/src/lib.rs',
      'crates/sphyrna-checkpoint/src/object_store.rs',
      'crates/sphyrna-checkpoint/src/pinned_folder.rs',
      'crates/sphyrna-checkpoint/src/repository_identity.rs',
      'crates/sphyrna-checkpoint/src/repository_identity/windows.rs',
      'crates/sphyrna-checkpoint/src/tree_git_directories.rs',
      'crates/sphyrna-checkpoint/src/turn_budget.rs',
      'crates/sphyrna-checkpoint/src/turn_capture.rs',
      'crates/sphyrna-checkpoint/src/turn_checkpoint.rs',
      'crates/sphyrna-checkpoint/src/unavailable.rs',
      'crates/sphyrna-checkpoint/src/working_changes.rs',
      'crates/sphyrna-checkpoint/src/working_changes/current/unix.rs',
      'crates/sphyrna-checkpoint/src/working_file.rs',
      'crates/sphyrna-checkpoint/src/workspace.rs',
      'crates/sphyrna-checkpoint/src/workspace/windows.rs',
      'crates/sphyrna-checkpoint/src/workspace_scan.rs',
      'crates/sphyrna-checkpoint/src/workspace_tree.rs',
      'crates/sphyrna-checkpoint/src/workspace_tree/unix.rs',
      'crates/sphyrna-checkpoint/src/worktrees.rs'
    ]
  },
  {
    seam: 'Git invocation',
    files: [
      'crates/sphyrna-checkpoint/src/folder_junction.rs',
      'crates/sphyrna-checkpoint/src/git_process.rs',
      'crates/sphyrna-checkpoint/src/git_read.rs',
      'crates/sphyrna-checkpoint/src/git_read/windows.rs',
      'crates/sphyrna-checkpoint/src/read_context.rs'
    ]
  },
  {
    seam: 'Path spelling and display',
    files: [
      'crates/sphyrna-checkpoint/src/path_spelling.rs',
      'crates/sphyrna-checkpoint/src/path_spelling/windows.rs',
      'crates/sphyrna-contracts/src/path_spelling.rs'
    ]
  },
  {
    seam: 'Private files',
    files: [
      'crates/sphyrna-engine/src/local_errors.rs',
      'crates/sphyrna-engine/src/provider_profiles.rs',
      'crates/sphyrna-engine/src/session_title.rs'
    ]
  },
  {
    seam: 'Open a link or an editor',
    files: ['apps/desktop/src-tauri/src/editor.rs', 'apps/desktop/src-tauri/src/external_link.rs']
  },
  { seam: 'Notifications and badge', files: ['apps/desktop/src-tauri/src/notifications.rs'] },
  { seam: 'Keep awake', files: ['apps/desktop/src-tauri/src/keep_awake.rs'] },
  {
    seam: 'Window: frame, material, close and quit, single instance',
    files: ['apps/desktop/src-tauri/src/window_appearance.rs', 'apps/desktop/src-tauri/src/window_close.rs']
  },
  {
    seam: 'Test drivers',
    files: [
      'apps/desktop/src-tauri/src/acceptance.rs',
      'crates/sphyrna-codex/src/bin/sphyrna-scripted-codex.rs',
      'crates/sphyrna-provider-test-support/src/bin/sphyrna-fake-provider.rs',
      'crates/sphyrna-provider-test-support/src/bin/sphyrna-scripted-claude.rs',
      'crates/sphyrna-provider-test-support/src/bin/sphyrna-scripted-opencode.rs',
      'crates/sphyrna-provider-test-support/src/liveness.rs',
      'crates/sphyrna-provider-test-support/src/staged_launch.rs',
      'crates/sphyrna-provider-test-support/src/staged_provider.rs'
    ]
  }
]

/** Production code that names a platform outside a seam today, and where it belongs. */
export const CONFINED_LATER = [
  {
    file: 'apps/desktop/src-tauri/src/main.rs',
    reason: 'wires the macOS menu, terminate routing and the Windows single-instance guard; belongs to the window seam'
  },
  {
    file: 'apps/desktop/src-tauri/src/attachment_commands.rs',
    reason: 'opens a selected attachment without blocking on Unix; belongs with pinned file access'
  },
  {
    file: 'crates/sphyrna-claude/src/runtime.rs',
    reason: 'a test module gated to macOS inside the adapter; belongs with the owned process tree tests'
  },
  {
    file: 'crates/sphyrna-engine/src/session_worktrees.rs',
    reason:
      'tells a draft that worktrees are unavailable off Unix, with a Windows test of it; belongs to pinned workspace access, as one answer of the checkpoint crate’s worktrees module'
  }
]

/**
 * Tests that run on one platform family only, grouped by why, with the Windows
 * phase slice that owes each group a run on Windows. Each group is what a
 * Windows run does not cover; a file leaves when its tests run on both.
 */
export const TESTS_OF_ONE_PLATFORM = [
  {
    reason:
      'the Windows twins of sphyrna-runtime’s macOS tests on real processes: Job Object ownership, launch gate, cleanup and reaping; which process holds a connection; process usage; sign-in with its two streams joined; npm detection and update through node.exe (W2)',
    files: [
      'crates/sphyrna-runtime/tests/windows_connection_owner.rs',
      'crates/sphyrna-runtime/tests/windows_owned_processes.rs',
      'crates/sphyrna-runtime/tests/windows_process_usage.rs',
      'crates/sphyrna-runtime/tests/windows_provider_installation.rs',
      'crates/sphyrna-runtime/tests/windows_sign_in.rs'
    ]
  },
  {
    reason: 'start a provider through owned provider processes, which only macOS implements (W2, W3)',
    files: [
      'crates/sphyrna-acp/tests/dropped_write.rs',
      'crates/sphyrna-acp/tests/launch_environment.rs',
      'crates/sphyrna-acp/tests/setting_update.rs',
      'crates/sphyrna-antigravity/tests/agent_endpoint.rs',
      'crates/sphyrna-antigravity/tests/engine_sessions.rs',
      'crates/sphyrna-antigravity/tests/process.rs',
      'crates/sphyrna-engine/src/provider_runtime_tests.rs',
      'crates/sphyrna-opencode/tests/agent_endpoint.rs',
      'crates/sphyrna-opencode/tests/engine_sessions.rs',
      'crates/sphyrna-opencode/tests/process.rs'
    ]
  },
  {
    reason: 'read the login shell’s PATH, a macOS mechanism with no Windows twin (W2 covers the Windows search)',
    files: ['crates/sphyrna-codex/tests/finder_path.rs']
  },
  {
    reason:
      'drive a scripted provider that is a POSIX shell script with mode bits, or read liveness and exit with POSIX signals; Windows needs native scripted peers (W3, W7)',
    files: [
      'crates/sphyrna-engine/src/continuation_tests.rs',
      'crates/sphyrna-engine/src/resource_usage_tests.rs',
      'crates/sphyrna-engine/tests/command_catalog.rs',
      'crates/sphyrna-engine/tests/process_lifecycle.rs',
      'crates/sphyrna-engine/tests/provider_registry.rs',
      'crates/sphyrna-engine/tests/provider_sign_in.rs',
      'crates/sphyrna-engine/tests/provider_updates.rs'
    ]
  },
  {
    reason:
      'a few tests whose shell-script provider does what no Windows provider does: a re-pointed symlink to a rewritten script, a job-controlled background holder of its output, a trapped SIGTERM; the rest of each file runs on both',
    files: ['crates/sphyrna-claude/tests/engine_sessions.rs', 'crates/sphyrna-claude/tests/process.rs']
  },
  {
    reason:
      'a few Codex tests that cannot hold on Windows or wait on an open Windows defect: provider work outliving a crashed host (the Job Object ends it with the host), the macOS runtime record written before and after the spawn, a symlink substituted for the provider home, the verbatim workspace path Codex is given, and the start failure reported for a missing executable; the rest of each file runs on both',
    files: [
      'crates/sphyrna-codex/tests/admission_checks.rs',
      'crates/sphyrna-codex/tests/automatic_checks.rs',
      'crates/sphyrna-codex/tests/runtime_ownership.rs',
      'crates/sphyrna-codex/tests/work_modes.rs'
    ]
  },
  {
    reason:
      'swap the Codex the search finds by re-pointing a symlink, which Windows lets a test create only with a privilege it cannot count on, and hold its catalog in a Python proxy',
    files: ['crates/sphyrna-codex/tests/discovery_lifecycle.rs']
  },
  {
    reason:
      'exercise worktrees, branch switching or a checkpoint published into the repository, which Windows does not have yet (W4)',
    files: [
      'crates/sphyrna-checkpoint/tests/branches.rs',
      'crates/sphyrna-checkpoint/tests/real_git.rs',
      'crates/sphyrna-checkpoint/tests/worktrees.rs',
      'crates/sphyrna-engine/src/branches.rs',
      'crates/sphyrna-engine/tests/session_worktrees.rs'
    ]
  },
  {
    reason:
      'a few Turn Changes cases Windows cannot make (an executable bit, a symbolic link to a file, a folder made unreadable by its mode bits) or does not have yet (a branch switch), a junction standing in for a folder link, and the Windows cases: line endings converted at checkout, junctions, paths over 260 characters, a file held without sharing; the rest runs on both',
    files: ['crates/sphyrna-checkpoint/tests/turn_checkpoints.rs', 'crates/sphyrna-engine/tests/turn_changes.rs']
  },
  {
    reason:
      'a few workspace Changes fixtures Windows cannot make (a symbolic link, mode bits, a FIFO, a search-only folder, names with a tab, star, quote or colon, which get Windows stand-ins), and the Windows cases: line endings converted at checkout, the LFS filter Git for Windows defines system-wide, a global filter that must not run, junctions Git enters as folders, paths over 260 characters; the rest runs on both',
    files: [
      'crates/sphyrna-checkpoint/tests/junction/mod.rs',
      'crates/sphyrna-checkpoint/tests/windows_global_filters.rs',
      'crates/sphyrna-checkpoint/tests/windows_working_changes.rs',
      'crates/sphyrna-checkpoint/tests/working_changes.rs'
    ]
  },
  {
    reason:
      'a few Files browser fixtures Windows cannot make: a FIFO, a colon in a file name, and a symbolic link to a file, which needs a privilege (a junction stands in for a folder link); the rest of the file runs on both',
    files: ['crates/sphyrna-engine/tests/workspace_files.rs']
  },
  {
    reason:
      'the paging measurement reads peak memory with getrusage, which only Unix has; process usage reports no peak on any platform, so Windows prints none',
    files: ['crates/sphyrna-engine/src/history_paging_tests.rs']
  },
  {
    reason:
      'a fixture of POSIX absolute paths, which Windows does not count as absolute; needs drive paths (W3, path spelling)',
    files: ['crates/sphyrna-codex/src/command_action.rs']
  },
  {
    reason:
      'delete a workspace while its provider runs in it; Windows keeps a process’s working folder in use, so it cannot vanish under a live runtime (W4, probe P10)',
    files: ['crates/sphyrna-engine/tests/queue_questions.rs']
  },
  {
    reason:
      'an open Windows defect: a refusal closes the connection with the request body unread, Windows resets it and the client loses the answer (W3)',
    files: ['crates/sphyrna-agent-endpoint/tests/endpoint.rs']
  }
]
