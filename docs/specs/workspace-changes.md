# Current workspace Changes

Status: agreed

[D-109](../decisions.md#d-109-edits-fold-in-the-chat-and-files-shows-uncommitted-work)
moves this view into Files. Until that is built, this describes the app.

For the D-43 query and panel, the owner accepted the
scoped behavior and appearance on 2026-11-15
([GEN-12](https://linear.app/gencberke/issue/GEN-12)). The redesigned Changes
fixture/app pairs were approved on 2026-11-20
([GEN-130](https://linear.app/gencberke/issue/GEN-130)). Actual screen-reader
speech was outside the recorded verification. The
[journey record](../journeys.md#a3-current-uncommitted-workspace-changes)
retains the initial verification.

## Purpose and boundary

Read the current uncommitted state of the selected Session's workspace from
native Git. Include external edits, staged/unstaged tracked paths and ordinary
nonignored untracked files. Do not attribute edits to a provider or Turn. No
checkpoint, staging, initialization, commit, branch or ref operation is added.

The engine resolves the workspace from Session identity. The renderer selects a
Session ID and whether it needs patch bodies. The query runs outside the engine
state lock and verifies the Session/epoch/workspace binding before returning.
Rust generates the wire types.
The existing checkpoint library supplies the Git boundary; capture is never used.
The saved workspace path names a canonical directory. A redirected saved path
is unavailable for Changes, and a non-directory path is rejected before the
Git read. Workspace and repository directory access does not follow symlinks
while opening the resolved path.

## Read semantics

- Keep staged and unstaged comparisons separate, with stable layer+path identity
  and visible compact labels. HEAD=A/index=B/worktree=A remains two changes.
  A staged deletion and a recreated untracked file also remain separate entries.
- Each row describes exactly its own repository path and layer. When a file is
  replaced by a directory or vice versa, each descendant has its own row. A
  tracked file changing to or from a symlink keeps both Git patch sections in
  the same row. Its counts include the lines removed and added in those sections.
- Read the selected folder only, including a folder nested within a repository.
  Renames are represented as deletion/addition in this initial view.
- Git without an initial commit is supported. No Git, missing workspace, query
  error and a clean repository are distinct states.
- Binary/non-UTF-8 content, unresolved conflicts, unsupported file types and
  preview limits are explicit; none means an empty successful line diff.
  Symlink previews describe the link target string, never its target file.
- Do not recurse into submodule worktree contents; changed Git links are marked
  unavailable. Configured nonempty clean/process filters are unsupported in this
  first strictly read-only boundary, before status/diff can execute them.
- Status, diff and object reads run in a private Git context prepared once per
  read. Its config holds only the validated repository format and a fixed list
  of read settings copied from the effective configuration: line endings, file
  modes, case and Unicode handling, ignore and attribute files, diff prefixes,
  context and algorithm, and per-driver binary and hunk-header patterns.
  Global and system config are off; includes, filter and diff-driver commands
  and per-worktree config files are never loaded. A configuration change during
  a refresh therefore cannot reach a reader. HEAD and the index come from the
  worktree's own Git directory; refs, repository attributes/excludes and objects
  from the repository. Discovery and the configuration read run in the user's
  own Git context, keeping protected `safe.directory` discovery. A repository
  format other than version 0, or version 1 with the object-format, ref-storage
  and read-neutral extensions, is unavailable; so is a Git that still loads
  global or system config in the private context.
- Disable optional index refresh/locks, fsmonitor, hooks, replacement refs,
  external diff/textconv and lazy object fetching. Preserve index bytes, HEAD,
  refs and workspace files. Do not execute configured conversion commands.
- Bound enumeration/output/time: first 200 entries, 1 MiB per compared file/blob,
  256 KiB per patch, 2 MiB total patch data and a 15-second query deadline
  (at most five seconds per subprocess). A larger list is marked partial;
  omitted or oversized bodies are never rendered/copied as complete patches.
  Keep at most the first 1 MiB of status output. On overflow use only
  complete records and mark the list partial. Drain the remaining output
  under the same deadline. A timeout, failed command, diagnostic or malformed
  retained record still fails the read.
- This is a best-effort current read, not an atomic workspace snapshot. Detect
  changed path/repository identity and file mutations observed during reading;
  report failure rather than a false clean result.
  Git status records no working-tree identity, so a tracked-file edit during
  `git diff` can leave the before and after listings identical. The read
  therefore compares each unstaged file's no-follow metadata (device, inode,
  size, modification and change times, mode) before and after its diff and
  reports the same failure when it differs. Edits outside a file's own diff
  window are not torn reads: the result shows that file's earlier or later
  content.

## Application and UI

A per-Session cache is independent of history. Opening the side panel,
entering Changes from its tool list, Refresh (in Changes or Files), relevant
terminal work and window focus trigger a read. The tool list requests counts and availability without patch bodies.
The same size, encoding and preview rules determine which counts it can show.
Opening Changes requests current patch bodies. If a full read is in flight it
serves both views. If a counts read is in flight and Changes is still open when
it finishes, its result serves the panel when no file has a patch to show.
Otherwise the source follows it with one full read. Coalesce
overlapping refreshes with one trailing read per Session. During a refresh, keep
the last result for the same Session and workspace visible, with Refresh busy,
so open diffs keep their position. A failed refresh shows the error.

Each Session keeps its last result, up to eight Sessions, and has at most one
read in flight; at most two reads run at once across Sessions. Switching to a
Session shows its kept result, revalidated when it is ten seconds old or more,
known to be out of date, or failed (T3 Code's live-refresh floor). Another
Session's read never blocks the selected one beyond that shared limit. Its late
reply is kept for that Session and never replaces the one shown. Settled work or
a branch switch in a Session that is not shown marks its kept result out of
date. Workspace replacement, removal, resync/epoch replacement, closing every
reader and disposal clear the affected results and fence stale responses. A read
with no reply 17 seconds after it starts, two more than the engine's deadline,
ends in an error with Retry. A Session outside the active list, such as an
archived one opened to read, uses the binding in the engine's reply.

The real Changes panel has no Turn scope, checkpoint notice, Initialize Git or
Revert action. Preserve file disclosure/counts and line wrapping, with real
Pierre bodies and exact copy of complete raw patches. Both the display and
the clipboard use standard Git `a/` and `b/` prefixes, including in
repositories that customize or omit them. New-file patches
include Git file-mode headers, preserving executable permission and symlink
type when applied. Duplicate layer entries
must have independent identities and the file count counts unique paths.
A truncated list shows a lower bound on the number of distinct files in
Changes, its tab, Open and the Session inspector.
Omit the aggregate line count when some entries have unknown/limited counts.
Unavailable file counts are also omitted from the disclosure's accessible text;
unknown counts must not be announced as zero.
Loading, clean, no Git, unavailable, error/retry and partial/binary/large/conflict
states use the existing composites and tokens. A platform that cannot read
changes yet says so in the no-Git presentation, without Retry
(`PlatformUnavailable`; see [platforms](../platforms.md)).

External changes are revalidated on request, on reopen, on a Session switch and
when the window regains focus while a panel or the inspector reads Changes, at
most once per ten seconds for focus and switches, rather than continuously
watched or polled. Configured clean/process filters make this first preview unavailable:
on macOS any definition, including an unused global one; on Windows a
definition in the repository's own config, or one in system or global config
that a listed path's attributes request. The private context defines no
filter, so none ever runs. Normal Session work remains usable. Very
large files/patches are listed without a line body or Copy action. These are
explicit initial limits, not complete Git UI support.

## Selected verification

Disposable Git integration: staged/unstaged/mixed/net-cancellation, recreated
staged deletion, untracked/ignored/force-tracked ignored, deletion, unborn,
nested scope, binary/symlink/conflict/limits and clean-filter side-effect refusal
(including filters from includes and per-worktree config). Config changed after
the private context is prepared reaches no reader. SHA-256 and reftable
repositories read in linked and unborn worktrees.
Compare index, HEAD/refs and workspace bytes before/after. Verify bounded process
timeout/cleanup. Source tests cover stale selection/epoch, overlapping refresh,
settlement during a read, failure/retry and close. Native acceptance opens the
actual panel, refreshes external edits, observes settled provider work, navigates/
restarts, checks copy and honest failure states; independent images compare the
supported light/dark/narrow states with fixtures.

## Acceptance

Compare staged, unstaged and untracked entries against Git. Fail a read, retry and verify the panel stays bound to the selected workspace.

## Diff line comments

The [GEN-50](https://linear.app/gencberke/issue/GEN-50) extension is pending
owner review. D-43 still governs which changes exist. Use a displayed patch
in the selected Session's Changes panel. Binary, unavailable and unloaded
patches have no selectable lines. The read-only Turn receipt stays separate.

- Select a line or contiguous displayed range and use the gutter action. The
  file heading also offers a keyboard route by section, side and line number.
  Use the old number for removals, new for additions and context. Normalize
  upward selection to display order. Across gaps include a hunk header for
  each part, never unshown lines. Reject missing and ambiguous coordinates.
- Preview the relative path, Git layer, range and selected lines. The editor
  holds the patch it opened and warns when Changes no longer matches. Cancel
  and Escape discard only the unadded comment. Add to draft or the platform
  modifier with Enter appends the frozen excerpt and note to this Session.
  Neither action sends. Do not retarget on Session change or while editing a
  queued message. No file write or extra read supplies subsequent context.
- Keep comments with the draft across reload. Preview and remove individually.
  The note has a 16,000 character limit and the excerpt a 32,000 character
  limit in UTF-16 code units. A storage refusal keeps the editor open or
  leaves the draft intact and blocks dispatch if retry identity cannot be saved.
- A comment alone can be sent. Send, Queue and eligible Steer include an
  ordinary, readable fenced block per comment after the draft, in draft order.
  The fence exceeds embedded backtick runs. Sent history and queued editing
  show this text. Preserve existing file and Skill rules. A lost response is
  retried only on request with the same command, target, text and attachment
  IDs, even after renderer reload. A restart may have reclaimed unsent files.
  If a restored attempt is refused, retain its attachment intent and show
  how to reattach or edit. Block repeat submission until the draft changes,
  even across reload. Never silently omit those files.
  Editing the draft invalidates the old retry. Do not add attachments during
  dispatch. Repeated Enter during focus transfer cannot submit the message.

Reference at T3 Code `bbdc7dca` in `apps/web/src` includes
`components/diffs/AnnotatableCodeView.tsx`, `DiffCommentAnnotation.tsx`,
`commentSubmitShortcut.ts`, `reviewCommentContext.ts` and
`lib/composerContextRecords.ts`. The proposed dialog keeps the editor outside
virtualized rows. The proposed readable sent text and draft pill differ from
T3's persisted inline annotations and separate context representation.
