# Workspace files

Status: agreed

Source: [GEN-253](https://linear.app/gencberke/issue/GEN-253),
[GEN-85](https://linear.app/gencberke/issue/GEN-85),
[D-45](../decisions.md#d-45-project-file-tree-and-composer-file-mentions-are-both-m3),
[D-50](../decisions.md#d-50-t3-code-is-the-default-for-unspecified-behavior),
[D-62 and its 2026-11-24 amendment](../decisions.md#d-62-daily-one-session-work-is-consolidated-before-m2),
[consolidation, part 6](../archive/pre-m2-chat-runtime-panel-2026-12-07.md#scope), and
[the file tree and viewer findings](../reference/runtime-lifetime-and-right-panel-findings.md#file-tree-and-file-viewer).
[D-109](../decisions.md#d-109-edits-fold-in-the-chat-and-files-shows-uncommitted-work) owns uncommitted work in Files and the view
of each file type. The [checkpoint](../design/ui-implementation-checkpoint.md#surface-references)
pins the drawings.

Upstream reference (read-only): T3 Code at
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`. Paths and observed defaults are
listed under [Differences from the reference](#differences-from-the-reference).
The owner accepted the recommended direction in the shared Files review.
The [viewer and editor follow-up](https://linear.app/gencberke/issue/GEN-253)
tracks verification of the large-preview limits and installed editor positioning.

## Purpose

Browse and read files beside the conversation in a saved Session. The native
app reuses a [preview tab](#preview-tab-and-open-files) until the file is
kept. Files can narrow to
[uncommitted work](workspace-changes.md). A conversation file link
opens at its position in the side panel by default, and the user can send the
file to their chosen external editor. The composer also offers relative file and folder links in an editable draft
([GEN-48](https://linear.app/gencberke/issue/GEN-48)). File editing, standalone
workspace search, richer inline references and watching remain outside this scope.

A conversation file link goes to the side panel unless the File links
setting chooses the editor. The settings reader
migrates saved visibility and tool selection into per-Session tabs.
[Panel tab state](../../apps/desktop/src/components/side-panel/side-panels.ts),
[saved panel state](../../apps/desktop/src/real-source/side-panel-source.ts),
[conversation file links](../../apps/desktop/src/components/session-timeline/chat-markdown.tsx).

### Session-created files

The separate list in [R5](../reference/t3code-inventory.md) is deferred
under its reliability condition ([GEN-86](https://linear.app/gencberke/issue/GEN-86)).
At `efce959f`, an OpenCode write without a permission diff supplies the
new body but no prior text. [The adapter](../../crates/bytebite-code-opencode/src/turn.rs)
sets `oldText` to null. [ACP](../../crates/bytebite-code-acp/src/tool_item.rs)
then presents an addition even if the operation replaced an existing file.
In the other direction a shell command can create files without any
structured file-change rows. This affects command receipts from Codex,
Claude Code and ACP.

Even a new path in a [Turn comparison](turn-changes.md) may belong to a
concurrent Session or an external editor. Files and Changes can show that
path, but neither can claim that this Session created it. Revisit the list
when the provider can identify creations separately from overwrites and
attribute them to this Session.

## Entities

| Entity | Identity, ownership and lifecycle |
| --- | --- |
| Side panel | One per Session. Holds visibility, an ordered tab set and the current tab. It is independent of the window bar's Session tabs and the provider runtime. |
| Tab | Files is a singleton and remembers whether it is narrowed to uncommitted work. A file tab represents a normalized path from that Session's workspace, with an optional one-based line or inclusive line range. Position is an instruction to reveal the source and does not identify a second tab. The Open page appears as **New tab**. |
| Files tree | Rooted at the Session's saved workspace, whether a Project's root, a worktree, a managed workspace or a non-Git folder. A row refers to a workspace-relative path and kind. Each folder has its own expansion, loading, page and error state. Focus and selected file are distinct. |
| File preview | In-memory data for a particular tab, workspace binding and file revision. Its states include loading, text (complete or limited), Markdown read or source, image, binary, missing, outside the workspace, and error. |
| File-link destination | A committed General setting, independent of the editor choice. **Open file links in** defaults to **Side panel**; the other option is **Preferred editor**, paired with a separate **Preferred editor** selector. |

## States and transitions

### Composer file mentions

The reference at the revision above is T3 Code's `apps/web/src/composer-logic.ts`,
`apps/web/src/components/chat/{ChatComposer.tsx,useComposerMenuItems.ts}`,
`apps/web/src/state/queries.ts`, `packages/shared/src/composerTrigger.ts`
and `apps/server/src/workspace/WorkspaceEntries.test.ts`. The
[composer fixtures](../../apps/desktop/src/components/composer/composer.fixture.tsx)
named `fileMentions*` are pending design review.

- At the start of the message or after whitespace, `@` opens the workspace
  list. Query up to the caret. An email address and a text selection do not
  open it. Show the basename with its parent folder to distinguish duplicates.
  Offer up to 80 case-insensitive matches, preferring an exact name or path,
  then a name prefix, then other name and relative path matches.
- Keep focus in the message. Up and Down wrap. Click, Enter or Tab chooses
  the highlighted row. Escape dismisses before cancelling an edit or stopping
  work. Shift+Enter still inserts a line break. Without a selected row Enter
  keeps its ordinary meaning. No workspace, loading, no matches, partial
  results and a failed read are distinct. On failure the arrow keys reach
  Retry. Leaving and re-entering the trigger requests a fresh list.
- Replace only the trigger through the caret and one immediately following
  space if present. Insert a Markdown link plus one space. The label is the
  basename with brackets and backslashes escaped. The destination is the
  literal workspace-relative path, encoded once, including spaces, percent
  signs, parentheses, hash signs, question marks and literal colons. For
  example, `docs/My #1.md` has label `My #1.md` and destination `docs/My%20%231.md`.
  The caret lands after the space. The user can edit the result normally.
- Only the chosen text enters the existing draft, queue, history and provider
  prompt. No file bytes, extra attachment, provider request or permission
  grant accompanies selection. A later rename does not rewrite the prompt.

The engine resolves a saved Session's own workspace or New session's current
launch folder (otherwise the draft workspace). The expected folder only
checks that binding. Reject another folder, an unavailable target or a binding
change during a read. Discard previous results immediately on target change.
Read names only under the same guarded, time-limited workspace access as Files.
Skip links, special files, Git metadata, names containing line breaks and
paths ignored by repository-local Git rules. Refuse the list when the Git
root's ignore classification fails. Detect Git at the bound workspace root
only. Never walk up to a parent repository for rules. Offer a nested repository
as a folder and skip its contents because the outer rules do not cover it.
The names snapshot lasts for one menu opening. Bound traversal to 50,000
entries and 4 MiB of paths. Expose partial coverage for skipped or unreadable
subtrees, size limits and later classification failures. An unverified Git
batch contributes no names. Keep earlier verified batches only while the
workspace and Git binding still match. No working-tree status scan is needed.

### Side panel

| State and trigger | Result |
| --- | --- |
| First visit or window-bar panel button | A Session starts with the panel closed. Toggling it reopens the current tab, or the Open page when there are no tabs. Closing the panel retains its tabs and current choice and returns focus to its window-bar control if focus was inside. |
| `+` or a visible panel with no content tabs | Show the Open page with Files, Subagents and [Side chat](side-chat.md) for an active Session. Show the workspace name for Files. How the page is consumed and what closing the last tab does are in [Reviewed defaults](#reviewed-defaults). |
| Choose Files, or open Changes from Session details | Open or activate Files, whole for Files and narrowed for Changes. Opening a new content tab appends it unless it replaces the Open page. Counts have the semantics of [Changes](workspace-changes.md). |
| Activate a file in the tree, choose an uncommitted file, or follow a conversation file link routed to the side panel | Show the panel and activate the file tab. Open it at the requested position. Keep Files in the strip. A new position for an existing tab issues a fresh reveal even when the line is the same. Without a position, a new tab starts at the top and an existing tab keeps its reading anchor. An uncommitted file opens with its changes shown. In the native app a new file opens in the [preview tab](#preview-tab-and-open-files). |
| Select, close or reorder | Selecting a tab reveals it in the strip. Close acts on a single tab through its close button, middle click or Close in its context menu. Closing an inactive tab leaves selection alone. Closing the active tab selects its right neighbor, or the left neighbor if there is no tab on the right. A drag reorders tabs without changing the active tab. Provide an equivalent move action for keyboard users and keep focus on the moved tab. |
| Press ⌘⇧D | Open Files narrowed to uncommitted work. If it is already visible and narrowed, hide the panel and retain its tab set. Bare-letter behavior is in [Reviewed defaults](#reviewed-defaults). |
| Switch Sessions or restart | Restore visibility, content tabs in their saved order, the current tab and the last linked position of each file tab per Session. Revalidate all saved paths before reading and load content on activation. Files narrowed to uncommitted work is saved under the earlier Changes tool, which an earlier app still opens; a saved panel with both tools restores one Files tab, narrowed unless plain Files was current. An unrecognized saved tool falls back to the Open page. Remove saved view state with a deleted Session. |

One header bar holds the horizontally scrollable strip, the reachable `+`,
an open-tab picker (in the Tauri app only when tabs overflow) and Close side panel. Tabs size to their
labels and reuse the tool and file icons. Use Left, Right, Home or End to
focus a tab and Enter to activate it. Alt+Shift+Left/Right still moves it.
The selected tab uses text tone,
and shortened file names retain their full paths in the tab's accessible
description. Keyboard focus remains reachable across overflow and moves to the
new active tab when its predecessor is closed with the keyboard. Keyboard
activation from the tree, Open page or a conversation link can continue in
the newly active tab. The conversation keeps its reading anchor. A refresh
never opens a tab or pulls focus from the composer. The open file tab limit
is in [Reviewed defaults](#reviewed-defaults).

### Preview tab and open files

The native app has these rules from
[D-113](../decisions.md#d-113-side-panel-files-open-in-one-preview-tab). The Tauri app
keeps a tab for every file.

- A file that opens, from the tree, a search or a conversation link, takes the one
  preview tab. Its name is in italics. The next file takes its place and drops its
  reading position. A file that already has a tab only becomes current.
- A double-click on the tab, Enter on it while it is current, Keep open in its menu, or
  text in a line comment keeps it. A file from outside the workspace is always a
  preview.
- Files, Subagents and Side chat stand left of the files as icons with a tooltip. Their
  menu, a middle click or Delete closes them. They reorder among themselves, and files
  among files. A dot marks a side chat that needs a reply.
- The number of open files is in sight while there are any. Its list searches them by
  path, opens one, closes any and closes all. Up, Down and Enter choose, Escape returns
  to the tab.
- A file's menu also closes the others, those to its right, or all files. Tools stay.

### Files tree

- Load the root when Files is first shown, then one folder when it expands.
  List immediate children in bounded pages. Show directories first and order
  each group by case-insensitive name with the literal name as the tie-breaker.
  Include dotfiles, dotfolders and ignored children, with a muted accessible
  ignored mark. Omit any `.git` entry from the tree, and refuse a preview
  through it. The symlink policy is in [Reviewed defaults](#reviewed-defaults).
- A folder expands or collapses without opening a file. The tree has one
  primary tab stop, arrow navigation, Home and End, and type-ahead among
  loaded rows. Activating a file selects its row and opens the file. The
  header can collapse all open folders. Each folder shows its own loading
  state and a focusable Retry if its read fails. An empty listing is distinct
  from an unreadable workspace.
- Join the [uncommitted list](workspace-changes.md#in-files) to rows by
  workspace-relative path. Use **A** for an added or untracked file and **M**
  for another change to a present file. A folder gets a dot if the list has
  descendants, even when its children are closed.
  The proposal for **D** rows is in [Reviewed defaults](#reviewed-defaults).
  A partial or unavailable list leaves unmatched rows unmarked, with no
  claim that the tree is clean. A non-Git workspace has no Git marks.
- A large folder has **Load more** at the page boundary. Expanding or paging
  one branch leaves its siblings usable. Safety limits surface a partial
  result or a named error, including when no globally sorted first page is
  available. Windowing the visible rows is separate from bounding reads and
  retained results.
- Reopening, regaining window focus, an explicit refresh and Turn settlement
  for the workspace invalidate loaded entries and the visible file. A Turn
  invalidates once on settlement, even if its change measurement is republished. Refresh
  the root and expanded folders while Files is on screen and reread the
  currently visible file when its tab is on screen. Hidden tabs become stale
  and reload when activated. Files has Refresh beside the search field, which also
  reads Git again for the tree's marks, and reopening the panel or
  focusing the window also refreshes a visible file. Watchers are deferred.
  Coalesce overlapping triggers and reject stale responses. Preserve the
  position, surviving expansion and selected row by path after a successful
  refresh. Drop confirmed missing rows, and move keyboard focus to the
  nearest surviving visible parent or row when the tree still owns focus. A failed otherwise
  valid folder refresh may retain its last result with a stale label and
  Retry, scoped to that folder. Restart behavior for the tree is in
  [Reviewed defaults](#reviewed-defaults).
- A missing or redirected workspace clears the cached tree and file bodies
  and leaves the user's tabs in place with an unavailable state. Retry uses
  the recorded workspace and obtains fresh data if it returns. A changed
  workspace binding invalidates all saved file tabs and tree state for that
  Session. Files may remain open for the new binding.

### File viewer

- Text is read-only, selectable, line-numbered and wrapped. **Wrap lines** in
  File actions is a per-tab choice held until that tab closes or the app
  restarts. Keep the reading anchor when toggling it. A line with an open
  comment always wraps.
- The header has the path, whose folders give way first, the changed line
  counts, the one or two controls that the type needs, and Copy file for
  complete text. File actions holds Open in editor, Copy path, Copy diff, Next
  changed file, Expand and Wrap lines, each only where it works. Copy path
  copies the literal header path without the linked
  position. The header uses the workspace-relative path for a file inside the
  workspace and the supplied absolute path for outside-workspace feedback.
  **Open in editor** uses the committed editor choice and original link
  position if any, using the range start for a line range. It is explicit in
  every file-link destination mode.
- On a line or range request, show source, scroll the start into view and
  highlight the lines covered by the preview. When EOF is known, clamp a
  request past it to the last line and say the requested position is no
  longer available. Clamp a range crossing EOF to the available portion.
  If the budget ends before the requested line, report the limit with the
  editor action. Do not treat the last available page as EOF. Preserve
  source line numbering across LF, CRLF and lone CR, including across byte
  boundaries. A column is forwarded to the editor. The side panel reveals
  the line.
- Complete Markdown opens as a document at a reading width, with **Read** and
  **Source** in the header. A positioned link and a file from the uncommitted
  list open its source. The choice belongs to that tab. The document treats raw HTML, task toggles
  and automatic subresource loads as inert. Images are previewed from
  bounded verified image data.
  Report unsupported encoding, binary, image decode failure and preview
  limits explicitly. Encoding, image formats and large-file limits are in
  [Reviewed defaults](#reviewed-defaults).
- If a refresh observes a revision change, replace the previous text only
  with a consistent new read, keeping the reading anchor where it still
  exists. Background refresh does not replay a handled reveal. If the old
  anchor disappears, move to the nearest known line and explain that the file
  changed. A Git deletion leaves the tab open in the deleted state and
  removes its old bytes. A file read before and missing now, with no Git
  deletion, says it is no longer in the workspace and offers Retry, since a
  branch switch can remove it as well. An initially missing link is reported
  as missing, since it may never have existed. Refresh or Retry can recover a file that
  reappears at the same path.

### Local previews and focus (GEN-397)

A file opens in its existing read-only tab. Expand file enlarges the same
viewer over the window. Escape or its close button returns to the tab.
In the native app a [file card](turn-changes.md#commands-and-events) opens in the
same view over the window. It shows the name and details in the middle of the top,
and **Open in side panel** moves the file there with its reading position and its
running player.
Images retain their zoom dialog. An HTML file starts as source and offers
the isolated [page preview](visual-replies.md) on request. The Files tree
uses compact rows, quiet type marks, capped indentation, visible extensions
and a trailing Git column. Keyboard navigation and virtual scrolling stay
available. From the tree, `/` focuses Find a file. Typing starts one
bounded workspace name lookup using the composer’s existing reader.
Further filtering is local. The results include file paths in folded
folders and report incomplete coverage. Enter opens the first match.
Switching back to Files keeps the query in this Session. Escape clears
the search and restores the tree.

- The engine returns a format, size and revision for documents and
  media. Every panel range goes through the confined reader, checks the
  same workspace, path and revision and reads at most 1 MiB. Focus and
  settled Turns compare the revision first. An unchanged file keeps its
  player, page and selection. A busy workspace also keeps them and is
  asked once more. A changed file requires a fresh preview, which keeps
  the page, slide or sheet, or the last one when the document is
  shorter. Playback time belongs to one revision. A changed HTML page
  returns to its source. Switching tabs releases the player, workers and
  canvases. An open PDF also releases them after its window has been
  hidden for 30 seconds. Nothing is sent to a provider.
- Audio and video use the platform decoder. Unsupported codecs show a
  playback error. Play pauses other workspace players. Expand and return
  keep the same player and do not restart playback.
- PDF, DOCX and PPTX scroll vertically through consecutive pages in both
  views. Only the viewport and adjacent pages are rendered. Navigation
  follows scrolling. A page number jumps to that page. Keep the page and
  relative reading position through zoom, expansion and tab changes.
  A page render failure offers Retry in that page’s space.
  The page number, its steps and the zoom float over the foot of the pages.
  PDF uses local range reads up to a 256 MiB file size.
  DOCX, PPTX and XLSX use a bounded local copy up to 32 MiB,
  with separate expansion and worksheet limits. Font and layout differences
  are possible. Links and embedded playback are disabled.
- CSV and TSV up to 1 MiB show at most 500 records and 4,000 cells.
  The first row heads the columns and stays in sight, rows count from 1
  below it, number columns stand right and the foot gives the size. Pressing
  a cell copies it. Worksheets keep their own row numbers and column letters.
  The table toggle returns to source. Line links open in source mode.
  Wider or malformed inputs can fall back to source. ZIP, JAR and EPUB
  up to 16 MiB list up to 500 names without extracting members. Label
  partial results. Static SVG up to 1 MiB renders to a bounded PNG with
  external references disabled. Decline patterns, filters, masks, clip paths, markers,
  embedded images and reusable subtrees. Unsupported files retain the
  external action.

Use the focused native UI parity cases `workspace-files` and `file-previews`
and the engine suite `workspace_files`. Preview coverage and appearance
across hosts require separate evidence.

### File links in the conversation

Both Codex and Claude Code use the same conversation file reference parser and
routing. Retain today's local Markdown destinations and positioned inline-code
references, including workspace-relative paths, POSIX absolute paths and
positions of the form `path:line[:column]` and the inclusive ranges
`path#L18-L20` and `path#L18-20`. Range endpoints are positive and ordered.
A `file:///` address is read as the absolute path it names. One that names a
host is not a file link.
Decode a Markdown filename once after separating the position so encoded
spaces, colons and hash signs stay literal. Keep ordinary web links in their current flow.
Validate line numbers and paths again at the host. A relative path starts
from the Session's saved workspace, and the host reduces an admissible
absolute path to that workspace's relative form. References in provider
output do nothing until activated. Lookup uses the literal path. Tool rows
link a single file when the adapter supplies its path separately from the
display label. Older tool rows without that path keep their plain label.

With **Side panel**, activation opens or focuses a file tab. A link that
resolves outside the workspace has the drawn outside-workspace state and an
explicit editor action. One transient slot per Session presents this feedback
and can replace its current tab even at the 32 saved-file limit. The side panel
never probes the external path or automatically falls through to the editor. With the editor destination,
activation directly invokes the existing `open_editor` command for that Session
and path. Opening a file from Files follows the [tab rules](#preview-tab-and-open-files)
regardless of the link destination. The destination autosaves, survives
restart and takes effect when committed.
A failed save keeps the committed destination in use and offers Retry.
An absent or unrecognized `general.fileLinkTarget` defaults to Side panel even
with a saved editor.

[Editor links](editor-links.md) owns launch, positioning, failure and Retry
for the editor destination and explicit editor actions in the viewer.

### Images in conversation replies

An agent can embed a workspace image in a reply. Use a workspace-relative
path with spaces encoded.

```markdown
![App icon](assets/app%20icon.png)
```

Local Markdown images use the same confined workspace file read. The reply
shows a verified raster thumbnail at its natural aspect ratio, with a dialog
for the larger preview. The source shares the four-read cap with Files and the
viewer, and keeps a bounded in-memory image cache fenced by Session and
workspace binding. While a read is pending or cannot yield a verified image,
the reply shows alternative text or the filename. Remote URLs and untrusted
data and file URLs display this same inert fallback and never cause a network
request. Markdown in the file viewer remains inert.

Clicking the image in a Files tab opens the same dialog using its current
verified preview. Click inside the dialog to double the fitted size around
the pointer, drag to pan, and click again to fit. Control-wheel and +/−
adjust the zoom from fit to 8×. The 0 key restores fit. Escape returns
focus to the opener. Only the [conversation](message-attachments.md)
provides a sequence of images.

## Commands and events

The composer uses `read_workspace_mentions` with an optional Session ID and
the expected workspace. It returns a bounded `WorkspaceMentionIndex` or null
when unavailable. The side panel uses two request/response reads. The names describe the operation. Both
take a saved Session ID and a path, and return the binding under which the
read was made so late responses can be discarded. They run off the state
lock under a deadline. There is no new sequenced event for content. Existing
Session, Turn and settings events provide invalidation and preference changes.

| Read | Input and result |
| --- | --- |
| List workspace directory | Session ID, workspace-relative folder (empty for the root), and optional opaque continuation. Return ordered immediate entries with literal names, normalized path, kind and ignore state (ignored, not ignored or unknown), the directory revision, page coverage and an optional next continuation. Cap replies at 250 entries. Sort after a bounded enumeration, failing with a folder limit if there are more than 100,000 children or a complete ordered result cannot be built within the resource budget. A continuation is bound to Session, workspace and directory revision. If the directory changes or its in-memory result expires, start a fresh first-page read. |
| Read workspace file | Session ID, local path reference, optional one-based line or inclusive range, and optional opaque continuation for the requested view. Return normalized identity, revision, size, kind and a bounded piece of complete text, a numbered plain-text window or validated image data. Include the actual byte and line coverage where applicable, EOF or a limit indication, and a continuation where more pieces of the same preview are needed. Return typed outcomes for binary and unsupported encoding without raw binary content. Scan in fixed-size buffers. Read pieces and continuations are tied to the same revision. The proposed budgets are in [Reviewed defaults](#reviewed-defaults). |

Use a small bounded number of concurrent reads (at most four for the visible
panel), a five-second deadline per read, and bounded in-memory caching.
Release inactive bodies and expired directory results before trying another
read under pressure. Inactive text and image previews share a 10 MiB
accounting budget across the window. Count stored binary image bytes directly
and text or fallback base64 strings at two bytes per character. A mounted
preview and its zoom dialog share an object URL for binary data. Release the
URL on replacement or unmount, even while the cached bytes remain available.
On refresh, a retained image can supply the SHA-256 of the original file.
The engine reopens the confined path and checks the bounded file bytes and
entry as usual. A match skips decoding and transferring another image body.
Only reuse the verified preview for that same Session, binding, path and digest.
Eviction, changed bytes and missing files still require the ordinary read path.
Each pane keeps its visible body and its own tabs, reading positions and
workspace binding. Reopen an evicted body with a fresh read.
Use one pending refresh per target. The client must
handle results independently of its current selection order.

Use Rust-generated shared contracts in `bytebite-code-contracts`.
`bytebite-code-engine` owns Session-to-workspace resolution and epoch validation
around the filesystem work, as it does for
[Changes](../../crates/bytebite-code-engine/src/workspace_changes.rs).
Keep filesystem access in that read boundary and reuse the existing bounded
read-only Changes query for Git marks. Classify a directory page's ignore
state in a batch using the safe Git boundary where available, with no new
access to external config or directories for these reads. The Tauri host
forwards the reads. The desktop source owns requests, caching and cancellation,
the panel owns view state, and screens map into components. Engine crates
depend on neither providers' adapters, Tauri nor UI types. See
[architecture](../architecture.md#crates).

## Invariants

- Authorize every read against the engine's saved Session workspace, including
  after restart. A path from a provider, saved view state, the renderer or a
  continuation conveys no authority. Reject network paths, non-local URI
  authorities, NULs and escapes. Containment uses path components and opened
  handles, including the final component. Never list, stat for preview or
  read a target outside the authorized workspace. Detect redirection or a
  swap during traversal or reading and fail closed. Each Session keeps the
  folder it first read: a folder swapped at the same path fails closed for
  that Session, while a new Session started in a rebuilt folder reads it. Git
  marks come only from the workspace's own Git metadata; a symlinked index
  yields no deleted rows. Avoid opening special
  files such as devices, sockets or FIFOs. A link for the external editor is
  a separate, explicitly activated launcher operation.
- A response is usable only for the same Session, workspace binding and view
  request. Directory pages and file pieces from different revisions never merge.
  Refresh and paging cannot change the count of open tabs or steal focus.
- The viewer, highlighter and media decoder take only bounded data from the
  read. File bytes and derived previews stay in memory for use by the viewer.
  They never go into application logs, telemetry, settings, history, crash
  attachments, disk caches or network requests. Persist only view metadata
  needed for restart. Reading a file or viewing Markdown has no write or
  execution side effects.

## Failure modes

| Condition | Required behavior |
| --- | --- |
| Session unavailable, root missing or redirected | Show the affected panel's workspace error and Retry. Keep the saved panel order and discard stale working data. |
| Out-of-scope path, directory used as a file, or unsupported file kind | Explain the specific boundary. Outside-workspace feedback shows no content, size or existence claim. File links that name a directory do not silently navigate or scan it. |
| Ordinary I/O or permission error, timeout, or changed/stale continuation | Show an error at the folder or file. Retry with the current Session binding. Restart the read on an invalid continuation and keep the reading anchor where possible. Discard torn file data. |
| Binary, unsupported encoding, corrupt image, oversized input or long line | Show the kind or exact coverage that can be shown, with an editor action where the reference is launchable. Never label partial data as complete. |
| Editor unavailable or launch fails | Report the existing editor error and Retry for the same Session/path, using the current committed editor. Leave file tabs and Settings choices intact. |

## Differences from the reference

The pinned source establishes the following defaults and boundaries.

| Area | T3 Code evidence and ByteBite Code behavior |
| --- | --- |
| Tabs | `apps/web/src/rightPanelStore.ts` persists per-thread visibility, ordered tabs, active tab and file reveal line. Opening an existing tab activates it in place. Closing the active tab selects the right neighbor or the left fallback. `apps/web/src/components/RightPanelTabs.tsx` supplies drag reorder, close actions and scroll-to-active. ByteBite Code uses these defaults for its own tab set. The approved drawings retain standalone Files on file open and put the Open page behind `+`. T3 Code removes standalone Files on opening a file and uses a `+` menu when tabs are present. Its last tab close hides the panel. |
| Shortcuts | `packages/shared/src/keybindings.ts` binds Diff to ⌘D outside terminal focus. `rightPanelStore.ts` hides the panel when toggled with Diff already current. The ByteBite Code binding stays ⌘⇧D. `RightPanelTabs.tsx` handles bare D/F in the empty launcher and focused add menu, with typing and overlay guards in the empty launcher. |
| Tree | `apps/web/src/components/files/FileBrowserPanel.tsx` starts with folders closed and loads an expanded folder through `useDirectoryEntries.ts`. It batches model updates to keep surviving paths, reveals an externally selected file's ancestors, and has manual and mutation-triggered refresh. `apps/web/src/hooks/useWorkspaceMutationRefresh.ts`, `apps/web/src/components/ChatView.tsx` and `packages/client-runtime/src/state/threadDetail.ts` tie refresh to a token from settled mutating Items or the last completed checkpoint. `apps/server/src/workspace/WorkspaceEntries.ts` includes dotfiles except `.git`, tags ignored paths via batched Git classification, and admits in-root symlink targets. Its direct-child listing returns a whole folder, and its workspace explorer feeds Pierre ignored status. ByteBite Code uses closed-on-first-open folders, lazy loads, visible ignored entries and manual and Turn refresh. The approved rows add Changes marks and folder Retry. |
| Links | `apps/web/src/components/ChatMarkdown.tsx` and `apps/web/src/components/chat/MarkdownFileLink.tsx` route ordinary local file clicks into file tabs with their line; a modifier can open the preferred editor. `packages/shared/src/markdownLinks.ts` and `packages/shared/src/fileLinks.ts` parse local destinations and one-based positions. T3 Code also has basename/prefix lookup and routes some media and PDFs differently. ByteBite Code shares the normal click and one-based line behavior and uses D-62's persisted destination setting. |
| Viewer | `apps/web/src/components/files/FilePreviewPanel.tsx` defaults Markdown to source and saves the view preference, reveals positioned links in source, toggles wrap in the current view and clamps a text line to EOF. `packages/contracts/src/settings.ts` defaults T3 Code's wrap preference on. `apps/server/src/workspace/WorkspaceFileSystem.ts` reads a 1 MiB UTF-8 prefix for ordinary text and uses a NUL-byte binary check. `apps/web/src/components/files/largeTextProtocol.ts` and `largeText.worker.ts` in the same directory define a separate indexed preview up to 256 MiB and 5 million rows, with a 1 MiB line or record limit. ByteBite Code keeps an explicit wrap control and line reveal/clamp. The viewer opens wrapped and Markdown as a document, and it is read-only. |
| Scope | The T3 Code host can read some absolute host paths outside the workspace. ByteBite Code's viewer and tree are workspace-scoped. Search, expand-all traversal, editing, other rich document tools, provider attachment previews and the reference's other side-panel tools are outside this slice. |

## Implementation slices and checks

Keep current entry points working on the [target branch](../working-agreement.md#git).
Select checks using the [testing policy](../testing.md#change-to-check-selection).
Run `pnpm check --quick` for implementation slices. Announce and run only
the affected native cases and use the [parity workflow](../workflows/ui-parity.md)
for visible slices.

1. **Tabs with Changes.** This can go first or in parallel with the reads.
   Migrate and restore view state, wire the strip, Open page and ⌘⇧D, and
   offer only working tabs. Verify two Sessions, migration, reopen, restart,
   keyboard focus, close and reorder, Changes counts and narrow overflow.
   Run affected app/component tests, `pnpm check:ui` and the native Changes
   flow against the approved header.
2. **Workspace reads.** This can go first. Add the engine and thin host
   boundary with no new UI entry yet. Run `pnpm contracts:check`,
   `pnpm check:rust-boundaries`, targeted real-filesystem engine tests and
   affected app contract tests. Cover non-Git and managed workspaces,
   nested paths, hostile path input and redirects, stale workspace and
   revision, large folders, encodings, position coverage and long lines.
3. **Files and viewer.** Files and Changes open workspace files in read-only
   tabs. Files windows fixed-height rows and loads folders in pages. The
   viewer uses the installed Pierre Diffs `CodeView` for complete text and
   plain rows for large windows. For a positioned open, the renderer first
   queries without a range. It assembles complete text before highlighting
   the range, or requests a positioned large window. Native WebKit verification
   is pending for the tree-to-file journey, page-boundary focus and Retry,
   large folders, position reveals, long lines with wrap on and off, and
   refresh with a preserved reading anchor. Compare light, dark and narrow
   views to GEN-250 and record timing, memory and bundle impact with the
   [library evaluation](../architecture.md#libraries-for-generic-interface-work).
4. **Conversation links, General settings and reply images.** The desktop
   source and component tests cover side-panel and direct editor routing,
   range and column delivery, failed destination save and Retry, transient
   outside paths and verified images. The remaining check uses real Codex and
   Claude Code output fixtures through the native
   conversation path, including absolute and relative references, position,
   outside-workspace feedback, explicit editor launch, committed setting
   changes and restart. Keep System open and Retry coverage, and check
   positioned arguments for named editors. Verify the settings and file
   tabs against GEN-250. Run affected app/component tests, `pnpm check:ui`
   and `pnpm docs:check` with the Editor links update.

## Reviewed defaults

These recommendations are the accepted direction from the Files review.
Confirm the proposed preview budgets in the real viewer before finalizing them.

1. **How should the Open page behave alongside tabs?** Recommend one
   transient New tab. `+` focuses it if already open. Choosing a tile
   replaces New tab in place for a new tab, or removes it and focuses the
   existing tab. Closing the last content tab leaves the open panel on New
   tab. Closing that sole New tab hides the panel. Restore New tab only if
   it was current or there are no content tabs to show.
2. **Should bare D/F activate tiles?** T3 Code offers both. Recommend leaving
   them out in the new Open page, as drawn, so letters retain their typing and
   tree type-ahead meanings. Keep ⌘⇧D and normal keyboard activation.
3. **How many file tabs can stay open?** No file-tab cap was found in the
   pinned tab store. Recommend starting with 32 file tabs per Session,
   including unavailable in-workspace files. Let existing tabs focus at the
   limit and tell the user to close a file tab before opening another; a
   refused open shows a closed panel so the notice is visible.
   Preserve their tabs without automatic eviction, except for the preview tab.
   Bound content separately.
4. **How much tree state should restart restore?**
   Recommend keeping expansion and selection in memory per Session during
   navigation and refresh, and restarting Files at the root with folders
   closed and no selected row. Keep saved file tabs and their reveal positions
   across restart. Keep the tree's selection local to the Files tab when a
   file is opened elsewhere.
5. **What should the tree do with symlinks and deleted paths?** Recommend
   initially listing symlinks by name as unavailable rows without following
   them, including links whose targets are inside the workspace. Revisit
   traversal when a race-safe confined implementation is demonstrated.
   Include a struck-through **D** row, as drawn, for known Git deletions with
   no present entry in a listed parent. Merge these with filesystem children
   before paging, using the same bounded Changes metadata revision. Activating
   a deleted row opens deleted feedback. Do not synthesize absent folders.
6. **Where should preview limits fall?** Recommend the findings' 1 MiB and
   20,000-line thresholds together for the complete highlighted document.
   The byte threshold matches the reference's ordinary read. The line
   threshold independently limits tokenization of dense small files. Use
   plain text above either limit, with up to 401 lines around the requested
   start (or the top on an unpositioned open) and a 256 KiB window, giving
   requested lines priority over context. Cap each
   reply piece at 64 KiB of decoded payload before serialization, and align
   text on UTF-8 boundaries. Scan no more than 64 MiB from the beginning to
   establish line numbers, with the read deadline as a second bound.
   If a line consumes the window, label the visible part as partial and keep
   its real line number. If the position is beyond the scan budget, offer the
   editor. Test both thresholds, a multi-megabyte single line and a deep
   position before agreeing to these figures. The reference indexes much
   larger files. The proposed window bounds initial cost and matches the
   drawn plain-text state.
7. **Which encodings and image formats are supported?** Recommend strict
   UTF-8, including an optional BOM, with a distinct unsupported encoding
   state for BOM-marked UTF-16 or invalid text. Known binary signatures or
   embedded NULs after BOM handling identify binary content. Preview PNG,
   JPEG, GIF and WebP within 8 MiB encoded and 16 megapixels decoded, using
   a still image for animated input. Preserve the drawn SVG case only with
   a bounded isolated decode that disables scripts, external references and
   network access. Otherwise report it as unsupported and offer the editor.
8. **Which link conveniences should carry over?** Recommend keeping literal
   workspace-relative lookup, with no basename or repeated-prefix search
   fallback. Preserve the end of the existing `#L18-L20` anchor instead of
   discarding it, with positive, ordered endpoints. Let **Open in editor** or
   the saved editor destination handle external launches. Omit a separate
   modifier shortcut for now. For outside-workspace feedback, reuse one
   transient tab per Session and keep outside paths out of saved tab state.

### Workspace read protocol

For Slice 2, the reads use the recommended symlink, preview and literal-path
policies in questions 5–8. Both Tauri commands accept a single `request`
argument with the corresponding generated contract. The directory response
uses `outcome`, and the file response uses `content.kind`. A missing Session
has no workspace binding. A file request with zero or unordered line
endpoints returns `invalidPosition`.

A positioned complete-text read starts at the requested line. An inclusive
end line narrows the preview; omitting it reads through EOF. Byte offsets are
half-open offsets in the original file, including the stripped UTF-8 BOM.
Line positions are one-based, and a final line terminator starts an empty
last line. Follow `nextCursor` with the same Session, path and line arguments.
An absent cursor can also mean the requested range ended before EOF.
A limited window that cannot locate the requested line within its scan
budget has empty text, zero line coverage and `beyondScanLimit` set.

Directory pages are snapshots. Continue with the same Session and folder,
using the returned binding and revision to join pages. A stale cursor needs
a new first page. Ignore marks use repository-local rules for the saved Git
worktree; ignore rules configured outside the repository are excluded.
Unrecognized or redirected Git metadata leaves ignore state unknown.
An animated preview returns a verified still as PNG with `animated` set.

## Acceptance

Open a file from the tree and from a conversation link. Change Sessions during a delayed read and check that late contents cannot replace the selected file.
