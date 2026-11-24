# Status

Updated: 2026-11-23. A short starting point. Tasks, their state and what waits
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
  The package version is now 0.1.3 (2026-11-23).

## Waiting to move into Linear

Linear could not be reached when these notes were written
([tracking](workflows/tracking.md#when-linear-is-unreachable)). File each one as
an issue, then delete it here.

- 2026-11-23 · Fullness proposals for the session screen: the owner compared
  the app with the Codex app and asked for proposals. Six are drawn as a
  fixture, `components/app-shell/fullness-proposal`, each beside today's
  approved design on the same data: one-line sidebar rows with folders, a
  left-aligned turn line with the changes folded into one line, tables out of
  their well, 24px reading lines, a composer card holding its controls, and the
  Session's title in place of a lone tab. Nothing in the app changed and no
  approved fixture moved. File as a `ui` design issue In Review, assigned to
  the owner, who decides which to adopt. · Claude Opus 5.5, Claude Code ·
  session 9372cb65-d7d8-4875-9b6a-e8f5d57bc4af
- 2026-11-24 · Pre-M2 chat flow, runtime lifecycle and right panel
  consolidation: owner confirmed keeping the Rust engine (D-1) and running a
  holistic pre-M2 consolidation phase covering warm LRU / background-task-safe
  runtime lifecycle (revising D-31), descriptive adapter tool labels and
  truthful reasoning, Codex-inspired Hot/Cold chat timeline (simplifying
  `session-history-state.ts`), and a tabbed right panel (`Changes`, `Files`
  tree/viewer with default in-panel file links, `Background tasks`, plus
  Session Inspector popover). Draft plan written at
  [pre-m2-chat-runtime-panel.md](plans/pre-m2-chat-runtime-panel.md); file a
  parent Linear issue and workstream sub-issues once Linear is reachable. ·
  Gemini 4 Neon, Antigravity · conversation
  134d216b-4577-4960-8a08-442e5fec4d2c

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
