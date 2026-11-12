# Durable-history implementation brief

Status: agreed and assigned to the existing implementation chat on 2026-11-12.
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
