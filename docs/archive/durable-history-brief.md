> Historical record, archived 2026-11-13. Original location: `docs/durable-history-brief.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](README.md), [current status](../status.md), [open work](../backlog.md).

# Durable-history implementation brief

Status: implemented and accepted after H-R1 correction (2026-11-12), checkpointed in `b9901fe`. H1–H6 are accepted; full step 5 remains partial. The final "Coordination acceptance" section records evidence and limits; assignment/delivery sections below are historical.
Scope: `specs/durable-history.md`, the first bounded subset of roadmap step 5.

## Goal and context

Make the current Session/first Turn readable after native-app restart using real
SQLite persistence, completed messages only, and truthful recovery. The owner
accepted this work overnight; D-24/D-25 and the spec settle the product/storage
choices. The first Codex package including R1–R4 and the concurrent-discovery follow-up has passed coordination review; its baseline commit is `27b69fa`.
Do not reopen that scope or implement a second message/provider resume.

Continue in the existing implementation chat on GPT-6.1 Sol / max. Work from this
brief, the spec and owning repo docs, not earlier transcripts. Coordination owns
planning/review, and you own implementation/tests/revisions. You are not alone in
the checkout: do not overwrite/revert others' changes. No additional chat or agent
is required. `overnight-2026-11-12.md` remains exclusively coordination-owned.

## Read and preserve

Read AGENTS/status, the durable-history spec and D-24/D-25, architecture's command/
commit/effect boundary, testing policy and the engine-slice workflow. Inspect the
current engine, provider vocabulary and native harness before choosing the change.
The reference material has already been investigated; reopen only the relevant
source if a concrete implementation question remains. Existing reference checkouts
are read-only. Record copied/adapted material in THIRD_PARTY_NOTICES.

Take a fresh package baseline before code changes. Earlier source manifests,
red/green probes and native/live artifacts remain untouched. Use a separate
`artifacts/review/durable-history/` delivery. Record base commit, changed files,
tested source/build identity and isolated store locations. Before editing, create the package branch `codex/durable-history` from the
committed plan in this now-frozen checkout; coordination has released code writes
and will not switch branches or write your assigned paths. Do not commit or stage
while implementing: the owner authorized commits at meaningful reviewed package
boundaries, and coordination is the sole commit owner.

## Temporary connected ownership

| Paths | Responsibility |
| --- | --- |
| `crates/sphyrna-engine/` | Single-writer SQLite store/migrations/ownership, transactional command/provider ingestion, recovery and headless real-boundary regressions. |
| `crates/sphyrna-contracts/`, generated UI contracts | Minimal saved-history/storage/recovery state needed by the native flow; generated TypeScript only. |
| `crates/sphyrna-provider/`, `crates/sphyrna-codex/` | Explicit Item completion provenance needed for completed-message persistence, scripted scenarios and compatible normalization. Keep driver/engine boundary. |
| `apps/desktop/src-tauri/` | Local-data path and engine startup wiring, usable native failure presentation, isolated acceptance configuration. |
| `apps/desktop/src/screens/` and directly affected composites | Restored history, honest interrupted/unconfirmed state, unavailable-store presentation, existing style tokens/fixtures. |
| `tests/native/`, `scripts/`, workspace manifests/locks | Extend existing suites and isolated data-path handling; bounded H1–H6 evidence. |
| Relevant spec/brief/status/architecture/testing/AGENTS and notices | Record implemented facts and evidence without changing accepted behavior; step 5 remains partial/in review. |

Coordinate before changing an unrelated shared doc. No unrelated formatting,
new UI design, general storage framework, ORM/pool, new provider or settings work.

## Implementation guidance

- Pin the compatible local rusqlite version with bundled SQLite; the available
  0.41.1 primary docs were checked. Use a small engine-owned module with a concrete
  name. Keep the store path and Tauri types outside engine contracts where possible.
- Preserve the accepted transaction invariant. Current handlers mutate/publish
  state and dispatch effects directly; move only the needed paths behind an
  atomic commit and post-commit effect dispatch. No effect or accepted receipt
  may escape a failed write. Do not serialize transient streaming content into
  durable snapshots/events accidentally.
- Item completion is missing from the current generic update vocabulary: Codex
  sends both started and completed through ItemUpdated today. Introduce explicit
  completion evidence rather than equating a text update or Turn interruption
  with a finished message. Preserve completed Items from earlier in an active Turn.
- Restore history before starting any new provider work. Reading saved history
  must work with a missing CLI/workspace. Old live Request options stay disabled;
  retain selected/submitted uncertainty without inventing outcomes or replaying
  native writes. Persist recovery once so repeated restart is idempotent.
- Use real lifetime ownership locking, not check-then-write PID files. Reject a
  second owner and leave corrupt/newer stores untouched. Failure must be visible
  in the actual app, not only stderr or a panic. Record journal/synchronous policy.
- The previous R1 terminal/Stop/Quit guarantee must remain. A killed host is a
  separate condition: never claim history recovery proves OS-level crash cleanup.
  Crash-test teardown must identify and release only its own residual processes.
- Use isolated application stores for all native cases. Existing first-Turn
  limitations remain; adapt A6/C6's former empty-relaunch expectation to durable
  recovery instead of bypassing storage for the new cases.
- Keep normal builds free of test configuration, failure hooks and listeners.
  Test-only configuration must not change the real command/commit path.

## Checks and report

Follow H1–H6 in the spec. Establish restart/crash behavior in the running app
first, using actual SQLite and separate scripted peers. Add only high-value
headless checks for atomic rollback, duplicate receipt/effect ordering and exact
crash interleavings the UI cannot reliably schedule. Failure injection must cause
an actual SQLite failure; do not replace the store with a mock that returns Err.

Run focused checks while implementing and a combined `pnpm check` when ready.
Run H6 once on the delivered native build with `gpt-6-luna` / `medium`, selected
from the live catalog. Do not substitute a model if unavailable. There is no
numeric Turn cap, but no routine full live-suite replay: rerun other live cases
only if changed provider behavior or a concrete failure requires it. Persisting
and reopening one completed live Turn is the new live acceptance requirement.

Use the existing native WebDriver runner and shared same-byte process staging
(`scripts/process-staging.mjs`, `testing.md`). Every isolated store, workspace,
control file and trace must follow the staged disposable path; preserve evidence
back under artifacts before owned-stage cleanup. This avoids the verified rebuilt
launcher Documents-consent blocker without changing OS permissions. Do not create
a new named .app wrapper: extra CUA capture is unverified due to ScreenCaptureKit
-3811. If a genuine OS prompt still blocks a test, record the exact prerequisite
and continue independent work; never disable security or count a blocked case passed.

Send coordination one concise message at a concrete blocker or delivery. Do not
send routine progress or re-paste this brief. The owner explicitly authorized
bidirectional coordination with chat `01a1cbfa-54fd-7ec0-a943-b6922128f7c1`, host
`local`. A material unspecified choice is reported there, not silently expanded.

Final report: implemented/failed/unverified H cases; changes and why; source/build
identity; combined/native/live evidence; actual live Turn count; transaction and
recovery limits; any OS prerequisite. Freeze sources and release ownership for
coordination review. Passing your tests does not accept your own work. Revisions
remain in this chat; no next package until coordination assigns one.

Overnight boundary: 08:00 Europe/Istanbul, 2026-11-12. Do not open an additional
package after 07:15. Near the deadline save a precise, reviewable state and report
unfinished criteria honestly. No push, PR, provider install or global/account
configuration change is authorized.


## Implementation delivery — 2026-11-12

Implemented the agreed one-Session/first-Turn subset on `codex/durable-history`
from `0089911446d735a5d9ef648a5eaf2fa089f98c9e` (the committed plan above reviewed
engine baseline `27b69fa`). No staging, commit, push or PR. Sources are frozen
for coordination review; implementation releases connected write ownership.

`history_store.rs` owns SQLite and sanitizes unfinished content before SQL. All
current commands commit projection/event/receipt/effect intent before effects;
provider completion is explicit. Startup/normal Quit expire live response paths
and save truthful interrupted state without replay. Native history remains
readable with CLI/workspace absent; errors show the local path and disable work.
Concrete schema, ownership, journal and recovery details live in
`architecture.md`, "Current durable-history boundary"; native/headless test
mechanics live in `testing.md`, "Durable-history acceptance".

| Acceptance | Result and evidence |
| --- | --- |
| H1 | Passed: exact completed messages/work/settled approval receipt, IDs/order/selection/outcome after Quit/relaunch/reload; CLI and workspace removed, zero provider traffic. Light/dark × full/reduced appearance captured. |
| H2 | Passed: actual host SIGKILL after completed message plus distinct unfinished message/output; SQL payloads and database bytes contain neither fragment, completed message/user/IDs survive, application-loss interruption/unconfirmed work and idempotent second relaunch. |
| H3 | Passed: separate actual crashes with pending and submitted/unresolved approval; expired/no controls, selection/submission uncertainty retained, no resend. Headless real-process boundary additionally proves selected-but-unsubmitted state, durable duplicate receipt and stale-answer rejection. |
| H4 | Passed: three real second hosts fail direct/symlink/hardlink ownership while original Turn remains intact; ownership reacquired after normal Quit and forced host death. |
| H5 | Passed: native corrupt/newer/unusable stores preserve bytes and show errors; real SQLite trigger rollback leaves projection/event/receipt/effect rows unchanged and starts no thread/Turn. Headless answer/completed-Item write faults likewise withhold response/saved success. |
| H6 | Passed: exactly one actual `gpt-6-luna` / `medium` Turn creates `history-result.txt` with `SPHYRNA H6: SPHYRNA fixture 42` and newline; Quit/relaunch restores exact history, no additional provider traffic. |

Final combined check: `artifacts/check/2026-11-12T01-38-52.820Z/` (all eight
gates passed). Native A1–A6, C1–C6 and nine deterministic H variants all passed:
`artifacts/native/2026-11-12T01-39-35.753Z/`. Engine/contract process evidence:
`artifacts/engine/2026-11-12T01-39-27.177Z/` (17 substantive tests plus doc tests).
One explicit H6 run: `artifacts/native/2026-11-12T01-41-38.693Z/`.
Both native deliveries use host SHA-256
`db00e368ffe7cddfae8c911e49ea9f7256b21bb440868b41a6f3c9966a27e9b4`.
No L1–L4 replay; previous permission evidence remains on its prior recorded build.

H6 Session `7b391d48-e668-4ad2-9a03-6dadab9b2584`, Turn
`fc99f886-a800-4b1e-aa6e-1fad9f8a2e3a`; live store originally
`/private/tmp/sphyrna-i13cGa/run/history/H6/store/history.sqlite3`, retained under
the H6 artifact's `history/H6/store/`. Its workspace/file is retained under
`fixtures/sphyrna-H6-zdCqXM/history-result.txt`. Deterministic stores/traces and
SQL snapshots are under the matching native run's per-case `history/` folder.
Both process stages were removed only after archiving; all recorded owned PIDs
are gone. Crash cleanup is explicitly a separate fixture operation, not proof
that killing the host contains every OS/provider operation.

Separate package evidence: `artifacts/review/durable-history/before/` holds the
281-file baseline; `after/manifest.json`, `changes.json`, `changes.patch` and
`verification.json` identify delivered sources and builds. Earlier evidence is
preserved. Development attempts exposed whole-file ownership locking conflicting
with SQLite on macOS, fractional-millisecond JSON round-trip drift, the restored
composer's misleading setup text, and socket-inode archival failure. Each was
corrected before the final combined/live delivery; earlier attempt logs remain
in the package evidence directory.

Limits: macOS arm64 verified; Linux OFD ownership code and other OS builds are
unverified (unsupported ownership reports an error). Hardware power-loss durability,
provider resume, subsequent messages, multi-Session behavior, retention/pruning and
broader crash containment remain outside this package. No new OS permission was
needed or changed. Ordinary development from a protected folder may still need
the previously recorded macOS consent; extra Codex Computer Use capture remains
unverified from the earlier package, with no new `.app` wrapper or GUI claim.
Coordination review/acceptance is outstanding; do not mark full step 5 closed.

## Coordination correction H-R1 — terminal Item completion

Coordination review found one P2 correctness defect before acceptance:
`crates/sphyrna-codex/src/lib.rs` marks every `turn/completed.items` entry complete,
including command/file work whose native status is still `inProgress`. The
actual native reproduction saved and restored an unfinished command's output.
Review/evidence: `artifacts/review/durable-history-coordination/review.md` and
`terminal-probe/observed.json` there. Original H1–H6 evidence remains preserved.

The same implementation chat owns the bounded correction: adapter completion
provenance, the external scripted regression and directly required native case,
plus this delivery appendix/spec clarification. Keep final message fallback,
confirmed command/file success and all previous invariants. Do not promote
unfinished work or overwrite an already completed Item with stale unfinished
terminal data. No new store framework, product behavior or provider scope.

Show pre-fix failure and fixed native restart/SQLite absence, preserve earlier
completed content under a stale terminal entry, and run the combined check.
No routine L1–L4 repeat. Since final Item normalization changes, repeat H6 once
on the delivered build to confirm final real-provider history. Freeze and report
separate correction manifest/evidence for review. No stage/commit by implementation.

### H-R1 correction delivery — implementation

The terminal adapter now derives command/file Item completion from the pinned
native work status, independently of the Turn's outcome. In-progress/unknown
work emits an unfinished update, so the existing engine completion guard also
rejects stale unfinished entries for previously completed Items. The final
message fallback and native completed/failed/declined work remain authoritative.
No engine/store contract or other shared-doc change is part of this correction.

The external scripted peer and native H2-terminal-interrupted /
H2-terminal-completed cases cover new unfinished command output/file diffs,
stale entries for completed command/file Items, stable prior ids/content,
terminal-only final message and confirmed work. Observations include SQLite
payloads/bytes before Quit and after reopening, displayed unconfirmed work and
zero provider traffic during restored reading. No mirrored parser unit test.

Pre-fix red: `artifacts/native/2026-11-12T01-52-00.421Z/` on rebuilt unchanged
adapter source, host SHA
`b9f860374ce74bf0b30bb0c642410ea425ce39c1f41f1ea80e889446c225709b`.
`history/H2-terminal-interrupted/terminal-completion-observed.json` records both
new work Items incorrectly completed, leaked fragments in SQL/file bytes and
changed prior Items after restart. Fixed focused green:
`artifacts/native/2026-11-12T01-52-52.157Z/`; the same observation fields are now
false/empty for unfinished content and prior completed Items remain exact.

The separate correction baseline/evidence is
`artifacts/review/durable-history-correction/`; it captures 283 source files and
955 original-delivery/coordination evidence files before correction. Original
`artifacts/review/durable-history/` and recorded native/live/check/engine runs are
preserved, never overwritten. Final combined/live result and source freeze are
recorded below after verification.

H-R1 final combined gate passed:
`artifacts/check/2026-11-12T01-53-25.263Z/`; all 26 A/C/H native variants passed
in `artifacts/native/2026-11-12T01-54-08.307Z/`, including both new terminal
outcomes. Headless invariants remain green:
`artifacts/engine/2026-11-12T01-53-59.903Z/`.
The one requested H6 repeat passed in
`artifacts/native/2026-11-12T01-56-30.692Z/`, on the same host SHA-256
`4c6ebcdb5d2ff3059af4c58abc77e0cb55e95271f3bc0efe3f85282855f5f89d`.
One live Turn in this correction (two H6 Turns across the original delivery and
this revision); no L1–L4 replay. It wrote the exact expected line/newline, retained
all five Items and restored with no new provider traffic. Session
`5325868f-4016-4990-b205-3cfdd6ba6ac8`, Turn
`422e5527-3d21-4f84-a4b8-38fe95ac9f34`; store and protocol/process evidence are
under that live run's `history/H6/`, file under
`fixtures/sphyrna-H6-HdbpTr/history-result.txt`.

All red/green/combined/live stages and recorded owned processes were cleaned.
The completed-Turn restored screenshot was inspected: unfinished work is
unconfirmed without partial output, while final message and confirmed work remain.
Normal/native platform and broader crash/power-loss limits are unchanged.

Correction `after/manifest.json`, five-file `changes.json` / `changes.patch` and
`verification.json` are under `artifacts/review/durable-history-correction/`.
All 955 pre-correction evidence hashes match. Sources are frozen and bounded
write ownership is released for coordination re-review. No implementation
stage/commit/push/PR. Coordination owns status/other shared-doc updates and
acceptance; full step 5 remains partial.

## Coordination acceptance — 2026-11-12

Accepted after actual source/evidence review and H-R1 correction. Coordination
first reproduced the terminal work boundary defect in the running app, then
inspected the bounded fix, both native red/green cases, all 283 source hashes,
final aggregate/native results and the same-build live trace/file/restart result.
Review: `artifacts/review/durable-history-coordination/review.md`; final identity:
`correction-source-verification.json` in that directory. H1–H6 is accepted; full
roadmap step 5 is not complete. Total H6 model usage is two Luna/medium Turns.
Sources are frozen for the authorized local checkpoint. The next candidate is
the already agreed, bounded UI hover/focus verification debt, separately scoped.
