# Durable history

Status: agreed

## Purpose

Keep committed conversation content and control state readable across restart and provider loss. Workspace file contents have a separate lifetime.

See [testing](../testing.md) for prior evidence and limits.

The accepted baseline uses one local SQLite store with schema v4: Projects, Sessions, Turns, Items, Requests, command receipts, owned-runtime records and sequence metadata. The provisional [settings storage](settings-storage.md) and [provider registry](provider-registry.md) foundations extended the source to schema v6 (the current source is schema v17, below); their engine evidence and connected acceptance are separate from that baseline. One application owns a store at a time. The host supplies the application-local data directory; UI and adapters do not write it. There is no stored event log or process-bound effect-intent outbox (D-27). A2 introduced schema v8 normalized history with summary/indexed-recovery startup and bounded control/page/text reads. The [paged-history foundation](paged-history.md) has an accepted baseline with documented verification limits. The prior eager full-history read boundary is historical.

## Entities and ownership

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
- One exception keeps shown text: when the provider settles a Turn as
  interrupted after Stop, or as failed, each still-streaming assistant message is
  stored in the same terminal transaction as a completed message holding exactly
  its accepted text (T3 Code ends streaming messages the same way), so the
  reply the provider also keeps in its own conversation stays readable. The Turn
  keeps its interrupted or failed status. Unfinished reasoning, plans, command
  output and diffs are still not saved. Quit, crash and application loss are not
  provider settlements: recovery still omits unfinished text and shows the
  application-closed or lost-connection notice (GEN-285).
- A restored unfinished message need not retain an empty bubble. Explain that
  unfinished message content was not saved, only when some was lost: a stopped
  reply that kept its shown text says nothing. Retained work without a confirmed
  result shows outcome unconfirmed; never infer success from a Turn's outcome.
- The engine does not prune individual history entries or receipts. If the
  user enables [archive retention](session-archive.md#commands-and-events),
  expiry deletes the archived Session and its delegated descendants, even
  when a descendant has no expiry of its own. Automatic deletion defaults to off.
  Bounded live subscription buffers do not affect saved history.

## Transactions and recovery

Closing a live Turn publishes its pending Request updates in arrival order.

Changed entity rows and any command receipt commit atomically before publication, success acknowledgement or provider effects. Live unfinished fragments publish incrementally and are not written to SQL; provider observations that change durable state commit before being reported as saved. Retried command ids return their recorded result across restart without another effect. With an unchanged draft, Enter retries an unconfirmed Send or Queue using its original command id, even when the active Turn changes what Enter would normally do. A Steer retry also matches the Turn it targets. After that Turn settles, the original primary or alternate shortcut still resolves the missing Steer receipt before starting new work on an unchanged draft. An edited draft, an existing different action (such as Steer), or a Steer to a different Turn gets a new command id. Once a receipt is resolved, typing the same text again starts a fresh submission. A refused alternate action leaves the original command available to retry (GEN-150, GEN-183). The retry identity is saved with the draft before dispatch and survives a renderer reload (GEN-285). What is saved is the complete command, so a retry submits it unchanged and receives its recorded receipt even when steering or the next model is unavailable by then; a refusal before dispatch saves nothing (GEN-285). Stale Request answers are rejected. A selected response and a native response write are not atomic; retain uncertainty rather than resending or claiming execution.

Migration to v4 is transactional: a failure leaves the old file intact, and unknown newer schemas and corrupt stores are refused without replacement. Legacy migration preserves ids, order, completed content, receipts and Request outcomes; stored events and process-bound effects are not carried forward. v3 migration introduces Projects without inferring them from existing workspaces.

The provisional v5 migration adds settings, and v6 adds a provider-instance
owner for runtime records, backfilling earlier records as `default`. Migration
steps share one transaction, preserve existing data and follow the same
non-destructive rules on failure or unknown newer versions.

Schema 11 adds provider-origin work without rewriting older rows. Saved Turn
headers and queue entries without the new fields default to user work.
A provider-origin Turn commits with a leading task notice and no user Item.
A Codex continuation's queue entry commits with the confirmed task exit.

Schema 12 adds [Session archive](session-archive.md) state to the saved Session
summary without rewriting older rows: a summary without it is unarchived.
Publishing schema 12 keeps an older reader from listing an archived Session as
active and accepting work for it.

Schema 13 adds [Session worktree bindings](session-worktrees.md). Schema 14
links [native children](provider-subagents.md) to their subagent Items.
Schema 15 stores agent request receipts. Schema 16 adds delegated task
records indexed by parent and child Session. The [delegation contract](session-delegation.md#state-the-store-holds)
owns lineage, receipts and retained results. Schema 17 permits a [fork](session-fork.md)
with no own Turn and saves lineage in the summary and native boundaries in
Turn headers. Older readers must refuse this store. See `history_store.rs` in
`bytebite-code-engine` for the migration sequence.

Startup recovery interrupts every active Turn, expires live Requests and is idempotent. It does not replay effects. History is readable without provider availability and while owned-runtime recovery runs. Before any new provider work, application-owned runtime records are reaped; failure retains the record and refuses work. Cleanup identifies only owned work, not unrelated processes. This does not undo workspace changes or prove their cessation at the instant of host loss.

Recovery saves the interruption and settles lost Requests before exposing any
[restart continuation](session-continuation.md#restart-continuation).
Explicit Quit durably marks active Turns interrupted before waiting for runtime
cleanup. A subsequent process loss during that cleanup therefore keeps work
held. The saved Turn includes recent automatic continuation provenance so the
retry limit survives process loss.

D-39 adds a separate passive provider check at application startup, described in
the provisional [provider-check spec](provider-checks.md). It may inspect version,
account, policy and catalog after owned-runtime recovery; it must not resume a
conversation, start a Turn or replay a Request. Reading/selecting/reloading history
does not trigger additional provider traffic. Native recovery checks account for
and verify this startup lifecycle separately before asserting passive history
reads. Unavailable providers do not hide history, and failed storage still starts
no provider work. Earlier zero-traffic launch evidence predates this extension.

A failed write withholds the failed transition and success, exposes the error, rejects new work and answers, and releases active runtimes best-effort. Last committed history, message text and saved attachments remain readable, and selecting another Session stays available as read-only navigation: nothing is persisted, so no receipt is stored and unread flags keep their saved value. A read failure after the write fault makes history unreadable as on healthy storage, and a store that cannot be read keeps its own error; no empty-store fallback or repair occurs. The storage state names its fault, `writeFailed` or `unreadable`, so the app words it without reading the error: after a failed write the notice reads "Saving stopped" (saved history can still be read; restart to save new work) and the composer "Saving stopped. Restart ByteBite Code to send"; an unreadable store keeps "History unavailable" and "History is unavailable". When a Turn's runtime ends after the failed write, its bar keeps the saved Working or Stopping status. The timeline hides live activity, outstanding request prompts and the elapsed time, since no finish time was saved. If the connection is renewed or renewal fails, the same retained timeline stays in this saved state until a fresh control snapshot establishes its runtime status. Saved messages and tool history remain readable (GEN-154). Single-owner locking, bounded waits and transactional SQLite recovery protect application-process crash consistency, without an additional power-loss guarantee.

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

The local file-backed store uses SQLite WAL with FULL synchronization. A
diagnostic read transaction can stay open through a live history or runtime
commit. It sees its original snapshot until it ends. A competing writer still
has a [bounded wait](../architecture.md#current-durable-history-boundary).
The engine publishes only after commit and never resends a provider command
to recover from contention. An exhausted wait follows the failed-write policy.

For long inspections, use SQLite's backup API to take a consistent copy.
A reader can delay checkpointing and grow the WAL. Copying just the live
main file can omit committed work. Reopen the original path with its SQLite
sidecars during recovery. A hard link to the main file in another directory
does not include the WAL.

Schema v9 adds the original bytes and prepared content for
[message attachments](message-attachments.md). Attachment ownership commits with
the message or queued entry. Startup reclaims unclaimed draft data.

## Invariants and acceptance

Select checks by [change impact](../testing.md#select-checks-by-change-impact),
preserving the acceptance obligations below without requiring the full aggregate
for every change. Extend native acceptance using the
actual app, real database and external scripted provider. Native state, disk/SQL
observations and protocol/process traces are distinct evidence.

| Case | Required evidence |
| --- | --- |
| H1: completed history | First message, completed response/work/approval receipt, explicit Quit, relaunch and renderer reload retain exact ids, text, order, selection and outcome. Reading starts zero provider work; unavailable CLI/workspace does not hide history. |
| H2: interrupted streaming | One completed message followed by a distinct gated unfinished message; terminate the actual host process. Relaunch retains the first and accepted user text, omits unfinished content, shows application-loss interruption and unconfirmed work. A second relaunch is identical; no replay or duplicate notice. Inspect stored payloads as well as visible text. |
| H3: approval recovery | Crash with pending and with selected/submitted-but-not-resolved approval in separate deterministic phases. Relaunch shows no answer controls, preserves honest receipt/uncertainty and sends no new response. A stale answer command and duplicate prior command cannot execute a grant again. |
| H4: single owner and release | Start a second actual app against the same store: visible error, first app intact and no second runtime. After normal exit and forced owner termination, ownership is reacquirable without deleting a lock/data file. |
| H5: storage failure | Native startup with corrupt/newer/unusable disposable store shows explicit failure and preserves existing data. A focused real-SQLite transaction failure proves no partial entity/receipt commit and no forbidden provider start/response; demonstrate rejection rather than a mocked store method. |
| H6: actual Codex persistence | One completed Turn on gpt-6-luna / medium with a normal disposable file effect; Quit/relaunch restores that history without starting another Turn. Record actual file contents, ids/build/store and no-replay trace. Reuse previous provider permission evidence unless those paths change. |

Retain meaningful prior A/C lifecycle and R1–R4 regressions, updating only the
previous in-memory relaunch expectations to the new agreed persistence behavior.
Crash tests must clean only their known owned test processes and distinguish
application behavior from emergency fixture teardown. Do not leave detached
work or test apps behind. Native permission/tool blockers leave specific cases
unverified; no pass-through skips or security-setting changes.

## H-R1 clarification — terminal Item completion

A `turn/completed.items` array contains the Turn's current Items; the Turn ending
alone does not complete every Item. For commandExecution/fileChange entries,
only their own known terminal native status (`completed`, `failed`, `declined`
in the pinned Codex protocol) provides terminal-payload completion evidence.
`inProgress`, missing or unrecognized status remains unfinished, so its output
and diff bodies stay transient. An explicit `item/completed` event remains
independent Item completion evidence. Preserve the full authoritative terminal
message fallback already allowed above.

A stale unfinished terminal entry must not overwrite previously confirmed content, outcome, id or order. H2 terminal-interrupted and terminal-completed cover both Turn outcomes and ensure unfinished fragments stay absent from SQLite before and after relaunch, except the shown assistant text an interrupted or failed settlement keeps (see Persistence boundaries, GEN-285).

## Acceptance

Reopen committed history after process loss. Verify that interrupted work is settled without replaying effects and a failed write never publishes a successful transition.
