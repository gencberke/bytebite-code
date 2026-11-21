# Message attachments

Status: implemented. The desktop connects native pick, drop, paste and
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
action. Switching the launch target during preparation leaves the original
draft intact. Pasting plain text of at least 32 KiB creates a prepared text
attachment named `pasted-text.txt`, with a numbered suffix when needed. Smaller
plain-text pastes stay in the message editor.

| Input | Preparation | Provider input |
| --- | --- | --- |
| UTF-8 text and source code | Read and validate text. | A named text block. |
| PNG, JPEG, GIF, WebP | Detect the format and validate that the image can be decoded within size and dimension limits. | A native image block using the saved bytes. |
| Text-containing PDF | Parse locally and extract page text. | A named text block. |
| DOCX | Read text from the bounded Word document XML. | A named text block. |

PDF and DOCX delivery includes extracted text directly, so the provider can read
it under the selected workspace policy. T3 also uses paths for some files and
offers native PDFs on its Claude path. Sphyrna uses the same ready-to-send
representation for both providers. OCR, encrypted documents, spreadsheets,
presentations, and per-Question attachments are outside this delivery.
Preparation rejects unreadable files, empty extraction, and input exceeding
any bound. Originals and the extracted text remain separate.

The app accepts up to eight attachments and 16 MiB of original bytes per
message, with up to 8 MiB per file, 4 MiB total images, and 128 KiB total
prepared text. Images are limited to 4096 pixels on each axis. PDF extraction
is limited to 100 pages, 10,000 parsed objects, and 1 MiB per decompressed
object or page stream. DOCX limits are 512 ZIP entries, 4 MiB of XML, and 64 XML
nesting levels. The message and attachments must fit the existing provider
transport budget after JSON encoding.

## Ownership

The desktop issues one-use exact-file grants for the attachment picker and
native file drops. Preparing via a path requires one of those grants. The
native host opens the granted file and holds its descriptor through preparation.
It rejects final path symlinks on Unix.
Clipboard or browser File input can supply its own bytes. Preparation neither
fetches URLs nor grants a provider direct access to the source path.

The store retains a snapshot of the original bytes and prepared content,
independent of the selected file. A staged attachment belongs to the current
new Session draft or an identified existing Session. Up to 32 unclaimed
attachments can be staged in an app run. Draft removal releases only an
unclaimed attachment in that draft. Startup reclaims abandoned draft bytes.
Accepted attachments belong to the message or queue entry and survive restart.

Each claim commits in the same transaction as the accepted receipt and message
or queue item. Repeated command IDs return the recorded receipt without
claiming or sending a second time. A queued entry keeps its inputs until a Turn
starts or the user removes the entry. A provider unable to send the captured
attachments holds the queue with a reason. Live Turn steering accepts text
only. Attempting to steer a queued message with attachments leaves the
message and its attachments queued. Successful dispatch transfers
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
  clears that target's action error; switching away and back keeps it.
- `prepare_message_attachment` takes optional `draftSessionId` and an
  `input` of kind `selectedPath` with `path`, or `bytes` with `name`
  and `dataBase64`. It returns the attachment's ID, name, kind, canonical
  MIME type and size.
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
