# Projects and Sessions implementation brief

Status: agreed after strict review under the owner's conditional overnight authorization (2026-11-13). Implementation remains gated on acceptance of package 1b.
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
