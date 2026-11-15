# Status

Updated: 2026-11-15. A short starting point. Tasks, their state and what waits
for the owner are in Linear ([tracking](workflows/tracking.md)); do not repeat
issue states here.

## Where things stand

The real app runs a complete Codex session: messages, streaming, tools,
approvals, Stop, queued messages, saved history, restart and resume, Projects and
Sessions. The cleanup that precedes the remaining M1 features is technically
finished:

- Long history loads page by page without moving the reader. Large messages and
  command output display and copy completely. A failed history read recovers
  with Retry.
- The Changes panel shows the Session's real uncommitted Git changes, and diff
  cards use the Pierre renderer.
- The UI tooling (Cosmos previews and optional pattern checks) lives in this
  checkout; see [UI tooling](workflows/ui-tooling.md).
- Task tracking moved to Linear; old codes are translated in the
  [old identifier map](backlog.md#old-identifiers).

M1 is not done. Claude Code, provider instances, the remaining controls,
attachments, editor links, settings, titles, logs, packaging and the combined
acceptance remain; the [roadmap](roadmap.md#remaining-m1-work) lists them with
their issues.

## Now and next

See the [board](https://linear.app/gencberke/project/sphyrna-e25be85fa014).
The "Foundation cleanup" milestone holds what closes this phase: the owner's
acceptance of the history and Changes results ([GEN-11](https://linear.app/gencberke/issue/GEN-11), [GEN-12](https://linear.app/gencberke/issue/GEN-12)), an independent
code review ([GEN-13](https://linear.app/gencberke/issue/GEN-13)) and the failing app tests ([GEN-52](https://linear.app/gencberke/issue/GEN-52)). The first M1 items are
the Claude Code investigation ([GEN-14](https://linear.app/gencberke/issue/GEN-14)) and the question card Enter bug
([GEN-21](https://linear.app/gencberke/issue/GEN-21)).

Two things shape every remaining feature:

- **Design contract:** no fixture revision is approved as the baseline yet, so
  no surface can be closed as matching its design. The owner's design
  walk-through ([GEN-30](https://linear.app/gencberke/issue/GEN-30)) pins it. Design and engine may advance separately;
  a feature closes only when the real app matches the approved design
  ([separate tracks](workflows/journey.md#design-and-engine-on-separate-tracks)).
- **Code structure:** the structure changes from the architecture plan are open
  under [GEN-55](https://linear.app/gencberke/issue/GEN-55). Each one is the first step of the feature it blocks
  ([architecture](architecture.md#planned-structure-changes)).

## Before you work

- **One checkout, one branch:** `/Users/gencberke/Documents/github/sphyrna-v2`
  on `main`, which holds all current work and is pushed to `origin`. Branch and
  commit rules are in the [working agreement](working-agreement.md#git). Do not
  stash, reset or switch another session's work.
- **No other worktrees.** The 27 old ones were retired on 2026-11-15; their
  branches, the preservation archive and the
  [disposition record](archive/architecture-recovery-2026-11-15.md#one-checkout-and-worktree-disposition)
  remain. Create a worktree only for substantial parallel work.
- **Evidence** under `artifacts/` is local and ignored by Git. Transfer or rerun
  it in another checkout; its absence is never a fresh pass.
- **Native tests** script only the external provider; UI, Tauri, engine, adapter
  and SQLite stay real. No live-model run is authorized by default.
- **Known check state (2026-11-15):** desktop typecheck/build, the Cosmos
  check, lint and the docs check pass. `pnpm test:app` has 15 failing tests out
  of 280, in files that predate the history changes ([GEN-52](https://linear.app/gencberke/issue/GEN-52)); triage them
  before trusting that suite. `pnpm format:check` reports two files
  (`tests/app/history-window.test.mjs`,
  `apps/desktop/src/fixtures/fixture-gallery.tsx`). No native run was repeated
  after the tracking and tooling changes; they changed no product behavior and
  the production build output is byte-identical.

Detailed evidence is in the [journey record](journeys.md). The last long-form
handoff before this page was shortened is
[archived](archive/status-2026-11-15.md).
