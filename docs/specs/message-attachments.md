# Message attachments

Status: agreed

## Purpose

Let a user prepare files, send or queue them and reopen retained previews in the conversation.

The desktop connects native pick, drop, paste and
previews. The [GEN-23 result](https://linear.app/gencberke/issue/GEN-23) records
both providers' native cases, the real picker and macOS paste. The first Finder
attempt did not establish the native drop origin. The owner accepted the
[GEN-143 physical retry](https://linear.app/gencberke/issue/GEN-143), which
matched the host path and filename, sent the file once and reopened its saved
preview after relaunch.

Source: D-39, D-50, O21 and [J07 findings](../reference/journey-j07-attachments-findings.md).
Upstream reference: T3 Code `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`,
`apps/server/src/orchestration-v2/AttachmentClaims.ts`,
`ThreadMessageIntake.ts`, `Adapters/CodexAdapterV2.ts` and
`Adapters/ClaudeAdapterV2.ts` in the same directory.

## Session details

The Attachments section lists saved message attachments across the selected
Session, newest message first, independently of which Turns are on screen.
It shows a count, filenames, sizes and image thumbnails. Selecting a row
opens its saved preview. Drafts and queued files stay with the composer.
An empty list takes no space. A failed read offers Retry.

## Preparation and delivery

An attachment gets an opaque ID when its local bytes have been read and its
provider input is ready. A draft can keep prepared attachments when one item
fails. The user can remove or retry failed preparation. Sending a message with
an unknown, duplicate, already claimed, or wrong-draft ID refuses the whole
message. A message can contain attachments without additional text. In that
case a new Session takes its title from the first attachment name. Automatic
title generation requires message text.

Send and Queue capture the text and attachment identities immediately, then
wait for the captured preparations. If any preparation fails, the composer
keeps the draft and ready files. A subsequent send waits for a fresh user
action. Switching the launch target keeps the New session draft and its
attachments in place, while refusing an in-flight Send captured before the
target changed. Plain-text pastes stay inline in the composer up to 100 KiB;
larger plain-text pastes convert to a prepared `pasted-text.txt` attachment
(with a numbered suffix when needed), and `⌘⇧V` (or `Ctrl+Shift+V`) pastes
inline directly.

| Input | Preparation | Provider input |
| --- | --- | --- |
| PNG, JPEG, GIF, WebP | Detect the format, decode within safety bounds, and fit the saved image to 2000 px on the longest edge and the single-image byte limit (5.4375 MiB). | A native image block plus the saved file path reference. |
| UTF-8 text, source code, CSV/TSV, logs, PDF, DOCX, and any other regular file | Save original bytes to disk under the store's `attachments/` directory; extract a bounded text preview for UTF-8 text, PDF and DOCX when available without rejecting unreadable, encrypted or binary files. | The saved file path reference (`[Attached file "<name>" is saved at: <path>]`). |

The app accepts up to 100 attachments per message, up to 50 MiB per file, and
up to 80 MiB total images per message (matching T3 Code, D-50), with up to 256
unclaimed draft attachments in an app run. Originals live on disk under the
engine's store directory so agents can read any file type and size directly
without hitting JSON-RPC frame limits.

At Send, queued dispatch and Steer, image blocks share an 8 MiB transport
frame with the message. If the batch exceeds the image budget after Base64
and framing, the engine optimizes delivery copies outside the state lock,
starting with the largest. It tries the saved resolution first, keeps
transparency in PNG and preserves saved animations. The saved files, paths,
order and history stay unchanged. If the batch still cannot fit, the draft
or queued entry stays available to edit.

## Ownership

The desktop issues one-use exact-file grants for the attachment picker and
native file drops. Preparing via a path requires one of those grants. The
native host opens the granted file and holds its descriptor through preparation.
Clipboard or browser File input can supply its own bytes. Preparation neither
fetches URLs nor grants a provider direct access to the source path.

The store retains an independent copy of each attachment on disk under
`attachments/` alongside its SQLite metadata row. A staged attachment belongs
to the New session draft or an identified existing Session. Draft removal
releases only an unclaimed attachment in that draft and deletes its disk file.
A file of a saved message can be copied to a new draft attachment of the same
Session, so a stopped or failed message can be written or sent again. The exact
Session, message and attachment identity are required, no user path is reopened
and the first message keeps its file.
During preparation the body is written to a temporary file outside the engine
lock. Startup reclaims interrupted writes as well as abandoned draft rows and
files, including after Quit during preparation. Accepted attachments belong to
the message or queue entry and survive restart.

Each claim commits in the same transaction as the accepted receipt and message
or queue item. Repeated command IDs return the recorded receipt without
claiming or sending a second time. A queued entry keeps its inputs until a Turn
starts, the user removes the entry, or an [edit](queued-messages-draft.md#editing-a-queued-message)
drops them; an edit can also claim attachments prepared for the Session's draft. A provider unable to send the captured
attachments holds the queue with a reason. A provider advertising `imageSteering` (Codex, Claude Code, Antigravity and OpenCode) accepts PNG, JPEG, GIF and WebP
images in a draft or queued Steer, with or without text. Other attachments
still queue. Draft images belong to the steering receipt on admission.
Queued images stay with the entry on rejection and move to the receipt on
applied or uncertain delivery, including recovery, to prevent replay.
When Claude starts the guidance in a new Turn, its opening message takes
ownership in the same transaction as the Turn change. Successful dispatch transfers
attachments to the durable user message. Deleting the owning Session removes
its stored attachments. Saved reads require the exact Session, item or queue
entry, and attachment identity.

## Host and UI connection

- `pick_attachment_files` authorizes a selection and returns paths. The
  main Tauri window receives native file drops and forwards them as
  `message-attachment-drop` enter/leave/drop events with one drag identity.
  The composer captures its target on entry, before the host grants dropped
  paths. A stale gesture does not attach files to the next draft. Only a
  mounted, visible composer listens. While Settings or a modal dialog covers
  it, or a Session switch is in progress, a drop shows no drop indicator,
  attaches nothing and shows no message, as in T3 Code, whose drop target is
  the mounted chat view.
- Sending, send errors and the drop indicator belong to the draft or Session
  that started them. Preparing or sending in one Session leaves other drafts
  and Sessions free to send, continue, revert and remove attachments. An
  action error, such as a refused rename, delete, Continue, steering or
  answer, belongs to the draft or Session in view when the action started
  (an answer, Continue or steering to the Session it acted on, which is the
  one in view) and shows only there. A sidebar action on another Session
  therefore reports where the user acted. T3 Code likewise keeps errors per
  thread and draft and reports sidebar actions where the user is. A newer action error
  replaces the composer error of its own target, so the latest error for the
  target in view is the one shown. A later success of an action, or a send,
  clears that target's action error, and so does Dismiss; switching away and
  back keeps it. The Dashboard shows it under its header.
- `prepare_message_attachment` takes optional `draftSessionId` and an
  `input` of kind `selectedPath` with `path`, `bytes` with `name`
  and `dataBase64`, or `savedMessage` with `itemId` and `attachmentId`. It returns the attachment's ID, name, kind, canonical
  MIME type and size.
- A ready draft image shows a thumbnail in the composer (GEN-281). The
  renderer decodes a pasted or dropped file it still holds directly when the
  prepared size and MIME type match it; any other image it reads with
  `read_draft_attachment` and decodes from its data URL in the webview's image
  pipeline (GEN-285). It crops the image to a 112 px square and shows it as an
  object URL. It makes one thumbnail per
  attachment, one image at a time, and revokes it when the attachment is
  removed or sent, or when its thumbnail finishes after the tile has gone.
  Send never waits for a thumbnail; one that cannot be made leaves the icon.
- A sent image appears above the user message in attachment order. Near
  the visible conversation, read its saved copy and fit the whole image
  into a 224 × 144 px tile. Decode one at a time and release the thumbnail
  when it leaves the visible area. A failed thumbnail leaves the filename
  and icon. Inspect still opens the saved image or offers Retry. File cards
  retain their name and size. This also applies after queue dispatch and
  reopening a Session.
- In the [expanded image viewer](workspace-files.md), Left and Right move
  through sent images and verified reply images in loaded conversation order,
  wrapping at either end. Each picture starts fitted. Skip ordinary files and
  unavailable reply images. Only the selected saved image needs its original
  loaded for the dialog. Escape returns to the thumbnail that opened it.
- `remove_draft_attachment` and `read_draft_attachment` use the optional
  draft Session ID and attachment ID. `read_message_attachment` uses the
  Session ID, item ID and attachment ID. `read_queued_attachment` uses the
  Session ID, queued message ID and attachment ID. Reads return original
  Base64 bytes and up to 2048 characters of extracted text for preview.
- `submitAttachedMessage` uses a command ID, text, attachment IDs in
  composition order, and a target of kind `draft`, `session` with a
  Session ID, or `queue` with a Session ID and captured model selection.
  User message history and queued entries carry attachment metadata.
  Text-only messages continue to use their existing commands.

## Verification

Use a real store to check all supported formats, mixed ready and missing
inputs, duplicate submission, read ownership, draft cleanup, queue holds and
reopening a saved message without its source file. Inspect the scripted
provider process inputs for the native image and extracted text blocks.
Native acceptance also needs real file selection, drop and paste, plus
preview and removal through the renderer.

## Window capture proposal

[GEN-83](https://linear.app/gencberke/issue/GEN-83) is a design proposal for
X8. No system capture permission follows from opening the design. The
proposed review states are in the [design checkpoint](../design/ui-implementation-checkpoint.md).

### Capture and permission

Start disabled. Explain access before setup and request it only from the
user's action. Bind the foreground window before raising the app. Record its
identity, owning application, title, capture time and the intended draft.
Recheck the same window when collecting optional text. Never substitute the
desktop, another window or the newly focused app. An unavailable, protected
or closed window, a stale destination or a failed image decode disables Add.
Turning capture off releases its shortcut. Denial or revocation leaves ordinary
file attachments available. No background polling or automatic retry.

- macOS needs Screen Recording for a window image. Ask separately for
  Accessibility only if the user enables collection of app text.
- Windows needs a verified single-window implementation and a refusal path
  for protected or unavailable windows. Do not promise permission parity.
- Linux setup depends on the desktop's Wayland portal or helper. Leave
  unsupported sessions unavailable. Do not install helpers automatically.

### Proposed privacy choice

Require review for each capture. Show the entire window, app, title, time
and destination. Offer app text only from the same window and only if
collection was enabled. Exclude protected controls. Bound the text to 32,000
characters and label truncation. Treat it as inert data, with coordinates
mapped to the prepared image if present. A slow or unavailable accessibility
read leaves an image-only choice. Show text reveals exactly what could be
included. Inclusion starts off even when text is available.

Discard or Escape drops the pending preview. Discard an unconfirmed capture
on restart. Add to draft requires the original target to still match and
prepares one removable attachment. The proposed provider input includes
the image, application name, window title and any explicitly included text.
The destination identity and capture time stay local. Apply
the existing preparation, claim, queue, storage and recovery rules above.
Inspection shows only included data. Removing the attachment removes its
metadata. Sending, queuing or steering a supported image is a separate action.

### Reference and acceptance

T3 Code `bbdc7dca`, `docs/user/snap-shot.md`,
`apps/web/src/components/desktop/SnapShotCoordinator.tsx` and
`packages/contracts/src/{chatAttachment,settings}.ts` use a global shortcut,
automatic attachment, optional accessibility context enabled by default and
durable pending captures. Confirming before attachment, opting into text and
dropping unconfirmed captures on restart are proposed departures. They need
an owner decision before system integration. Verify a disposable foreground
window, refusal, slow text, target changes, cancellation, relaunch, removal,
and one explicit scripted Send with and without app text on each supported
platform. A synthetic fixture cannot establish any system capture capability.
