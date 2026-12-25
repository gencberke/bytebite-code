# Session lifecycle

Status: agreed

## Purpose

A Session is an app-owned durable conversation in a workspace, with ordered Turns, Items and Requests. Provider ids are references. A Turn has a user message, selection and terminal outcome. Each Session runs at most one active Turn at a time. Multiple Sessions can run concurrently in the same Project folder ([GEN-257](https://linear.app/gencberke/issue/GEN-257)). They share the workspace files, and each Session's Changes panel shows the current uncommitted changes in that folder. Queueing ([queued messages](queued-messages-draft.md)) and steering ([steer an active Turn](session-continuation.md#steer-an-active-turn)) are implemented. [Continuation](session-continuation.md) governs subsequent sends and [Projects and Sessions](projects-and-sessions.md) governs organization.

[Continuation](session-continuation.md) owns the next Turn.

## Commands and live state

The draft selects a Project or the managed workspace target and provider setup. The first projectless send claims a dedicated folder under the application data directory. A valid first send accepts once, allocates a Session, Turn and user Item, selects the Session, and opens its provider attachment after durable acceptance. The draft retains its target and selection. While a change to the draft's workspace or work settings is being applied, only the draft's composer waits ("Updating workspace…" for target changes, "Updating work settings…" for model/work-mode changes); an existing Session opened meanwhile can send and queue (GEN-285). The first send requires a valid workspace directory and can proceed while another Session in that folder is working or cleaning up. That folder is read before the engine lock is taken, so a folder on a stalled mount holds only its own send, never Stop, selection or another Session (GEN-157); a target that keeps changing while it is read is refused with "The folder changed while it was read. Try again." Command ids make retries return the same durable receipt without repeating effects; a repeated command id, a closing app or a failed store is answered before any folder is read. A first message carries the draft revision it was written against; the engine refuses it when the draft's target or provider changed since, while a repeated command id still returns its saved receipt. When a message's receipt never arrives, the composer keeps the draft and the next Send of the unchanged draft repeats the same command with its original content and target, so the engine answers from its saved receipt. The composer saves that command id with the draft before dispatch, so the same holds after the renderer reloads with the reply lost or still outstanding (GEN-285); an edited draft is a new message, and a definite refusal is followed by a new command id. Words typed after the sent text while its receipt is outstanding stay in the draft once it is accepted, and join the new Session's draft after a first message; the sent text leaves. A correction to the sent text keeps the whole draft. Accepted means accepted, not completed.

Connect supplies summaries, draft and storage state at a sequence and subscribes to subsequent changes. The A2 source reads current Session control independently from bounded Turn/Item/Request/text windows, each at its own epoch/sequence. The client fences delayed reads and live updates; no update is lost or applied twice. A stream gap causes reconnect and reread. Selection does not stop other runtimes; on launch the new-session view is shown. Reading history starts no provider work. Paged history reads follow the [paged-history specification](paged-history.md).

Entity updates identify their Session and carry one changed entity. Text and command-output deltas carry only the appended fragment; stable Item ids and order survive updates and restart. A final authoritative Item reconciles content without duplicate text. Commands, Stop and answers address the named Session and never affect another Session's runtime. Writes and provider waits do not block the window thread.

If the reader navigates away before a first send is acknowledged, the
window keeps its accepted selection and reading position. After pending
navigation settles, the engine follows that selection again. A late receipt
does not retry a refused destination or clear its error.

## Settlement, failure and recovery

A provider terminal event settles a Turn exactly once. Stop requests interruption and shows Stopping until terminal evidence; from the click until the engine reports the Turn stopping, Stop shows progress and sends no second interrupt for that Session and Turn, and a refusal, or no report within five seconds, offers Stop again (GEN-285); a completion racing Stop remains completion. A Turn the provider settles as interrupted after Stop, or as failed, keeps the assistant text it had already shown: each still-streaming assistant message is saved as a completed message holding exactly its accepted text, visible in the running app and after reopening. A provider's completed message that arrives before the terminal event wins and is saved once; one that arrives after it is ignored. Unfinished reasoning, plans and command output are not saved this way, and Quit or application loss keeps the recovery rules below (GEN-285). Late output and repeated Stop cannot reopen or overwrite a terminal Turn. Launch, protocol or process failure settles failed with a useful error and retains accepted live output; no transport failure may leave a Turn indefinitely active. An adapter task that panics or is cancelled settles its Turn failed ("The provider stopped unexpectedly"), after the output it already passed on, and releases the Session's runtime, also while Stopping. While a settled Turn's runtime is still being released, the composer keeps the draft editable and shows "Cleaning up after the last turn…" in the send slot instead of offering a Send that does nothing; Queue stays available behind waiting entries. A Send waiting for its receipt shows "Sending…" with progress in the same slot at once, by keyboard or pointer, and does not imply acceptance. Requests become unanswerable when their live response path closes. [Codex](codex.md) describes approval and protocol behavior.

Turn Stop leaves tracked background tasks running. Their state and output are
Session-owned and remain readable after the originating Turn leaves the history
window. Task Stop, runtime loss and Quit follow the
[background task lifecycle](provider-runtime-lifetime.md#background-tasks).
A [provider-origin Turn](provider-runtime-lifetime.md#continuation) uses the
same Stop, Request and settlement path once its task notice and Turn are saved.
Its overview has an origin and an opening notice, with no user message.

A healthy attachment stays ready across Turns under the [runtime lifetime
rules](provider-runtime-lifetime.md#runtime-and-attachment). A quiet attachment
allows Send. Quiet attachments release without a notice after 30 minutes.
The cap of five quiet single-process runtimes (Claude Code, Antigravity and OpenCode) evicts the least recently used one.
Sessions of the same Codex instance can use the same process concurrently
with separate native threads. A pending Request pins its attachment until it settles.
When an idle process is lost, its pending Requests expire and the Session
stays continuable. Deletion closes the attachment before removing the Session.

The owned launcher starts in the workspace and must connect within 5 seconds.
If it does not, the launch fails with "Provider runtime launcher did not
connect. macOS may be asking for access to this folder: allow it and send
again.", since a macOS folder-access prompt can hold it there.

For Codex and Claude protocol processes, the owned launcher gives the provider
a separate stderr socket in the private job directory. The host verifies its
peer alongside stdin and stdout and drains it independently into an 8 KiB
in-memory tail. Unexpected transport loss gets up to 250 ms for that stream to
finish. A descendant can keep the stream open, so cleanup still follows the
existing owned-job deadline. A failure can save one excerpt in the Turn's
Details. Prefer the last recent error or fatal line, then the last nonempty
line. Strip terminal controls, normalize whitespace and truncate to 512 UTF-8
bytes at a character boundary. Successful, interrupted and cancelled work
discards the tail. Version, one-shot probe and title processes discard stderr.
The [local error log](local-error-log.md) stores the provider Turn failure
category for this event.

Source: T3 Code `bbdc7dc`,
`packages/effect-codex-app-server/src/_internal/stdio.ts` and
`packages/effect-codex-app-server/src/client.ts`.

Renderer reload restores the same state and continues streaming without relaunching the provider. Explicit Quit (⌘Q or the macOS application menu) rejects new work and awaits cleanup of active and idle runtimes and in-flight provider updates, saving truthful interrupted state. Owned runtime cleanup is bounded: Quit waits for it at most 10 seconds, extended while accepted installer work runs, then exits, and the next launch reaps what is left as after application loss. On application loss, startup recovery interrupts active Turns and expires live Requests across Sessions, idempotently; completed history remains readable. Owned-runtime recovery precedes new provider work, but does not block reading history. See [durable history](durable-history.md) for persistence and failure guarantees. Prior workspace effects are not undone.

## Invariants and boundaries

- Session/Turn/Item ids and Item positions are assigned once and never reused;
  order survives restart and migration. Summaries carry workspace, provider,
  latest Turn/model and pending Request count; Project list ordering follows
  [Projects and Sessions](projects-and-sessions.md).
- A selected detail read and stream share a sequence fence: updates at or before
  the read are not reapplied and later updates are not lost. Selecting another
  Session does not itself require reconnecting the subscription.
- Fragment size and the cost of applying a provider update follow the changed
  content, not total stored history. Completion writes only affected entities;
  no earlier Item or unrelated Session is rewritten. A2 replaces the former full initial/detail read path under [paged history](paged-history.md).
- Provider I/O must not block the command path needed by Stop. Native and
  headless paths share real contracts, engine and provider behavior; a fake
  frontend store cannot satisfy acceptance. Fake-peer controls gate the external
  peer only, not engine state.
- Pending Requests make an unselected Session show attention. UI state derives
  from engine observations, never an invented completion/error to advance a fixture.
- An internal error ends one command or Turn, never the application. A command
  that fails internally is refused with "An internal error stopped this
  command; try it again." An internal error while engine state was being
  changed leaves that state untrusted: from then on every command is refused
  with "An internal error stopped the engine; restart the application to
  continue." Quit still stops and reaps owned work, and writes nothing more.
- Closing a macOS window is not assumed to quit the application. Closing the
  last window follows [window close and Quit](window-close-and-quit.md) (D-11);
  current lifetime acceptance uses explicit Quit/relaunch.

## Acceptance obligations

A scenarios use the actual app, real IPC and engine with an external scripted fake; input and controls are operated through the UI. Historical evidence and execution requirements are in [testing](../testing.md). No current-run result is implied here.

| Id | Required observable behavior |
| --- | --- |
| A1 | First send streams partial assistant text, completes with complete final text and ends working state, with one Session and Turn. |
| A2 | Stop during gated streaming shows Stopping until terminal interruption; accepted text remains and no late text is appended. |
| A3 | A provider failure is visible, prior text remains and working/stopping state ends. |
| A4 | Unexpected provider exit visibly fails and settles without a hang; the process is gone. |
| A5 | Renderer reload during a gated stream preserves Session, Turn and Items; streaming finishes without duplicates or provider relaunch. |
| A6 | Explicit Quit during a live Turn cleans the child; relaunch restores truthful interrupted history under the current persistence rules. |

Headless checks cover duplicate commands, Stop/completion ordering and a raced snapshot/subscription handoff. The connected screen's light/dark, motion and focus inspection does not substitute for native behavior acceptance.

## Acceptance

Existing C1–C6 (including the scripted Codex cases that replaced A1, A3, A4
and A6), H1–H5 and the test-adapter cases A2 and A5 keep passing through the
new commands and store; H5's transaction case checks the new rows and the receipt. New cases use
the actual app, a real store and the scripted external peers unless marked
headless.

| Id | Scenario | Required evidence |
| --- | --- | --- |
| N1 | Open stores written by the first schema | A completed Turn with an approval receipt shows identical ids, text, order, selection and outcome, with no provider traffic; the file is at the new schema. A store captured with an active Turn and a pending Request migrates and then recovers exactly as H2/H3 expect. A migration forced to fail midway leaves the file byte-identical and shows the error. |
| N2 | New Session beside old history | From a migrated store: New session, setup, first message. The new Session works while the old one stays readable; selecting each shows its own history. After Quit and relaunch the new-session view is shown and both Sessions are listed and open with the same ids. |
| N3 | Switching while streaming | During an active Turn, select another Session and return, and reload the renderer once. No Item is missing or duplicated; a pending approval answered after returning reaches the right runtime once. The other row shows that it needs the user while unselected. |
| N4 | Two Sessions in the same Project folder | Both Sessions run concurrently on one Codex process with distinct native thread identities. Approvals and Stop reach the selected Session's thread, and the other Session can complete after Stop. Both Changes panels show the same workspace edit. |
| N5 | Loss with several Sessions | Kill the host with one Turn active and another Session completed. Relaunch interrupts only the active one; a second relaunch is identical. |
| N6 | Proportional cost (headless, real store) | With a large seeded history, audit INSERT/UPDATE/DELETE across every product table, including receipts, owned runtimes and metadata. Prepared-Item deltas write nothing; completing the measured Item updates only that Item, its Session and sequence metadata. A long stream of deltas produces updates whose size follows the fragment, and finishes within a bound the first implementation misses by a wide margin. Record the measured numbers. |

One real-provider run of H6 and of L2 on the delivered build confirms that the
changed ingest path still carries real Codex work and a real approval.

