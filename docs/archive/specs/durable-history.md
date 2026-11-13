> Historical record, archived 2026-11-13. Original location: `docs/specs/durable-history.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](../README.md), [current status](../../status.md), [open work](../../backlog.md).

# Durable history

Status: implemented (coordination accepted H1–H6 and H-R1 correction on 2026-11-12; evidence and limits in `../durable-history-brief.md`).
Source: D-14, D-24 and D-25; inventory O1/O3/O7/O18 and S1–S4 within the
bounds below. T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`:
`apps/server/src/orchestration-v2/EffectOutbox.ts`,
`ProviderRuntimeRecoveryService.ts`, `assistantStreaming.ts`, and
`apps/server/src/persistence/Sqlite.ts`, `apps/server/src/serverOwnership.ts`.
Reference behavior is evidence, not a required Rust structure.

## Store shape superseded by Session foundation

`session-foundation.md` (D-27) replaces the one-Session limit, JSON projection,
stored events/effect intents and whole-Session live updates with schema v2 entity
rows, multiple Sessions, per-entity updates and content fragments. Its migration
preserves this package's completed-Item, receipt, ownership and recovery guarantees.
H5 now checks entity rows and receipts in one transaction. Launch shows the draft;
history is opened explicitly from the list. The descriptions below retain the
original package boundary and are historical where these shapes differ.

## Recovery extended by Session continuation

`session-continuation.md` extends recovery with schema v3 owned-runtime records.
Before provider work, the application durably records the exact job and then its
validated coalition/boot identity; a later launch reaps only those records before
allowing work. Reading saved history remains provider-free and does not wait for
reaping. Failed reaping keeps its record and refuses new work. This does not undo
workspace effects or prove they stopped at the instant of host loss. H cases keep
the original history checks; T5/LT2 own proof of application reaping, separately
from the older crash fixture's emergency teardown. The composer can send on
Sessions with a confirmed provider reference; older Sessions remain read-only.

## Purpose and scope

Keep the current Session and its first Turn readable after Sphyrna quits or
crashes. Persist completed messages and the durable metadata needed to explain
interrupted work and approvals truthfully. This is the first subset of roadmap
step 5, not completion of durable Sessions as a whole.

One Session and one Turn remain the current product limit. Sending another
message, provider resume, multiple Sessions, project management, history deletion,
search, retention policy, checkpoints/revert and another provider are excluded.
No migration from a previous in-memory development process is promised. Files
changed by a provider remain changed independently of saved application history.

## Entities and ownership

- The engine owns the local store, schema migrations, command receipts and saved
  Session/Turn/Item/Request identities. The host supplies an application-local
  data directory. UI/adapters never write the database.
- One running application owns a store for its lifetime. Another application
  opening the same store receives an explicit error and cannot launch provider
  work or change that store. A terminated owner's lock must release without
  deleting data or manually removing a stale PID file. Aliases of the same local
  store must not create independent writers.
- Storage availability is observable: a failed store is not an empty history or
  a silently selected in-memory mode. Error presentation identifies the problem
  and local path without exposing secrets.
- Saved Session fields include workspace, provider, title, app ids and order.
  Turn fields retain selection/mode, timestamps and outcome. Item ids, kind,
  provider reference and original relative order survive restart. Approval
  receipts retain target, offered options, selection and submission uncertainty.
- Provider authentication, complete private CLI configuration, process handles
  and live response permits are not durable application data. A stored provider
  reference never makes an old native approval answerable.

## Persistence boundaries

A completed message means the provider has finished that Item, not necessarily
that the whole Turn has ended. The accepted user message is complete immediately.
For Codex, distinguish `item/completed` from `item/started` and deltas. A final
message included in authoritative terminal data is complete. The scripted fake
must expose equivalent completion evidence; an interrupted stream is not complete
merely because the runtime closes. A terminal Turn payload does not complete work
whose own native status is still nonterminal, and such an unfinished entry must
not overwrite already confirmed Item content.

- Live assistant/reasoning text and command-output fragments remain in memory.
  Preserve existing smooth streaming and renderer-reload behavior while the
  engine is alive. Do not store these fragments indirectly in an event payload,
  projection snapshot, diagnostic table or shutdown flush.
- Store a completed message's full authoritative content atomically. A completed
  message earlier in a still-active Turn must survive a later crash. Preserve its
  app id/order when reconciling final provider content; no duplicate replay text.
- Persist active Turn identity/state, work Item metadata, pending Requests and
  chosen responses at their meaningful boundaries. Completed work output and
  file-change descriptions can be saved when their Item finishes. Metadata needed
  to explain a pending approval is durable even though that work has not finished.
- A restored unfinished message need not retain an empty bubble. Explain that
  unfinished message content was not saved. Retained work without a confirmed
  result shows outcome unconfirmed; never infer success from a Turn's outcome.
- No automatic deletion/pruning of saved history, receipts or persisted events.
  Live subscription buffering may remain bounded; that is not history pruning.

## Commands, events and effects

The existing first-message, Stop, answer, configure and subscription surface stays
bounded. A durable state transition commits its event/projection changes, command
receipt where applicable and process-bound effect intent in one transaction.
Only after commit may provider start/interrupt/answer effects be dispatched and
success acknowledged. Keep this mechanism local to the current commands; a
reusable workflow framework or general replay engine is not part of this slice.

Provider observations that change durable state commit before they are reported
as saved. Pure streaming updates may still publish only to the live connection.
The durable projection/event payload must be built from the saved subset, not by
serializing the live snapshot with unfinished text. Event/Item order remains
consistent across commits; stored identifiers/sequences are never reused.

A duplicate command id returns its recorded result across restart without a
second effect. A new command addressing an expired historical Request is rejected.
A stored selection or a socket write acknowledgement does not prove the requested
operation actually ran. Persisting a response and sending it to a native process
are not one atomic operation; recovery must preserve that uncertainty.

## States and transitions

| State | Trigger | Result |
| --- | --- | --- |
| New store | First open | Acquire ownership, migrate atomically and show the existing empty setup flow. No provider Turn starts. |
| Saved terminal Turn | Relaunch | Show saved history and truthful completed/interrupted/failed status, without provider setup being a prerequisite to reading. Do not re-run model work. |
| Active Turn | Completed Item | Commit full completed content and metadata; later streaming Items remain transient. |
| Active Turn | Explicit Quit | Release owned runtime through the existing shutdown path, persist truthful interrupted/closed state and unanswerable Requests, then close. Do not turn partial text into completed text. |
| Active/Stopping Turn saved | Restart after process loss | Before publishing history, close the Turn as interrupted by application loss; expire remaining live Requests and retire process-bound effects. Explain missing unfinished text. |
| Pending Request, no selected response | Recovery | Unanswerable expired receipt; no approval is invented. |
| Selected response without final native closure | Recovery | Unanswerable receipt retaining selection and uncertainty that a response may have been sent; operation outcome remains separately known or unconfirmed. No resend. |
| Resolved/cancelled/expired Request | Relaunch | Keep its settled receipt; do not resurrect choices or change a confirmed outcome. |
| Store owned by another app | Open | Visible actionable error; original owner and history remain unaffected. |
| Storage write/commit failure | Command or provider update | Expose failure, withhold unsaved success, reject new work/answers and stop/release active runtime best-effort. Keep last committed history. No silent data reset or fallback. |

Recovery is idempotent: repeated restarts do not duplicate interruption notices,
receipts or Items. No start, approval response, steer or interrupt effect from a
dead application run is replayed. No model, thread/start, turn/start or response
write is needed to render saved history, even if the CLI/account/workspace is now
unavailable. The existing first-message limitation remains clear in the composer.

A process-loss marker describes Sphyrna losing its runtime connection; it does
not prove a provider operation stopped at the exact crash instant or undo disk
changes. Runtime/crash cleanup observations must be recorded separately. Do not
represent this history slice as new OS-level crash-containment assurance.

## Store and failure modes

Use the owner-approved rusqlite with bundled SQLite (compatible pinned version
recorded in the implementation), one engine writer and the host's application
local-data directory. Use schema versions and transactional migrations; an
unknown newer schema, corrupt store or failed migration produces a clear error
without deleting/replacing the user's database. No ORM, connection pool, remote
store or automatic repair/import is needed. Keep SQLite/locking details in the
engine and platform path lookup in the host.

Accepted transitions must survive application-process termination after their
commit. SQLite crash consistency is required; this slice does not make an extra
hardware power-loss guarantee. Record the actual journal/synchronous choices.
Bound startup ownership and write waits so failure becomes an error, not an
indefinite frozen window. Ordinary development defaults to its own application
store; every acceptance scenario uses an explicitly isolated disposable store.
The normal app has no test-only data-path selector, failure injection or listener.

## Invariants and acceptance

The existing aggregate check remains required. Extend native acceptance using the
actual app, real database and external scripted provider. Native state, disk/SQL
observations and protocol/process traces are distinct evidence.

| Case | Required evidence |
| --- | --- |
| H1: completed history | First message, completed response/work/approval receipt, explicit Quit, relaunch and renderer reload retain exact ids, text, order, selection and outcome. Reading starts zero provider work; unavailable CLI/workspace does not hide history. |
| H2: interrupted streaming | One completed message followed by a distinct gated unfinished message; terminate the actual host process. Relaunch retains the first and accepted user text, omits unfinished content, shows application-loss interruption and unconfirmed work. A second relaunch is identical; no replay or duplicate notice. Inspect stored payloads as well as visible text. |
| H3: approval recovery | Crash with pending and with selected/submitted-but-not-resolved approval in separate deterministic phases. Relaunch shows no answer controls, preserves honest receipt/uncertainty and sends no new response. A stale answer command and duplicate prior command cannot execute a grant again. |
| H4: single owner and release | Start a second actual app against the same store: visible error, first app intact and no second runtime. After normal exit and forced owner termination, ownership is reacquirable without deleting a lock/data file. |
| H5: storage failure | Native startup with corrupt/newer/unusable disposable store shows explicit failure and preserves existing data. A focused real-SQLite transaction failure proves no partial projection/event/receipt/effect commit and no forbidden provider start/response; demonstrate rejection rather than a mocked store method. |
| H6: actual Codex persistence | One completed Turn on gpt-6-luna / medium with a normal disposable file effect; Quit/relaunch restores that history without starting another Turn. Record actual file contents, ids/build/store and no-replay trace. Reuse previous provider permission evidence unless those paths change. |

Retain meaningful prior A/C lifecycle and R1–R4 regressions, updating only the
previous in-memory relaunch expectations to the new agreed persistence behavior.
Crash tests must clean only their known owned test processes and distinguish
application behavior from emergency fixture teardown. Do not leave detached
work or test apps behind. Native permission/tool blockers leave specific cases
unverified; no pass-through skips or security-setting changes.

## Differences and open questions

T3 Code uses throttled partial-message persistence, a broader recovery/outbox
system, multiple threads and maintenance/pruning. This slice stores completed
messages, has one Session/Turn, no provider resume or automatic retention, and
only the transactional/effect invariants needed by existing commands.

No owner decision remains for this bounded slice. Provider resume and subsequent
messages, retention policy, multi-Session behavior and broader crash containment
remain later packages; discovery of a material new choice is a reported blocker,
not permission to expand this assignment.

## H-R1 clarification — terminal Item completion

A `turn/completed.items` array contains the Turn's current Items; the Turn ending
alone does not complete every Item. For commandExecution/fileChange entries,
only their own known terminal native status (`completed`, `failed`, `declined`
in the pinned Codex protocol) provides terminal-payload completion evidence.
`inProgress`, missing or unrecognized status remains unfinished, so its output
and diff bodies stay transient. An explicit `item/completed` event remains
independent Item completion evidence. Preserve the full authoritative terminal
message fallback already allowed above.

A stale unfinished terminal entry must not overwrite a previously completed
Item's content, outcome, id or order. Native H2-terminal-interrupted and
H2-terminal-completed exercise both overall Turn outcomes, command/file work,
prior completed Items and final-message/confirmed-work fallback. Their SQLite
payloads and database bytes must omit the unfinished fragments before and after
Quit/relaunch. H-R1 evidence and review state are appended to
`../durable-history-brief.md`; original delivery evidence remains historical.
