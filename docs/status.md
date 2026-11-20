# Status

Updated: 2026-11-20. A short starting point. Tasks, their state and what waits
for the owner are in Linear ([tracking](workflows/tracking.md)); do not repeat
issue states here.

## Where things stand

The real app runs Codex and installed Claude sessions, including provider-native
permission choices and Plan:
provider selection, messages, streaming, tools,
approvals, Stop, queued messages, saved history, restart and resume, Projects and
Sessions. Claude Haiku 5.5 / medium passes native allow/deny, questions, Stop and restart/resume
([evidence](journeys.md#gen-15-installed-claude-and-provider-selection)); visual
baseline and owner acceptance remain distinct. The working foundation includes:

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

The M1 engine includes named provider profiles, managed workspaces, next-message
model selection, Codex steering, guarded restart continuation and saved progress
and usage. It also provides [message attachments](specs/message-attachments.md),
[editor links](specs/editor-links.md), [title generation](specs/projects-and-sessions.md)
and a [local error log](specs/local-error-log.md). The assembled engine has
headless coverage with SQLite and scripted provider processes. M1 still needs
the remaining native controls and their acceptance, the installable app and the
combined daily workflow. The [roadmap](roadmap.md#remaining-m1-work) links the
feature owners.

## Now and next

See the [board](https://linear.app/gencberke/project/sphyrna-e25be85fa014).
The independent [GEN-13 review](journeys.md#gen-13-independent-foundation-review--2026-11-18)
establishes the follow-up work on the history and Changes foundation. Claude
Code runs in `main` behind the provider boundary; what is left is the owner's
acceptance in [GEN-15](https://linear.app/gencberke/issue/GEN-15).

Two things shape every remaining feature:

- **Design contract:** a shared fixture baseline has not been pinned yet. Scoped
  owner acceptance of the history/Changes results is recorded in the journey
  record; it does not approve unrelated surfaces. The owner's design
  walk-through ([GEN-30](https://linear.app/gencberke/issue/GEN-30)), delivered
  together with the [GEN-63](https://linear.app/gencberke/issue/GEN-63) UI system,
  pins it. On 2026-11-20 the owner approved the redesign drawn from a second
  visual reference (tone instead of boxes, four type sizes, one radius and
  spacing rhythm, the hammerhead mark); its fixtures and composites are on
  `main`. Matching every connected surface to them natively is
  [GEN-130](https://linear.app/gencberke/issue/GEN-130). Until the owner accepts
  those pairs, visible work is compared with the current fixtures as a
  provisional revision ([UI parity](workflows/ui-parity.md)). Design and engine may advance separately;
  a feature closes only when the real app matches the approved design
  ([separate tracks](workflows/journey.md#design-and-engine-on-separate-tracks)).
- **Code structure:** the structure changes from the architecture plan are open
  under [GEN-55](https://linear.app/gencberke/issue/GEN-55). Each one is the first step of the feature it blocks
  ([architecture](architecture.md#planned-structure-changes)).

## Before you work

- **One checkout, one branch:** `/Users/gencberke/Documents/github/sphyrna-v2`
  on `main`, which is the shared daily checkout and may include uncommitted work.
  Branch and commit rules are in the [working agreement](working-agreement.md#git). Do not
  stash, reset or switch another session's work.
- **Worktrees:** use `git worktree list` for the current inventory. Three earlier work-mode
  worktrees under `/private/tmp` (`sphyrna-gen-19-claude`, `-codex`, `-engine`)
  hold uncommitted changes; do not remove them without checking that work, and
  note that a temporary folder may not survive a restart.
  `../sphyrna-v2-gen-47-motion` is clean. The Claude Code engine work
  ([GEN-15](https://linear.app/gencberke/issue/GEN-15)) is in `main` through `ffc4ea5` and has no worktree left.
  The 27 older worktrees were retired on 2026-11-15. On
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
- **Check state** is not written here. Run `pnpm check --quick` and read
  `artifacts/check/latest-quick.json`; the full `pnpm check` adds the native app
  run, opens test windows and needs the owner's word, and writes `latest.json`.
  Each file records the commit, the uncommitted-change identity and every
  step's result. A result for another tree is not a result for yours.
- **How work ends:** you finish, check and commit it yourself;
  [tracking](workflows/tracking.md#working-an-issue) has the steps.
  The Projects cases that open the macOS folder chooser are reported as
  "needs a person", never as passed. [Testing](testing.md#command-routes)
  describes the outcomes.

Evidence up to 2026-11-20 is in the [journey record](journeys.md); later evidence
is in each issue's result. The last long-form
handoff before this page was shortened is
[archived](archive/status-2026-11-15.md).
