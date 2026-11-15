# Status

Updated: 2026-11-16. A short starting point. Tasks, their state and what waits
for the owner are in Linear ([tracking](workflows/tracking.md)); do not repeat
issue states here.

## Where things stand

The real app runs Codex sessions and the installed Claude Manual-mode flow:
provider selection, messages, streaming, tools,
approvals, Stop, queued messages, saved history, restart and resume, Projects and
Sessions. Claude Haiku 5.5 / medium passes native allow/deny, questions, Stop and restart/resume
([evidence](journeys.md#gen-15-installed-claude-and-provider-selection)); visual
baseline and owner acceptance remain distinct. The cleanup that precedes the
remaining M1 features is technically
finished:

- Long history loads page by page without moving the reader. Large messages and
  command output display and copy completely. A failed history read recovers
  with Retry.
- The Changes panel shows the Session's real uncommitted Git changes, and diff
  cards use the Pierre renderer.
- The UI tooling (Cosmos previews and optional pattern checks) lives in this
  checkout; see [UI tooling](workflows/ui-tooling.md).
- Every surface uses one UI system (control scale, state, motion and surface
  recipes, `pnpm check:ui`); the [style guide](design/STYLEGUIDE.md) owns it.
  Settings → Appearance applies light/dark, the Neutral/Warm/Cool color themes
  and translucent surfaces over the macOS window material; the window has no
  native title bar.
- Task tracking moved to Linear; old codes are translated in the
  [old identifier map](backlog.md#old-identifiers).

M1 is not done. Claude mode controls and visual acceptance, provider-instance
management, the remaining controls,
attachments, editor links, settings, titles, logs, packaging and the combined
acceptance remain; the [roadmap](roadmap.md#remaining-m1-work) lists them with
their issues.

## Now and next

See the [board](https://linear.app/gencberke/project/sphyrna-e25be85fa014).
The "Foundation cleanup" milestone lists the phase's remaining obligations,
including the independent code review
([GEN-13](https://linear.app/gencberke/issue/GEN-13)). The Claude Code path is
[GEN-15](https://linear.app/gencberke/issue/GEN-15), preceded by the provider
interface boundary in [GEN-59](https://linear.app/gencberke/issue/GEN-59).

Two things shape every remaining feature:

- **Design contract:** a shared fixture baseline has not been pinned yet. Scoped
  owner acceptance of the history/Changes results is recorded in the journey
  record; it does not approve unrelated surfaces. The owner's design
  walk-through ([GEN-30](https://linear.app/gencberke/issue/GEN-30)), delivered
  together with the [GEN-63](https://linear.app/gencberke/issue/GEN-63) UI system,
  pins it. Design and engine may advance separately;
  a feature closes only when the real app matches the approved design
  ([separate tracks](workflows/journey.md#design-and-engine-on-separate-tracks)).
- **Code structure:** the structure changes from the architecture plan are open
  under [GEN-55](https://linear.app/gencberke/issue/GEN-55). Each one is the first step of the feature it blocks
  ([architecture](architecture.md#planned-structure-changes)).

## Before you work

- **One checkout, one branch:** `/Users/gencberke/Documents/github/sphyrna-v2`
  on `main`, which is the shared daily checkout and includes uncommitted work.
  Branch and commit rules are in the [working agreement](working-agreement.md#git). Do not
  stash, reset or switch another session's work.
- **Worktrees:** the Claude Code engine work
  ([GEN-15](https://linear.app/gencberke/issue/GEN-15)) was integrated into main through `ffc4ea5`; its retained
  `../sphyrna-v2-gen-*` worktrees are preservation inputs, not the delivery
  checkout. Do not remove their uncommitted evidence without checking it. The
  GEN-63 UI system and GEN-47 appearance work are merged into `main` and their
  worktrees are gone. The 27 older worktrees were retired on 2026-11-15. On
  2026-11-16 the branches already contained in `main` were deleted, and so were
  the five `codex/r5-paging-*` checkpoint branches: 97–99% of their added lines
  are in `main` and the rest was superseded there. Their exact commits stay in
  the local preservation bundle
  (`artifacts/recovery/2026-11-14-worktree-preservation/named-refs.bundle`); three
  are also on `origin`. The
  [disposition record](archive/architecture-recovery-2026-11-15.md#one-checkout-and-worktree-disposition)
  remains. Create a worktree only for substantial parallel work.
- **Evidence** under `artifacts/` is local and ignored by Git. Transfer or rerun
  it in another checkout; its absence is never a fresh pass.
- **Native tests** script only the external provider; UI, Tauri, engine, adapter
  and SQLite stay real. No live-model run is authorized by default.
- **Known check state (2026-11-16, `main` at `05cc86c`):** desktop
  typecheck/build, lint, `pnpm check:ui`, `pnpm contracts:check` and the docs
  check pass; `pnpm test:app` passes 285 of 285. `pnpm format:check` reports
  only `tests/app/history-window.test.mjs`. The Cosmos check last passed on
  2026-11-15 and was not rerun. The
  [follow-up record](journeys.md#gen-21-and-gen-52-follow-up-review-and-acceptance)
  pins the [GEN-52](https://linear.app/gencberke/issue/GEN-52) and GEN-21 check
  scope. The later GEN-11/GEN-12 corrections pass 35 focused app tests and three
  affected native flows on one assembled build; the [journey record](journeys.md#gen-11-and-gen-12-review-corrections)
  pins that source and its check limits. The current app-suite result above
  includes those corrections; no full native run was repeated.

Detailed evidence is in the [journey record](journeys.md). The last long-form
handoff before this page was shortened is
[archived](archive/status-2026-11-15.md).
