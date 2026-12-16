# J06 — History and recovery findings

Breadth ready for the M1 mock; depth records source research, not an agreed
new recovery spec. Research date: 2026-11-14. **Read** means inspected,
**observed** means run in this investigation, **inferred** means a conclusion or
recommendation. No runtime or provider was run for this dossier.

Sources: ByteBite Code `0b2c1e79371260b101d9bf5bf71d806b987c17e9`;
T3 Code `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`;
Orca `668089d638c0b72ddf43384696438f61b3b72193`. Both reference checkouts
matched their pins; reference paths are relative to the checkout.

The cited T3 `feature-lifecycles.md` declares **target V2 behavior**, not a claim
that every described path is implemented. Its design is read evidence for breadth;
real packages require implementation/provider traces in depth. Where code and
that document differ, the concrete implementation is recorded separately.

## Rows and scope

- **Read:** O10, O18 and S1–S4 in [inventory](t3code-inventory.md) and J06 in
  [the plan](../archive/mock-first-m1-run.md) keep provider-independent durable
  history, bounded older reads and recovery of interrupted Turns/Requests.
  Startup continuation is user-controlled and off by default; deliberate Stop
  is never automatically restarted. Latest 2–3 Turns and top-edge prepend with
  a stable reading anchor are the agreed breadth target.

## Breadth: states, transitions and presentation

- **Read:** T3 `docs/orchestration-v2/feature-lifecycles.md` distinguishes
  reopening persisted application history, resuming a provider conversation and
  recreating a lost runtime. Its recovery flow discards the live runtime handle,
  retains the native reference and resumes before the next provider work.
  [Paging findings](t3code-history-paging-findings.md) document cursor-based
  bounded reads and independent current control state in T3.
- **Read:** [surfaces](../design/surfaces.md) and
  [paging draft](../design/paging-states.md) show latest Turns first and a small
  top-edge spinner/message on reaching the loaded top; an older Turn is prepended
  without shifting the reading anchor. That replacement visual draft is pending
  review, not an approved fixture.
- **Inferred:** Mock flow: open a saved Session with no provider running; inspect
  latest history; scroll to the top, see loading, then an older Turn appears while
  the same content stays under the reader. Renderer reload preserves the selected
  saved Session. Simulate an app restart during work: show an interruption, not a
  completed answer; an eligible automatic continuation exposes Continue now and
  Cancel during the countdown, then work resumes only if not cancelled.
- **Read:** Orca presentation references are documented in
  [orca-screens](orca-screens.md) and
  [orca-timeline-findings](orca-timeline-findings.md); ByteBite Code's
  `apps/desktop/src/components/session-timeline/interrupted-turn-notice.tsx`
  implements a notice and optional countdown, with the engine owning continuation.

## Provider constraints

- **Read:** [session continuation](../specs/session-continuation.md) establishes
  Codex resume using its stored provider reference and original workspace, model
  and verified policy; history remains readable with no provider, and a Session
  with no confirmed reference is read-only. Missing provider history fails a
  follow-up without making a replacement conversation.
- **Read:** Anthropic documents resume by session ID; see
  [Claude protocol findings](claude-protocol-findings.md). **Inferred:** missing
  history behavior, effective policy verification and interrupted-work eligibility
  remain untested for the installed Claude CLI; mock capabilities cannot establish them.

## ByteBite Code today

- **Read:** [session continuation](../specs/session-continuation.md) and
  [durable history](../specs/durable-history.md) describe the implemented Codex
  continuation and persisted completed content; automatic continuation is not
  implemented. [Paging findings](t3code-history-paging-findings.md) note the
  current store loads full history and the proposed paged contract is draft.
  [The plan](../archive/mock-first-m1-run.md) preserves live partial text versus
  completed durable content; a mock reload must not claim all partial text persisted.

## Proposed source read model and actions

- **Inferred:** Source supplies selected Session identity, saved Turn overviews and
  content pages, older cursor/loading/error, current control state, continuation
  eligibility and reason, interrupted outcome and optional authoritative deadline.
  Actions: load older, retry, continue now, cancel scheduled continuation, send a
  fresh message. Preserve cursor/anchor and request identity through navigation.
- **Inferred:** Keep renderer reconnection separate from application restart:
  reconnect refreshes its authoritative snapshot; process loss must resolve
  interrupted work and no longer answerable Requests before offering continuation.

## Open choices and recommendation

- **Inferred:** Recommend storing the continuation deadline in the mock world,
  not a component timer, so navigation and retry share one countdown. Provider
  support and actual restart eligibility must gate it. Alternative client-owned
  countdown risks divergent transitions and can be replaced without changing UI.
- **Read:** [paged-history.md](../specs/paged-history.md) and
  [paged-history-contract.md](../specs/paged-history-contract.md) are draft and
  must be reconciled with the simplified D-38 interaction before real integration.

## Depth: failure, recovery and provider semantics

- **Read:** T3 `docs/orchestration-v2/feature-lifecycles.md` treats a Stop
  acknowledgement as a request, not terminal evidence; its interrupted/failed
  checkpoint may instead be recorded missing/error. ByteBite Code's continuation spec
  forbids replaying old work, reopening old Requests, or duplicating Items.
- **Inferred:** A failed older read should retain already loaded content and allow
  retry at the same cursor. A storage error must be distinct from no history;
  restart/process loss, missing native history and unanswerable Requests are
  separate causes. Exact persistence-failure and automatic-continuation policy
  remains to be specified and provider-tested.
- **Read:** In T3 `apps/server/src/orchestration-v2/ProviderRuntimeRecoveryService.ts`,
  startup retires process-bound effects and expires lost live Requests, while
  eligible persisted questions with valid text become answerable by a later
  message, not by the lost callback. A waiting checkpoint effect can remain
  replayable; this is not replay of a provider action. These are T3 implementation
  details, not permission to replay ByteBite Code's dead-process effects.
- **Read:** T3 `RestartContinuation.ts` selects the latest eligible running or
  waiting work, requires a strong native reference for the same provider instance,
  excludes blocking Requests and intentionally stopped work, checks for a newer
  Turn, and caps a rapid restart chain at three within five minutes. Its
  continuation prompt tells the agent to check uncertain state-changing effects
  before repeating them. **Inferred:** a fresh continuation is still new work,
  not proof an interrupted action did or did not take effect; ByteBite Code needs its
  own precise eligibility and countdown spec.
- **Read:** ByteBite Code `crates/bytebite-code-engine/src/lib.rs` recovery marks active
  Turns interrupted, expires their Requests, clears unfinished Item text/output
  and marks unfinished work unconfirmed. [Durable history](../specs/durable-history.md)
  retains completed content and last committed history; a write failure withholds
  the failed transition, refuses new work/answers and cleans up runtimes best
  effort. Renderer reload while the engine lives is different: live partial text
  remains available ([session lifecycle](../specs/session-lifecycle.md)).
- **Inferred:** Required integration evidence should crash/relaunch at pending
  approval, unconfirmed operation and partial text boundaries, retry older-page
  failure without a reading jump, and verify one countdown/cancellation across
  navigation. These are unrun scenarios, not new product acceptance claims.

## Integration reconciliation — 2026-11-14

- **Read:** At `c78501b`, `HistoryStore::load` in
  `crates/bytebite-code-engine/src/history_store.rs` reads full Turn/Item/Request payloads
  and all command receipts. `Engine::detail` clones the resident full Session.
  Current schema is v6, including settings and provider-instance runtime ownership;
  the older paging brief's v4 migration target is stale.
- **Read:** `queue.rs`, `question.rs` and `session_state.rs` add durable queue and
  answer state absent from the original paging draft. Current controls and pending
  Requests must remain independent of historical cache coverage. Historical
  question receipts need bounded answer/selected-label descriptors, preserving
  exact accepted answers and uncertain delivery from J05.
- **Read:** `SessionTurnWork` chooses the last completed assistant Item as the
  answer only after the Turn is terminal. Runtime cleanup occupancy outlasts
  terminal Turn status. Neither fact can be inferred from a partial page.
- **Read:** Existing `ChatMarkdown` uses `react-markdown` with GFM over one full
  string. Installed micromark 4.0.3 `stream.js` feeds chunks but emits compiled
  output at end; `lib/create-tokenizer.js` retains chunks/events. Merely feeding
  it bounded transport chunks does not establish bounded historical rendering.
  The large-body presentation seam remains unresolved; no parser replacement,
  body navigator or semantic index is adopted by this observation.
- **Observed:** The selected mock history run and a red/green application check
  on the [journey record](../journeys.md#r5-j06-paging-integration-in-progress)
  reproduce and fix stale older reads across selection. Recovery countdown
  ownership remains separate from page generations. These are mock checks,
  not measurements of the planned real history store.

## Focused alternatives after resume — 2026-11-14

The owner requested simpler, efficient disk/CPU alternatives while preserving
clean foundations. These are bounded experiments and implementation direction,
not native PH acceptance or owner-approved rendering changes.

- **Observed:** Stage A N6 records 22,457 logical trigger bytes when a 9.6 KiB
  completed message writes both the old JSON row and new normalized parts. The
  old audit recorded 10,500 bytes. Root inspected the source field mapping and
  the synthetic SQLite comparison script. For one 8.58 MB body and 1,000 bodies
  of 2,145 bytes, fresh simplified stores occupied 26,193,920 bytes with duplicate
  JSON plus parts, 13,365,248 with parts only, and 12,701,696 with one BLOB per
  field. The experiment uses warm reads and simplified schemas; it is not the
  application store or an immediate post-migration disk-reclamation claim.
- **Inferred, selected engineering direction:** keep the reviewed chunk/keyset
  design and make normalized Turn/Item content canonical at cutover. Remove
  duplicate payloads only after exact typed reconstruction and atomic rollback
  proof. Keep complete original Requests, current control state and indexed
  receipt lookup. Avoid a historical engine cache. A single BLOB adds handle/
  value-size constraints for a small storage gain in this experiment. Original
  JSON plus substring reads cannot bound decoded text or nested-array access.
  Freed SQLite pages may remain allocated for reuse; no VACUUM policy is added.
- **Observed:** the installed `react-markdown` parser/GFM/HTML-tree pipeline in a
  disposable Node process took about 27 ms for a 64 KiB plain paragraph and
  284 ms for 1 MiB; the latter reached roughly 314 MiB peak RSS. With an explicit
  256 MiB V8 heap limit, a 20 MiB paragraph exhausted the heap. A repeated rich
  block sample took about 181 ms at 64 KiB; its 1 MiB case exceeded the 15-second
  deadline. These exclude DOM layout, WebKit, IPC and app styles. Memoization or
  a worker can avoid repeat work or move it off the UI thread, but do not alone
  bound the first historical body parse or its retained representation.
- **Read:** [pulldown-cmark's documentation](https://docs.rs/pulldown-cmark/latest/pulldown_cmark/)
  and [source README](https://github.com/pulldown-cmark/pulldown-cmark/blob/master/README.md)
  expose a Rust pull-event parser with source offsets (retrieved 2026-11-14).
  **Observed:** a disposable, release-built 0.13.0 probe scanned the same 20 MiB
  paragraph in about 9 ms at 22 MiB peak RSS, and the rich-block sample in about
  155 ms at 276 MiB peak RSS. It retained the full source and consumed events
  without building an HTML tree, so these are **not equivalent rendering results**
  or bounded historical reads. One giant paragraph still produces a giant event.
  CommonMark/GFM parity, safe URL/HTML handling and virtualized ordinary rendering
  remain unproved. No parser/index replacement is selected or added to the app.
- **Observed compatibility counterexample:** installed remark/GFM turns the bare
  `www.example.com`, `https://example.com` and `me@example.com` sample into three
  links. The disposable pulldown-cmark probe with all options emits a plain text
  event for that sample. Its speed result therefore cannot justify a drop-in
  replacement. The current Markdown behavior remains the comparison target;
  the raw text/page client work proceeds independently.
- **Observed UI accounting cost:** in the actual isolated text-cache class, 100
  one-byte appends alongside 96 unchanged 64 KiB chunks took 84.98 ms elapsed /
  88.75 ms CPU before caching encoded sizes. A per-instance WeakMap of sizes for
  immutable descriptors/chunks reduced this sample to 1.16 ms / 1.35 ms. The
  encoded retained total stayed exactly 6,315,593 bytes; the 0/32-chunk samples
  also retain identical accounting. Weak keys do not retain evicted payloads.
  This small change avoids re-serializing unrelated history without adding a
  second content cache or changing the 16 MiB/1,000-entry bound. Nine focused
  text-cache checks and independent review pass. Scripts/results are
  `sphyrna-text-cache-cost.mjs`, `sphyrna-text-cache-cost-before.json` and
  `sphyrna-text-cache-cost-after.json` in the artifact directory below. Node
  26.9.0, headless cache accounting only: these are not native streaming,
  Markdown parsing or DOM-layout timings.

**Owner clarification, 2026-11-14:** hundreds of pages in one chat message are an
outlier the owner would exchange as an `.md` file. A special renderer for that
outlier is not the M1 target; preserve normal Markdown and prioritize ordinary
long-history paging/cache/CPU behavior. No plain-text fallback or automatic file
export was selected. Existing stored content remains intact; this clarification
does not remove the bounds for large Turns, output, diffs or read transport.

Reproducible scripts, exact outputs and failed-case stderr are under the ignored
`artifacts/history-alternatives/` directory. The Rust experiment used a disposable
Cargo cache under `/private/tmp/sphyrna-markdown-probe.et5hzk`; it installed no
provider and changed no project dependency or global configuration. No reference
checkout was executed or modified. Raw byte slices are still not independent
Markdown documents; the rejected body navigator/copy redesign remains withdrawn.
