# Git capture foundation

D-43 scope update, 2026-11-14: retain this standalone capture foundation; it is
not the required data source for the first Changes view. That view reads current
uncommitted workspace state without checkpoint/index/ref writes. Per-Turn
diff/checkpoint-comparison UI and detailed Git/branch work are later. A separate
current-workspace query/spec must define staged/unstaged, untracked and failure
semantics before connection; the mechanics below are preserved, not reassigned.

Status: draft; E4 is a provisional, standalone library. It is not connected to
Turn settlement, application history, the Changes panel or Revert. It does not
establish owner acceptance or a complete checkpoint policy. The assigned scope
is C1/C2 in the [inventory](../reference/t3code-inventory.md) and E4 in the
[mock-first plan](../archive/mock-first-m1-run.md).

D-42 update, 2026-11-14: the [recovery plan](../archive/architecture-recovery-2026-11-15.md)
owns current sequencing. Links to the former mock-first assignment below retain
historical scope/evidence only, not current execution or acceptance authority.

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
  without Git clean filters or line-ending conversions. Symbolic links are
  recorded as links and are not followed. Selected paths use the physical
  spelling of their directory entries, so an unstaged case-only rename is
  represented even on a case-insensitive filesystem. Ambiguous physical
  spelling fails capture. Empty files and executable modes are represented;
  Git does not represent empty directories.
- Discovery binds the workspace, worktree Git directory, common Git directory,
  object directory, reference directory and Git directory markers to their
  observed identities. Operations fail if these mappings change. Capture uses
  pinned directory descriptors and does not follow symlinks in the destination
  object buckets or checkpoint reference namespace. Loading a reference also
  checks its loose namespace and packed-refs file for symlink redirection.
- A private temporary Git index and object directory create a tree and its
  objects. Capture publishes loose objects and a unique hidden
  `refs/sphyrna/checkpoints/` loose ref pointing directly to that tree, using
  Git-compatible reference locking and no-replace publication. It does not
  change the user's branch, HEAD, index or workspace files. Git hooks, external
  diff commands, text conversion and replacement objects are disabled for
  these operations. A reference can be reopened, including after packing, and
  two checkpoints from the same workspace can be compared as a Git patch,
  including binary patches. An empty patch means those trees match; an error is
  not an empty patch.
- Unmerged indexes, Git submodules, selected nested repositories, selected
  non-file entries and unsafe workspace paths fail explicitly. A separate
  no-symlink-follow directory scan detects special files that Git omits from
  its listing, while respecting the caller's choice of ignored files. It also
  inspects ignored directories that contain force-tracked files so a selected
  nested repository cannot be hidden by an ignore rule. Nested `.git` marker
  lookup follows the filesystem's case rules without following symlinks. A Git
  enumeration warning, unreadable entry or failed command fails capture. A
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
per workspace does not prevent other writers. The library requires a Unix host
and a Git executable that supports `rev-parse --show-ref-format` and the
`files` reference backend. Reftable and older Git versions without that query
are refused. Capture also refuses repositories configured with non-default
`core.sharedRepository` permissions effective in the selected worktree; the
direct publication path does not yet implement Git's shared-permission policy.
Sparse or otherwise unmaterialized entries are not reconstructed; external
repositories and submodule contents are not captured. The patch is currently
returned in memory, and capturing invokes a Git process per file and ignore
checks for directories. Large-file, workspace-size, latency and storage limits
have not been established.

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
