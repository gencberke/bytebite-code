# Uncommitted changes

Status: agreed

[D-109](../decisions.md#d-109-edits-fold-in-the-chat-and-files-shows-uncommitted-work) places them in Files. [Workspace files](workspace-files.md) owns
the panel and the reader around them. This spec owns the Git read, what it shows
and comments on lines.

## Purpose and boundary

Read the current uncommitted state of the selected Session's workspace from
native Git. Include external edits, staged/unstaged tracked paths and ordinary
nonignored untracked files. Do not attribute edits to a provider or Turn. No
checkpoint, staging, initialization, commit, branch or ref operation is added.

The engine resolves the workspace from Session identity. The app selects a
Session ID and the whole list or one path. The query runs outside the engine
state lock and verifies the Session/epoch/workspace binding before returning.
Rust generates the wire types.
The existing checkpoint library supplies the Git boundary; capture is never used.
The saved workspace path names a canonical directory. A redirected saved path
is unavailable for Changes, and a non-directory path is rejected before the
Git read. Workspace and repository directory access does not follow symlinks
while opening the resolved path.

## Read semantics

- Name each path once and compare the working tree with the last commit. Say
  whether a path is staged, partly staged or not staged. A path whose index
  differs while its file equals the last commit has no line changes. Without a
  commit the comparison is with an empty tree. The layered read, which keeps
  staged and unstaged apart, stays for the earlier desktop.
- Each row describes exactly its own repository path. When a file is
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

## In Files

- **Changed N** beside the search narrows Files to this list, and back. It shows
  once Git has answered, and not in a folder without Git. The Changes shortcut,
  New tab's Changes row and Session details open Files narrowed.
- Files stand under their folder, the workspace root last. A row has its name,
  known line counts and **A**, **M** or **D**; a deleted name is struck through.
  Its tooltip has the path and the staged state. Untracked files are **A**.
- The end of the list totals the files and lines. A cut list says so and gives a
  lower bound. Unknown counts are left out, never shown or spoken as zero.
- Up, Down, Home, End and Enter work in the list, and the search filters it. A
  row opens the file with its changes shown.
- Loading, clean, no Git, unavailable and failed are distinct. A failed refresh
  keeps the last list and names the error.

The list is read when Files or New tab opens, on Refresh, after settled work in
the workspace and on window focus. Focus keeps an answer younger than ten
seconds. It is read apart from folders, so a slow query does not hold up the
tree. Nothing is read for a hidden panel or window. External edits are not
watched.

## In an open file

- The header counts the file's added and removed lines. Pressing the counts
  shows or hides them in place: added lines tinted and removed ones where they
  were. From Markdown's reading view this leads to the source.
- A deleted file opens as its removed lines.
- The file's own change is read after the file, at most one path at a time, and
  again when the file is checked. A part of a large file, a binary file and a
  file above the patch limit show no changed lines.
- File actions has **Copy diff**, which copies the complete patch with standard
  Git `a/` and `b/` prefixes, and **Next changed file**.

Configured clean/process filters make the read unavailable: on macOS any
definition, including an unused global one; on Windows a definition in the
repository's own config, or one in system or global config that a listed path's
attributes request. Normal Session work remains usable. A platform that cannot
read changes yet says so (see [platforms](../platforms.md)).

## Selected verification

Disposable Git integration: staged/unstaged/mixed/net-cancellation, recreated
staged deletion, untracked/ignored/force-tracked ignored, deletion, unborn,
nested scope, binary/symlink/conflict/limits and clean-filter side-effect refusal
(including filters from includes and per-worktree config). Config changed after
the private context is prepared reaches no reader. SHA-256 and reftable
repositories read in linked and unborn worktrees.
Compare index, HEAD/refs and workspace bytes before/after. Verify bounded process
timeout/cleanup. Source tests cover stale selection/epoch, overlapping refresh,
settlement during a read, failure/retry and close. Native acceptance narrows
Files, opens a file from the list, comments on its lines, edits the workspace
outside the app and stages a file.

## Acceptance

Compare staged, partly staged and untracked files against `git diff HEAD`. Fail a read, retry and verify Files stays bound to the selected workspace.

## Line comments

A comment belongs to lines of an open file, changed or not, and goes into the
message draft ([GEN-50](https://linear.app/gencberke/issue/GEN-50)). Nothing is
sent by adding it. An archived Session and a part of a file without lines take
none.

- "+" at a line, hovered, comments on it. Pressing a line number selects the
  line, and dragging or Shift extends the selection. With the keyboard, the
  arrow keys move, Shift extends, Enter comments and Escape clears. The copy
  shortcut copies the selected lines.
- The editor stands under the last line and holds the lines it opened on. When
  the file is read again it follows them, and says when they no longer read the
  same. Cancel discards only the unadded comment. Escape closes an empty one and
  otherwise returns to the lines. Add, or the platform
  modifier with Enter, appends the frozen lines and the note to this Session's
  draft. One comment is written at a time, and another line takes over its text.
  It waits while the user is in another file or Session.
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
