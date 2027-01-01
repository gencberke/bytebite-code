# Git capture foundation

Status: agreed

## Purpose

Capture a Git worktree for comparison. [Turn changes](turn-changes.md) owns capture timing. The [list of uncommitted files](workspace-changes.md) reads current Git state independently. Restoring files is outside this contract.

The [inventory](../reference/t3code-inventory.md) and D-43 separate capture from the panel. E4 in the [original plan](../archive/mock-first-m1-run.md) records the historical scope.

## Mechanism

- Discovery reports the Git worktree root, or that an existing directory is not
  in a repository. Bare repositories, inaccessible paths and Git command errors
  are errors. A workspace nested below the worktree root is detectable, but all
  checkpoint operations refuse it rather than reading outside the chosen folder.
- The caller chooses whether to respect Git's standard excludes or include
  ignored files. Tracked files remain included even if an ignore rule matches.
  The library supplies no default and does not choose when a baseline is taken.
- A capture reads the selected, materialized working-tree files and symlink
  targets, not staged versions. It includes unstaged and untracked content,
  including content that predated the capture. Regular-file bytes are hashed
  without Git clean filters or line-ending conversions. On a checkout that
  converts line endings, files therefore differ from their index blobs and
  each capture hashes them. An exact LF-to-CRLF expansion of tracked text
  at the same path and mode uses the byte budget but does not consume a
  changed-path slot. A Turn compares raw checkpoint bytes, so an untouched
  file never appears and a line-ending edit remains visible. Symbolic links, and on Windows junctions and
  mount points, are recorded as links and are not followed. Selected paths use the physical
  spelling of their directory entries, so an unstaged case-only rename is
  represented even on a case-insensitive filesystem. Ambiguous physical
  spelling fails capture. Empty files and executable modes are represented;
  Git does not represent empty directories.
- On macOS and Linux a Turn checkpoint does not read a tracked file again
  that an earlier one read in full and found equal to its indexed blob byte
  for byte, while the blob, the mode and all metadata are unchanged. The
  metadata includes the change time, which every write sets and a program
  cannot set back, so a same-size edit with a restored modification time is
  read. A file changed in the last seconds before a capture is never recorded,
  because a second edit in the same clock tick would leave no trace. Git's own
  index is not trusted for this: it calls a file clean after a filter or a
  line-ending conversion. The record is kept per worktree in the app's
  checkpoint store, bound to the repository identity, and ignored when it is
  damaged. A capture that hits a limit keeps what it compared, so the next one
  continues. File systems without a dependable change time (network, FAT) and
  Windows read every file. A write through a shared memory mapping becomes
  visible only when the system updates the file's times.
- Discovery binds the workspace, worktree Git directory, common Git directory,
  object directory, reference directory and Git directory markers to their
  observed identities. Operations fail if these mappings change. Capture uses
  pinned directory descriptors and does not follow symlinks in the destination
  object buckets or checkpoint reference namespace. Loading a reference also
  checks its loose namespace and packed-refs file for symlink redirection.
- A private temporary Git index and object directory create a tree and its
  objects. Capture publishes loose objects and a unique hidden
  `refs/bytebite-code/checkpoints/` loose ref pointing directly to that tree, using
  Git-compatible reference locking and no-replace publication. It does not
  change the user's branch, HEAD, index or workspace files. Git hooks, external
  diff commands, text conversion and replacement objects are disabled for
  these operations. A reference can be reopened, including after packing, and
  two checkpoints from the same workspace can be compared as a Git patch,
  including binary patches. An empty patch means those trees match; an error is
  not an empty patch.
- Unmerged indexes, Git submodules, selected nested repositories, selected
  non-file entries and unsafe workspace paths fail explicitly. One directory
  walk that follows no symlink selects the untracked entries and finds special
  files and nested repositories. Git does not list untracked files; it is only
  asked which entries its ignore rules exclude, when the caller respects them.
  On macOS a decomposed name is asked about in the composed form Git itself
  matches when `core.precomposeunicode` is on; captured paths keep the spelling
  on disk. The walk enters ignored directories that contain force-tracked files
  so a selected nested repository cannot be hidden by an ignore rule. Nested
  `.git` marker lookup follows the filesystem's case rules without following
  symlinks. A Git warning about ignore rules, unreadable entry or failed command fails capture. A
  detected file mutation during reading fails capture. Git objects already
  published by a failed capture may remain unreachable. If cleanup fails after
  publication, the error identifies the reference that may remain. No automatic
  object or ref deletion is implemented.

## Scope and limitations

This is not an atomic filesystem snapshot: another process or the user can edit
the workspace while files are enumerated or read, and not every race can be
detected. Directory identity checks and pinned publication avoid the tested
redirections, but this is not a security boundary against arbitrary concurrent
changes inside Git metadata. Git may read object-store alternates or follow
symlinks within existing object storage while loading or comparing trees;
repository metadata must be trusted. Before connecting it, the journey must
define coordination and how to report uncertainty; one active provider Turn
per workspace does not prevent other writers. Turn checkpoints are available on macOS, Windows and Linux.
Publishing checkpoints into the repository requires a Unix host. The library
requires a Git executable that supports `rev-parse --show-ref-format` and the
`files` reference backend. Reftable and older Git versions without that query
are refused. Capture also refuses repositories configured with non-default
`core.sharedRepository` permissions effective in the selected worktree; the
direct publication path does not yet implement Git's shared-permission policy.
Sparse or otherwise unmaterialized entries are not reconstructed; external
repositories and submodule contents are not captured. The patch is currently
returned in memory, and publishing a checkpoint invokes a Git process per file.
A Turn checkpoint that reuses earlier comparisons starts about eight Git
processes, whatever the number of files. Large-file, workspace-size, latency
and storage limits have not been established.

A caller must retain the chosen ignore policy and checkpoint identities with its
own durable state. Comparing captures made with different policies can show
ignored files as added or removed; the ref itself does not record that policy.
The caller must also coordinate Git refs and its database, detect missing or
changed refs on recovery, and expose capture failure. This mechanism has not
been tested as an atomic transaction with SQLite or against real providers.

## Choices for owner review

- **Baseline and attribution:** recommend comparing a capture immediately
  before work with one after work, describing the result as workspace changes
  rather than claiming every change was agent-authored. Alternatives include a
  branch-based baseline or a separate presentation of pre-existing changes.
  The caller can choose another baseline without rewriting captured trees.
- **Ignored files:** recommend respecting Git excludes for ordinary diffs, with
  explicit explanation that omitted files cannot be reconstructed. Alternatives
  include capturing all ignored files or an allowlist. The caller can change the
  policy for future captures; omitted earlier data cannot be recovered from them.
- **Retention:** recommend settling storage budgets and recovery needs before
  connecting this library. Indefinite refs, a bounded retention window and
  user-controlled cleanup remain alternatives. Removing a ref can make a past
  checkpoint unrecoverable; no retention or pruning behavior is selected here.
- **Workspace scope and ref form:** recommend refusing nested workspaces until
  subtree attribution is specified. A path-scoped capture is an alternative.
  Direct tree refs avoid creating synthetic commits; commit refs with metadata
  are an alternative and would require an explicit representation migration.

Real Git checks use disposable repositories and cover branch/index preservation,
tracked and untracked changes, ignored-file choices, text, binary and empty
files, linked worktrees, failures, Git replacement refs, repository and metadata
substitution, case-only renames and nested markers on a case-insensitive
filesystem, distinct names on a case-sensitive filesystem, and packed-ref
recovery. Native integration, production workspace cost, cross-system recovery
and owner acceptance are open.

## Acceptance

Compare snapshots before and after editing an untracked file. Check that the user index is untouched and a nested workspace is refused.
