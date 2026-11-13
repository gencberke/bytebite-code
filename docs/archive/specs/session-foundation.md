> Historical record, archived 2026-11-13. Original location: `docs/specs/session-foundation.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](../README.md), [current status](../../status.md), [open work](../../backlog.md).

# Session foundation

Status: implemented (2026-11-13; strict-reviewed, N1–N6 and retained A/C/H gates plus live H6/L2 passed; evidence in `../session-foundation-brief.md`)
Source: D-24 to D-27 and D-30; inventory O1, O2 (start and list only), O18 and
S1–S4; `durable-history.md`, which this spec extends and whose store shape it
replaces. Findings 1–3 and 8 in `../independent-review-2026-11-12.md`. No new
reference reading was needed; T3 Code sources are those already named in
`durable-history.md`.

## Purpose

Planned extension: `paged-history.md` proposes replacing the complete-detail read
and eager resident history with bounded pages and independent live control state.
Its contract/brief are drafts; the implemented boundary below has not changed.

Make the engine, the store and the live stream carry many Sessions, each with
many Turns, at a cost that follows the size of a change and not the size of the
history. Give the user the minimal way to start another Session and to move
between Sessions.

It adds no conversation capability. Every Session still has exactly one Turn;
sending a second message is `session-continuation.md`. Project grouping, rename,
delete, pin and unread are `projects-and-sessions.md`.

## Entities

| Entity | Identity and what changes here |
| --- | --- |
| Session | App-owned id. Stored on its own: title, workspace, provider, provider instance (the single default instance for now), creation time, last activity time. It also has a provider conversation reference, which is empty for every Session until `session-continuation.md`. |
| Turn | App-owned id, its Session, its position in the Session, model selection, runtime mode, status, error, start and settle times. |
| Item | App-owned id, its Session and Turn, a position in the Session that is assigned once and never reused, kind, completion, content, provider reference, work description. |
| Request | Unchanged fields; belongs to a Session and a Turn. |
| Session summary | What a list row needs: id, title, workspace, provider, creation and last activity time, the latest Turn's status and model, and the number of pending Requests. |
| Session detail | A summary with its Turns, Items and Requests, valid at a stated sequence. |
| New-session draft | The workspace and model selection the next Session will start with, and the provider availability found for it. One draft exists whenever the provider needs setup. It no longer locks after the first Session. |
| Provider runtime | Owned per Session. Stop, answers and cleanup address the runtime of the Session they name. |
| Command receipt | Unchanged: a recorded result per command id. |

The stored event log and the stored process-bound effect intents of the first
store are removed (D-27, owner approval of 2026-11-13). Nothing replaces them in
this package.

## States and transitions

Turn, Request and Item transitions are those of `first-codex-turn.md` and
`durable-history.md`, applied to the Session a command or provider update names.
New or changed here:

| State | Trigger | Result |
| --- | --- | --- |
| Store with the first schema | Open | Migrate in one transaction to the new schema, then run recovery. Session, Turn, Item and Request ids, content, order, receipts and Request outcomes are identical afterwards. Stored events and effect intents are not carried over. |
| Migration fails | Open | The file is unchanged and the existing storage error is shown. No partial migration, no empty replacement. |
| Any number of Sessions | Start a Session from the draft | Create a Session and its first Turn and start its own provider runtime. Other Sessions are unaffected. |
| A Turn is active in workspace W | Start a Session in W | Refused with a visible reason naming the busy folder (D-30). Nothing is created and no runtime starts. |
| Turns active in different workspaces | Provider updates, Stop, answers | Each applies only to its own Session. Stopping or failing one leaves the others working. |
| Session started | Draft | The draft keeps its workspace and selection for the next Session. |
| Several Sessions stored | Launch | The list shows all of them. Recovery interrupts every Turn that was active and expires every live Request, in all Sessions, before anything is shown. Terminal Sessions are untouched. The new-session draft is the launch view; no Session is selected until the user picks one. |
| Session shown | Select another Session | The other Session's detail is read at a sequence and shown; later updates for it apply in order. The first Session's runtime and stream continue. |

## Commands and events

Commands, each with a command id:

- Configure the new-session draft (unchanged behavior, no longer refused once a Session exists).
- Start a Session with a first message, using the draft. Replaces "submit first message".
- Stop a Turn and answer a Request, naming the Session.
- Connect: returns the Session summaries in list order, the draft, the storage state and a sequence, and subscribes to later updates.
- Read one Session's detail.

Live updates, each with the next sequence:

- A Session summary was added or changed.
- A Turn, an Item or a Request changed. The update carries that one entity and the id of its Session.
- Content was appended to an Item's text or to its command output. The update carries the Item id and only the appended fragment.
- The draft or the storage state changed.

The list order is newest Session first.

## Invariants

1. A commit writes only the rows of the entities that changed and the command receipt. Completing an Item in one Session writes nothing belonging to another Session and does not rewrite earlier Items of its own.
2. A streamed fragment crosses each boundary once. From the adapter to the engine and from the engine to the UI, a text or output delta carries the fragment, never the accumulated body. A live update never contains another Item or another Session.
3. The cost of applying one provider update does not grow with the amount of stored history.
4. The existing durability rules hold unchanged: a command's state changes and receipt commit together before its provider effect starts or success is reported; a provider observation that changes durable state commits before it is reported as saved; unfinished text, command output and change bodies are never stored in any form.
5. Ids and Item positions are never reused. Item order within a Session is the same before and after restart and migration.
6. A detail read is consistent with the stream: an update for that Session at or before the read's sequence is not applied again, and none after it is lost. Selecting a Session needs no reconnect.
7. A command naming a Session, Turn or Request affects only that one. An answer or Stop for one Session never reaches another Session's runtime.
8. Reading the list or a Session's history starts no provider work, whatever the provider's availability.
9. Store writes and provider waits do not block the window's main thread.
10. Explicit Quit and failure cleanup release every Session's owned runtime; the existing ownership guarantees apply per runtime.

## Failure modes

- **Migration or schema errors:** as in `durable-history.md`. A store newer than this schema is refused untouched.
- **Write failure:** as today, but scoped truthfully: the failed transition is withheld, new work and answers are refused, and all active runtimes are released best-effort. The last committed history of every Session stays readable.
- **Application loss with several active Turns:** each is interrupted on recovery with the existing notice; repeated restarts change nothing further.
- **Stream gap or lag:** the UI reconnects and reads again; no update is applied out of order.

## UI

- The sidebar lists real Sessions, newest first, with the current row marked and each row showing its latest Turn's state. A Session with a pending Request shows that it needs the user even when it is not selected.
- "New session", the first sidebar entry, shows the draft with the composer. Sending the first message creates the Session and selects it.
- On launch the new-session view is shown, with every Session listed in the sidebar. If a home page is added later it takes this place.
- The timeline renders a Session's Turns in order from the detail.
- On a Session that already has a Turn, the composer is read-only and says follow-up messages are not available yet.

Project groups, pinning, rename, delete, unread and search stay fixtures.

## Acceptance

Existing A1–A6, C1–C6 and H1–H5 keep passing through the new commands and
store; H5's transaction case checks the new rows and the receipt. New cases use
the actual app, a real store and the scripted external peers unless marked
headless.

| Id | Scenario | Required evidence |
| --- | --- | --- |
| N1 | Open stores written by the first schema | A completed Turn with an approval receipt shows identical ids, text, order, selection and outcome, with no provider traffic; the file is at the new schema. A store captured with an active Turn and a pending Request migrates and then recovers exactly as H2/H3 expect. A migration forced to fail midway leaves the file byte-identical and shows the error. |
| N2 | New Session beside old history | From a migrated store: New session, setup, first message. The new Session works while the old one stays readable; selecting each shows its own history. After Quit and relaunch the new-session view is shown and both Sessions are listed and open with the same ids. |
| N3 | Switching while streaming | During an active Turn, select another Session and return, and reload the renderer once. No Item is missing or duplicated; a pending approval answered after returning reaches the right runtime once. The other row shows that it needs the user while unselected. |
| N4 | Two workspaces, one workspace | Turns run at the same time in two workspaces; Stop on one leaves the other to complete, with approvals correlated to their own Session. Starting a Session in a busy workspace is refused visibly and starts nothing. |
| N5 | Loss with several Sessions | Kill the host with one Turn active and another Session completed. Relaunch interrupts only the active one; a second relaunch is identical. |
| N6 | Proportional cost (headless, real store) | With a large seeded history, audit INSERT/UPDATE/DELETE across every product table, including receipts, owned runtimes and metadata. Prepared-Item deltas write nothing; completing the measured Item updates only that Item, its Session and sequence metadata. A long stream of deltas produces updates whose size follows the fragment, and finishes within a bound the first implementation misses by a wide margin. Record the measured numbers. |

One real-provider run of H6 and of L2 on the delivered build confirms that the
changed ingest path still carries real Codex work and a real approval.

## Differences from the reference

T3 Code keeps an event log with pruning, an outbox and a decider. Sphyrna stores
current state and receipts only and adds an event log when something needs to
read one. Session list and detail share one connection instead of separate
subscriptions. Parallel commits across Sessions are not required; ordering per
Session is.

## Open questions

None. Owner answers of 2026-11-13, already applied above:

1. Turns may run at the same time in different workspaces.
2. Launch shows the new-session view, not a Session. Which Session is selected is view state and is not stored.
3. The draft keeps its workspace and selection after a Session starts.
