> Historical record, archived 2026-11-13. Original location: `docs/projects-and-sessions-brief.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](README.md), [current status](../status.md), [open work](../backlog.md).

# Projects and Sessions implementation brief

Status: agreed after strict review under the owner's conditional overnight authorization (2026-11-13). Implemented and accepted after actual native folder-picker follow-up and final combined checks (2026-11-13).
Scope: roadmap Group 2; `specs/projects-and-sessions.md` is agreed. The owner's
conditional overnight authorization permits this brief to become agreed after a
faithful strict review; that review found no scope or decision blocker. Implementation starts only after 1b is accepted; use its
accepted checkpoint as the base. New product decisions block the affected work.

## Goal

Replace the flat Session list with the Project view and a reusable new-session
target: Projects rooted at folders, plus Sessions directly in folders. Make the
specified Project and Session operations durable, keep existing history and
continuability, and show unread state as work happens. This is organization of
existing work, not a change to provider conversations or workspace files.

## Read first

`AGENTS.md`, `status.md`, `working-agreement.md`, `testing.md`,
`specs/projects-and-sessions.md`, `specs/session-foundation.md`,
`specs/session-continuation.md`, `architecture.md` (history and UI/engine
boundary), D-8, D-15 and D-30; `design/STYLEGUIDE.md`,
`design/engine-needs.md` (Sessions and the sidebar; New session), and
`reference/orca-screens.md` (Sidebar structure, New session flow and owner
answers 3, 8, 12, 13 and 17). The agreed spec controls where older needs or
fixture copy describe later features.

## Ownership

One implementation session owns the connected engine, contracts, host, screen,
tests and scripts for this package: `crates/`, `apps/desktop/src-tauri/`,
`apps/desktop/src/screens/`, `apps/desktop/src/generated/`, `tests/`, `scripts/`
and the docs listed below. The necessary existing composites and their fixtures
under `apps/desktop/src/components/session-list/`, `new-session/` and the
session titlebar may change to wire the specified controls. Record this
exception and shared-doc ownership in `status.md` before starting; no competing
writer on those paths. Coordinate a single owner for combined checks.

## What has to change

- **Store and migration.** Store Projects with canonical root, name, pin and
  manual position, and Session membership, title, pin and unread. Migrate the
  accepted 1b schema atomically. Existing Sessions remain folder-only, readable
  and retain IDs, history, Request outcomes, receipts and provider references;
  do not infer Projects from folders. Preserve the history store's existing
  locking, transaction and recovery guarantees. Enforce one Project per
  canonical folder, including duplicate add and promotion. A failed migration
  must not leave a partial store.
- **Commands and state.** Add the Project and Session commands in the spec,
  including draft target and promotion, with durable command receipts and live
  updates. Missing entity commands refuse without a change; repeated command IDs
  return their recorded receipt without a second change. Promotion attaches all
  folder-only Sessions for that canonical folder in one operation; Project
  removal detaches its Sessions in one operation. Neither contacts the provider
  or changes workspace files. A permanent Session deletion removes its history,
  Requests and associated receipts, refuses an active Turn, and leaves the
  deletion command's own receipt usable for idempotent retry. Do not delete a
  provider conversation or workspace files.
- **Selection and unread.** The current selection is screen state, while unread
  is durable. Selecting clears unread; explicit mark read/unread sets it. A Turn
  settling or Request appearing marks only an unselected Session unread. Carry
  selection to the point that makes this decision, and order selection, live
  updates and store commits so switching during an update cannot lose or
  spuriously create unread state. Preserve snapshot/detail sequence fencing and
  existing runtime isolation. Collapse is view state, not stored.
- **Ordering and targets.** Render pinned Sessions newest first, then Projects
  with pinned Projects first and manual order within each pin group, then
  folder-only Sessions newest first without a heading. A pinned Session appears
  only in Pinned; group headers count their Sessions. Activity must not reorder
  Sessions or Projects. Derive recent folders from folder-only Sessions. Drafts
  target a Project or a plain folder and keep provider setup and the existing
  busy-workspace rule. A missing Project folder leaves history readable and
  rejects new and continued work with the folder named.
- **Contracts and host.** Snapshot, Session summaries and per-entity updates
  carry the spec's fields; generate TypeScript from Rust and extend the wire
  coverage for the new commands and updates. Keep storage and engine work off the
  host UI thread and the engine independent of Tauri and UI types.
- **Screen and composites.** Map real data into `SessionSection`, `ProjectGroup`,
  `SessionRow`, `ProjectTile`, `SessionContextMenu`,
  `SessionDropdownMenuItems`, `SessionTitleEditor`, `DeleteSessionDialog` and
  `ProjectPicker`. Extend their existing props or fixtures only for this flow.
  `ProjectGroup` needs collapse and Project controls; `ProjectPicker` needs
  recent folders, the system folder chooser and Add project. Use the header `+`
  to start a draft in that Project. Reuse the same Session actions in the row
  and titlebar; hide fixture Fork and Archive, and correct the delete dialog's
  Archive/worktree copy to describe permanent Sphyrna-history removal. Project
  removal also requires confirmation. Tile colors and initials are UI-derived
  from existing tokens, not stored identity. Implement only ⌘N and ⌘↑/⌘↓
  (Ctrl off macOS) from answer 13, in list order, through the shortcut module.
  The Activity view and its settings and shortcuts remain later work. Follow
  the style guide's list, dialog, focus and reduced-motion rules.

## Order of work

1. After 1b acceptance, agree ownership and inspect its delivered schema and
   commands. Add contracts and atomic migration with genuine pre-Group-2 store
   evidence, including old continuable and non-continuable Sessions and a forced
   migration rollback. Do not reconstruct or replace history.
2. Implement transactional Project and Session operations, idempotent receipts,
   deterministic ordering and selection/unread behavior. Cover duplicate IDs for
   every new command kind and concurrent pin/move consistency headlessly, as the
   spec requires; exercise selection/update ordering where it creates a real race.
3. Wire snapshot, updates, target picker, sidebar, menus, confirmations and
   shortcuts to the actual host and engine. Keep existing provider flows working;
   update only obsolete acceptance expectations caused by the specified UI.
4. Run PJ1–PJ6 through the actual app and external scripted peers, then the
   combined checks on the final tree. Review the diff and evidence before the
   package boundary.

## Checks and report

- Run `pnpm check` on the delivered tree, using its native run as the `pnpm test:native` evidence for
  PJ1–PJ6, alongside the existing deterministic A/C/H/N and 1b cases. Add a
  focused case selector to the native runner and include the suite in the
  aggregate. No IPC mocks, store injection during flows, or fixture rendering as
  a substitute for an actual-app assertion. Record per-case results, relevant
  visible state, store contents, provider traffic and file effects under the
  existing native artifact convention.
- PJ1: add two Projects, duplicate a root, rename, pin and move; compare visible
  order and stored state after relaunch. PJ2: start in two Projects and a plain
  folder; verify groups, counts and each restored history. PJ3: rename, pin,
  unpin, unread on unselected settlement, select to clear and manual marks;
  organization actions produce no provider traffic. PJ4: promote two Sessions
  from one folder with identical IDs/history, then continue the continuable one
  using the scripted peer. PJ5: reject active deletion; confirm inactive
  deletion and Project removal, with preserved files, unaffected histories and
  no provider contact. PJ6: a missing Project folder keeps history readable and
  rejects new/follow-up work with its name while another Project still works.
- Headless tests must cover repeated command IDs for every new command and
  concurrent pin/move ordering. Use focused real-store regressions for migration,
  atomic failure and meaningful selection/update races; a regression must fail
  without the fix. Verify changed composite fixtures in light and dark as the
  style guide requires, separately from native behavioral evidence.
- No live model budget is needed for this package's specified acceptance. Use
  scripted continuation in PJ4. Any optional live call needs a distinct evidence
  purpose and is not a substitute for the deterministic cases.

Report each PJ case as passed, failed or unverified with its evidence path,
checks actually run, migration and recovery results, residual input or visual
limits, and any decision needed. Do not claim a case passed if a required visible
or durable outcome was not observed. Local checkpoint rules follow the active
owner authorization; no push, tag or PR.

## Docs in the same change

Update `specs/projects-and-sessions.md` to reflect delivered behavior and
verification, `architecture.md` for the Project/store and selection boundary,
`testing.md` for PJ cases and commands, `design/engine-needs.md` and
`design/ui-backlog.md` for needs now wired, and `status.md` for the track and
handoff. Update glossary or decisions only if the implementation exposes a
missing term or a decision that actually needs recording; do not invent a new
product rule to settle an unspecified behavior.

## Not in this package

Activity view and its sorting/settings, archive, fork and child Sessions,
worktrees, search, tags, generated titles, Git branch rows, provider instance
choice, Project scripts/defaults/icons, Claude and packaging. Physical input and
owner visual-inspection debt already recorded for the UI remain separate unless
the affected Group 2 flow requires their evidence.

## Implementation record (2026-11-13)

Implementation starts from accepted 1b `7143eda`. The connected ownership
exception is recorded in `status.md`; engine/contracts, UI and native harness
work are bounded separately, with combined checks owned by the main agent.
The v3 fixture is a genuine logical dump of native N2 on the accepted 1b binary,
containing old non-continuable and new continuable history; provenance is committed
with the fixture. No history payload was reconstructed.

The initial bare-executable Computer Use probe could not access the host.
A bounded follow-up reused the exact existing acceptance Info.plist and app
identity with hard links to the same tested binaries in a temporary stage. Real
NSOpenPanel selection then reached ready setup. No signing, installation, new app
identity or OS permission change was made; this is test setup, not the separate
packaging investigation. Probe records are in `artifacts/projects-and-sessions/`.
The actual Group 2 manual-picker run then failed twice in Computer Use app
selection with ScreenCaptureKit `SCStreamErrorDomain -3811`. No folder was selected
and no applied acknowledgement was sent. Its exact staged host and runner were
stopped and the temporary stage cleaned. The independent 1b probe is not Group 2
acceptance. `artifacts/projects-and-sessions/picker-input-blocked.json` records
the failure. Chooser-dependent cases remain unverified and the aggregate fails
rather than claiming a substituted UI pass. No further blocked capture probes
or OS permission changes were attempted.

### Review corrections and regression evidence

Strict review found and corrected pending-selection send routing, a stale draft
target acknowledgement, titlebar rename with a hidden sidebar, selection/removal
and resync races, recovery unread, missing-Project refusal, and deletion during
incomplete runtime cleanup. No new product decision was needed. The engine
corrections have failing-before/passing-after logs under
`artifacts/projects-and-sessions/engine/`; the final strict re-review found no
residual correctness finding.

PJ3's native controlled SelectSession delay failed with the visible pending gate
removed: `artifacts/native/2026-11-12T23-16-13.326Z/` asserts Send was enabled.
An earlier attempted invoke wrapper could not intercept Tauri's non-writable
property and timed out; it is harness-failure evidence only. The working check
delays the actual IPC fetch, forwards original arguments, restores fetch and
releases the call in finally. No receipt or store state is mocked. PJ1 also fails
on the exact accepted 1b binary lacking Project commands:
`artifacts/native/2026-11-12T23-13-22.232Z/`.

The first combined run (`artifacts/check/2026-11-12T23-32-06.009Z/`) reached
N5 and exposed an obsolete assertion: viewing a recovered Session now clears
its unread state. The correction explicitly asserts unread after recovery and
compares the entire second-relaunch history with only that Session's unread
field changed to false. All other payloads and provider-traffic equality remain
exact. Strict review confirmed the expectation; this was not a product-code fix.

Eight changed-composite fixture images were inspected in light/dark with reduced
motion: Project controls/counts, recent-folder picker, focused inline rename and
permanent-delete confirmation. Settled captures and observations are in
`artifacts/projects-and-sessions/visual-settled/results.json`. Original `visual/`
captures included portal entry animation and remain preserved. These are bounded
appearance checks, not native-input acceptance; the picker uses its existing
scroll viewport and lower entries are outside the initial captured viewport.

### Final checkpoint and remaining gate

The final `pnpm check` is **not passed**: it exited 1 solely because the native
runner correctly reports four chooser-dependent cases as unverified. Evidence:
`artifacts/check/2026-11-12T23-36-08.973Z/`. Format, Rust/UI lint, ordinary-host
compile, generated contracts, engine integration, wire serialization, detail
cost and acceptance UI typecheck/build all passed. The native run is
`artifacts/native/2026-11-12T23-36-53.324Z/`: 45 passed variants and four unverified,
with no final failed scenario assertion. All 41 prior A/C/H/N/T variants passed.
The same-byte staged host SHA-256 is
`a52a9588cadcc2d07c3c99717defd1c3ef177567adb5d8ba5281c4c1066c47d9`;
`staging.json` identifies the external peers too. Temporary stages were removed.

| Group 2 case | Final result | Observed evidence under the native run's `projects/` |
| --- | --- | --- |
| PJMigration-success | passed | Genuine v3 history/IDs/receipts/provider references preserved; no inferred Project. |
| PJMigration-rollback | passed | Forced migration failure leaves original store bytes/schema unchanged. |
| PJ1 | unverified | Connected Project add/dedup/rename/pin/order/relaunch assertions passed; actual folder input missing. |
| PJ2 | unverified | Project/plain-folder starts, groups/counts and restored histories passed; actual folder input missing. |
| PJ3 | passed | Rename/pin/unpin/unread/selection, pending-selection Send guard and no organization provider traffic. |
| PJ4 | passed | All matching folder Sessions promoted with history/IDs preserved; scripted continuation resumes original reference. |
| PJ5 | unverified | Active deletion refused, inactive delete/removal and preserved files/history/provider traffic verified; actual folder input missing. |
| PJ6 | unverified | Missing-folder history readable and new/follow-up work refused; other Project still works; actual folder input missing. |

Each case directory contains its result, store snapshots, traffic and visible
evidence. Headless tests cover all new command retries, concurrent pin/move,
atomic promotion failure, migration, selection/unread ordering and the strict
review corrections. The final product/harness strict re-review and N5 assertion
review found no residual correctness issue. No Group 2 live model calls were
made; the overnight total remains nineteen gpt-6-luna / medium Turns, all in
1a/1b. Group 2 does not invalidate or replace their accepted checkpoint evidence.

The code and docs are locally checkpointed, but the spec remains `agreed`, not
`implemented`. No new product decision is requested. To finish acceptance, use
`SPHYRNA_MANUAL_PICKER=1 pnpm test:native --projects` with functioning actual native
input, follow the request/response protocol in `testing.md`, then run the required
combined check with that input available. Do not turn the existing partial
results into passes or repeat blocked capture loops. Older physical UI debt
remains separate. Groups 3–8 have no agreed specs or satisfied prerequisites; no
later package, Claude/packaging investigation, push, tag or PR was started.

### Native input follow-up (2026-11-13)

Computer Use successfully controlled the actual NSOpenPanel on the unchanged
`f791bc3` candidate. All eight Project-suite variants passed in
`artifacts/native/2026-11-13T07-27-50.188Z/`. PJ1/PJ2/PJ5/PJ6 include respectively
three/two/one/two actual folder selections. Each applied acknowledgement was
written only after the accessibility tree showed the intended Project and
resolved workspace; the harness independently verified persisted state and
archived each request/response. No owner manual input, OS permission changes,
product/test changes or live model calls were needed. Earlier failed/unverified
records above remain historical evidence, not the current folder-input result.

Final acceptance: `SPHYRNA_MANUAL_PICKER=1 pnpm check` passed with exit 0 at
`artifacts/check/2026-11-13T07-33-01.722Z/`. All 49 native variants passed at
`artifacts/native/2026-11-13T07-33-47.995Z/`: 41 existing A/C/H/N/T variants,
PJ1–PJ6 and both migration variants. All eight actual picker selections were
repeated in this combined run; no Group 2 acceptance case remains unverified.
Host SHA-256: `e6be2de4d1fdc8807fc8e2089535315c8eb7ec8a1d9c1aee502743c729b6a613`.
The spec is now implemented. Prior strict-reviewed product/test sources are
unchanged; this follow-up changes only documentation. Historical blocked results
remain above for provenance. Older physical hover/keyboard debt is not closed
by these folder-selection checks. No new owner decision or later package.
