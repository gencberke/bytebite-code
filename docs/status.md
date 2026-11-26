# Status

Updated: 2026-11-26. A short starting point. Tasks, their state and what waits
for the owner are in Linear ([tracking](workflows/tracking.md)); do not repeat
issue states here.

## Where things stand

The real app runs Codex and installed Claude sessions, including provider-native
permission choices (Plan stays in the engine with no control, D-60):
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

Since `e3ae7b6` the M1 connections are in the real app as well: managed
workspaces, next-message model and effort, Codex steering, task and usage data,
restart continuation, the General and Session view settings, provider profiles,
attachments, editor links, the local error log and provider version warnings
and updates ([D-54](decisions.md#d-54-provider-versions-follow-t3-code)).

## Now and next

See the [board](https://linear.app/gencberke/project/sphyrna-e25be85fa014) for
what remains in M1 and what waits for the owner; the
[M1 closeout plan](plans/m1-closeout.md) keeps the agreed order.

Before M2, one-session work is consolidated
([GEN-245](https://linear.app/gencberke/issue/GEN-245),
[D-62](decisions.md#d-62-daily-one-session-work-is-consolidated-before-m2),
[plan](plans/pre-m2-chat-runtime-panel.md)): work a provider leaves running
survives its Turn, the timeline reads more calmly, and the right panel gains
Files. Running background tasks appear in the Session popover, sidebar and
conversation in the accepted design. M1 acceptance follows it.

Two things shape every remaining feature:

- **Design contract:** on 2026-11-20 the owner approved the redesign drawn
  from a second visual reference
  ([D-53](decisions.md#d-53-capys-frame-and-a-tone-based-design-system): tone
  instead of boxes, four type sizes, one radius and spacing rhythm, the
  hammerhead mark). Its fixtures on `main` are the revision every visible change
  is compared with ([checkpoint](design/ui-implementation-checkpoint.md)). The
  approval covers their look. The owner's choices from the native comparison
  ([GEN-130](https://linear.app/gencberke/issue/GEN-130)) are
  [D-55](decisions.md#d-55-design-parity-choices-from-the-first-native-comparison).
  The owner accepted the native fixture/app pairs on 2026-11-20, so these
  fixtures are the approved baseline ([UI parity](workflows/ui-parity.md)). The composer,
  New session canvas and application icon now follow the later
  [D-57 designs](decisions.md#d-57-adopt-the-pill-composer-new-session-canvas-and-solid-app-icon).
- **Code structure:** the structure changes from the architecture plan are tracked
  under [GEN-55](https://linear.app/gencberke/issue/GEN-55). Each one is the first step of the feature it blocks
  ([architecture](architecture.md#planned-structure-changes)). The
  hardening round after the M1 review is done in code; its
  [plan](plans/structure-revision.md#implementation-review) records the
  reviews and what is still open: the full native run on the acceptance
  revision, installed-app acceptance and two missed budgets.
- **First release:** the app ships as ByteBite Code, version 0.1.0
  ([D-58](decisions.md#d-58-the-app-ships-as-bytebite-code-first-release-010)).
  The [release plan](plans/release-0.1.0.md) says what the package contains
  and the order to it ([GEN-28](https://linear.app/gencberke/issue/GEN-28)).
  The package version is now 0.1.11 (2026-11-26).

## Before you work

- **One checkout, one branch:** `/Users/gencberke/Documents/github/sphyrna-v2`
  on `main`, which is the shared daily checkout and may include uncommitted work.
  Branch and commit rules are in the [working agreement](working-agreement.md#git). Do not
  stash, reset or switch another session's work.
- **Worktrees:** use `git worktree list` for the current inventory and create
  one only for substantial parallel work. On 2026-11-21 every extra worktree
  and local branch was retired. Retired checkouts can be restored from
  `artifacts/recovery/` (manifests per date); the
  [disposition record](archive/architecture-recovery-2026-11-15.md#one-checkout-and-worktree-disposition)
  explains the 2026-11-15 retirement.
- **Evidence** under `artifacts/` is local and ignored by Git. Transfer or rerun
  it in another checkout; its absence is never a fresh pass.
- **Native tests** script only the external provider; UI, Tauri, engine, adapter
  and SQLite stay real. Live runs with Claude Haiku 5.5 or GPT-6 Luna at medium
  effort are always allowed ([D-63](decisions.md#d-63-live-runs-with-claude-haiku-55-and-gpt-6-luna-at-medium-need-no-further-permission));
  any other model or effort needs the owner's word.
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

On 2026-11-26 Linear rejected a new issue for the 0.1.10 hardening round because the workspace reached its issue limit. The [hardening plan](plans/structure-revision.md#release-0110) records its scope. Its branch was merged into `main` and ships in 0.1.11, together with the theme-colored ocean scene.
