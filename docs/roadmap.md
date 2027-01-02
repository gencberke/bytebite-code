# Roadmap

Start with [current capabilities](status.md) and [later milestones](#later-milestone-work-in-linear).
Use [stabilization](#stabilization-before-m3) and the
[review by build](https://linear.app/gencberke/document/m2-orchestration-0be2626c13ba)
to interpret earlier delivery decisions.

Scope and delivery dependencies. Tasks and their state are in Linear
([tracking](workflows/tracking.md)); [status](status.md) is the short starting
point, and [plans](plans/README.md) hold technical instructions for substantial
work. A row here is not permission to start it. Older codes are translated in the
[old identifier map](backlog.md#old-identifiers).

The [original inventory](reference/t3code-inventory.md) records the first
release targets (D-13) and D-41 deferrals. Consult the [domain specs](specs/README.md)
for intended behavior and the relevant build for actual availability.

## Foundations and delivery history

Foundations, inventory/triage, walking skeleton, first Codex Turn, durable
history, packages 1a/1b and Project organization have functional delivery records
in the [archive](archive/README.md). Their package-era limitations are historical;
current behavior is described by domain, not by replaying those assignments.
M1 required both Claude Code and Codex. UI functional delivery does not
establish parity: every visible change follows [UI parity](workflows/ui-parity.md).

## Journey delivery

Use the [journey workflow](workflows/journey.md) for proportional research,
new design previews, real integration, affected checks and any owner decisions.
The [journey record](journeys.md) defines the ten journeys
and keeps their evidence up to 2026-11-20; later evidence is in each issue's
result (D-49). Historical mock evidence remains separate. Decision
D-41 defers exact Revert and moving a Session into a Project beyond M1.

The [archived recovery plan](archive/architecture-recovery-2026-11-15.md) records
how the working foundation was rebuilt before the remaining M1 features. Engine and UI
responsibilities may be held by one session or divided across models (D-36); the
completion owner checks the assembled app. Fixture-only controls do not
establish real behavior.

## First release milestones

D-16. Ids refer to [t3code-inventory.md](reference/t3code-inventory.md); for a Partial row only its Keep part is meant. Steps 3 to 5 build the base of M1; step 6 completes M1, then M2 and M3. Each milestone ends with a working app.

| Milestone | Goal | Rows |
| --- | --- | --- |
| M1: daily use | One session with Codex or Claude Code, from first message through file work and restart; Session-to-Project move and exact Revert are deferred (D-41). | Engine and sessions: O1–O10, O11, O18, O21, O24. Providers: P1–P4, P6 (update, D-54), P7, P8, P15, X19. Storage: S1–S4. Changes: C2 current uncommitted workspace diff and the required read-only G1 subset (D-43), without per-Turn/checkpoint-comparison UI. App: CL2, CL11, X13, X15, X21, X20 (display detail level; color themes, transparency and motion, D-46, D-47), R3 (project view). |
| M2: orchestration | Several sessions working together, and the features that keep several sessions manageable. | O12–O14, O16–O17, O20, X1, R1, G2, P18 (provider commands and Skills, D-71), O22 (Skills), CL7, X20 (window close), R3 (Activity view), R6, X16, R7, P12 (OpenCode, D-71). |
| M3: visibility and polish | Capabilities that stand on their own and can be added in any order. | O19, O22 (file mentions, D-45), O23, P16, C2 (line comments). X8 left the scope (D-110). |

R5 moved to Later under its existing reliability condition. See the
[Session-created files assessment](specs/workspace-files.md#session-created-files).

The owner-approved [mock coverage](archive/mock-first-m1-run.md#m1-journey-coverage)
preserves the completed ten-journey mock and its design gaps. D-41 defers
Session-to-Project adoption and the exact Revert journey beyond M1; managed projectless
launch remains required. D-39 retains the separate global title model, attachment
targets and queue policy. X16 moves from M3 to M2; Keep awake (R7) is also M2.
App commands in the slash menu (R8) left M2 on 2026-12-06 and are unscheduled:
the menu offers the provider's own commands first (D-71). C1/C2 remain M1
independently of the deferred C3. Inventory placement describes scope.
Check the delivery record and issue before assuming a capability shipped.

## Stabilization before M3

**Goal.** A user can leave several Sessions running, return after an
interruption, see what happened and stay in control of what runs next.
[D-80](decisions.md#d-80-stabilize-m2-before-starting-m3) sets the scope.
The order below is proposed. Use the
[Linear guide](https://linear.app/gencberke/document/m2-orchestration-0be2626c13ba)
for the work in each step, the build to try and outstanding decisions.
For a stabilization assignment, [adapt the sequence](working-agreement.md#owning-the-outcome)
to the highest remaining risk within the owner's goal.

### Delivery sequence

1. **Bring the night changes onto one candidate build.** Reconcile the
   [installed baseline and local branch](status.md#before-resuming) with
   main, preserving accepted designs. Check conversation navigation,
   reading position, Stop and Queue, child lists and interrupted delivery
   together. **Ready for review** when the combined revision is identifiable, its
   [affected checks](testing.md#select-checks-by-change-impact) pass and
   the owner can try the changes together. Installation is a separate action.

2. **Protect work and subscription usage.** Follow input from the UI
   through storage to the provider and back. Interrupt a handoff before
   confirmation, restart, then resume. Check Stop against queued messages,
   background completions, compaction and limit resets. With
   [bounded scripted peers](testing.md#subscription-usage), separate a retry
   of one request from fresh self-messages and replies between Sessions.
   [Independent QA](working-agreement.md#roles-and-delegation) checks
   critical fixes. **Ready** when each input is accounted for, recovery
   preserves user control and automatic model work has a known trigger and
   stopping condition. If no bound exists, take the evidence to the owner
   before choosing one. Track provider differences on the affected issues.

3. **Measure and improve the slow paths.** Use [matched release builds](testing.md#measuring-performance).
   Check the [one-frame return from Settings](https://linear.app/gencberke/issue/GEN-225)
   against 16.7 ms and [WebContent memory](https://linear.app/gencberke/issue/GEN-35)
   against 1.10× baseline 60 seconds after the last close. For
   [Usage history](https://linear.app/gencberke/issue/GEN-220), separate
   first scan, unchanged reread and one growing file. **Ready** with
   comparable before/after results, any misses identified and exact text,
   Copy, reading position and report totals preserved.

4. **Audit the app and fixtures together.** Independent Product Design and
   QA run the [whole-app audit](workflows/ui-review.md#whole-app-audit) on
   the same candidate. Follow a second Session while the first needs a
   decision, then return, act and recover. **Ready** with coverage and gaps,
   paired examples and a recommendation for each material finding. Separate
   missing provider data, a stale example, a UI defect and a design choice.

5. **Revise the selected journeys.** Group the [design discussion](https://linear.app/gencberke/issue/GEN-310)
   around finding and restoring work, handling tasks and requests in chat,
   inspecting results in the side panel, and understanding Usage and Settings.
   Start where the audit found the greatest cost to users. **Ready for
   acceptance** after [app and fixture comparisons](workflows/ui-parity.md)
   and a recheck of the affected path. Bundle changed states for
   [one current owner review](workflows/tracking.md#keep-reviews-current).
   Keep earlier decisions for unchanged states.

6. **Verify the final candidate.** On one revision, follow a delegated
   task through approval to its result. In a second Session, queue a
   follow-up during Stop, restart and check that it waits for Resume.
   Recheck affected measurements and any shared navigation
   or controls changed after the audit. The main agent brings independent
   [Design and QA findings](working-agreement.md#roles-and-delegation)
   together with a recommendation to fix, defer or proceed for each gap.

### Deciding when to start M3

- **Fix before proceeding.** Lost input or results, unexplained repeat
  model work, a broken Stop or recovery path, or a regression that prevents
  an agreed daily journey from completing keeps the affected work open.
- **Resolve with the owner.** For missed performance targets, unverified
  provider or device cases and outstanding visual differences, show the
  consequence and recommend a fix or explicit deferral. Record the decision
  on the [existing issue](workflows/tracking.md#where-work-belongs). Skipped checks stay unverified.
  The owner accepts the visible changes and decides whether to enter M3
  with any remaining limitations.
- **Keep separate.** Fork, a delegated child's own worktree, sender
  presentation and pre-expiry compaction (built 2026-12-25) were outside the
  [December 9 release](archive/m2-delivery-2026-12-09.md). Review their
  priority separately. Testing existing message delivery and compaction
  remains in scope. New M3 capabilities and unselected redesigns stay out
  of this pass.

## Later milestone work in Linear

Linear's phase guides link to the delivery packages and their acceptance
checklists. The [current request](workflows/tracking.md#authority) sets scope. Resolve new choices through the [spec workflow](workflows/spec.md).

- [M2 packages](https://linear.app/gencberke/document/m2-orchestration-0be2626c13ba)
  cover work across Sessions, lifecycle and interruption, attention and archive,
  provider commands in the composer, and the OpenCode provider. The original
  [M2 delivery order](#m2-delivery-order) is preserved for historical links.
- [M3 packages](https://linear.app/gencberke/document/m3-visibility-and-polish-798983430b30)
  cover search and import, Session context and outputs, and provider diagnostics.
  Exact Revert and Session-to-Project move remain unscheduled under D-41.

Earlier delivery moved some original rows out of the later backlog. First-run
onboarding (CL9, [GEN-82](https://linear.app/gencberke/issue/GEN-82)) shipped in
the first package. Durable drafts (R4, [GEN-244](https://linear.app/gencberke/issue/GEN-244))
and the Usage page (X12, [GEN-210](https://linear.app/gencberke/issue/GEN-210))
have delivery records. Pre-M2 hardening (D-62,
[GEN-245](https://linear.app/gencberke/issue/GEN-245)) took on provider background
work (O15, [GEN-71](https://linear.app/gencberke/issue/GEN-71)) and Project
file browsing (X17, [GEN-85](https://linear.app/gencberke/issue/GEN-85)). File
mentions remain in M3. Session-created files moved to Later after the R5
reliability check.

The [hardening record](archive/structure-revision.md) preserves the sizing,
release checks and remaining technical gaps. [GEN-245](https://linear.app/gencberke/issue/GEN-245)
owns the delivered pre-M2 scope and
[GEN-285](https://linear.app/gencberke/issue/GEN-285) its follow-up. M1 installed acceptance closed on 2026-11-29
([GEN-29](https://linear.app/gencberke/issue/GEN-29)).

## Desktop platforms

The [Windows phase](plans/windows-phase.md) established the shared platform
boundaries used by the [Linux port](platforms.md#building-on-linux).
Maintain macOS, Windows and Linux together without changing the milestone
order ([D-86](decisions.md#d-86-windows-is-a-separate-phase-on-the-same-codebase)).
Use [platform maintenance](workflows/platform-maintenance.md) for shared
changes and [release checks](workflows/release.md#verify-each-package)
for each package.

### Native Rust desktop

[GEN-410](https://linear.app/gencberke/issue/GEN-410) targets a native Rust
desktop with visual and interaction parity to `0.4.1-beta.1` for local
workflows, subject to [approved design changes](plans/native-rust-desktop.md#approved-designs-1-january).
The [migration plan](plans/native-rust-desktop.md) compares one candidate
on macOS, Windows and Linux. It must use clearly fewer resources than the beta.
Keep embedded web views limited to isolated content on demand. Preserve Remote
for separate qualification. Keep the installed beta until parity, recovery
and owner acceptance are clear.

## M2 delivery order

[D-71](decisions.md#d-71-m2-scope-and-choices-settled-at-its-start) settled the
scope and the owner's choices on 2026-12-06. The order below is the agent's
proposal from the same day. The owner starts each issue; state and blockers
are in Linear. Every capability covers Codex, Claude Code and Antigravity, and
says so where a provider cannot do it.

| Step | Result | Issues |
| --- | --- | --- |
| 1 | Research with no app change, recorded as findings: how each provider accepts a tool the app provides and what that costs; what each provider reports about its own subagents; which provider commands work without a terminal; compaction and fork per provider. | [GEN-300](https://linear.app/gencberke/issue/GEN-300), [GEN-68](https://linear.app/gencberke/issue/GEN-68), [GEN-75](https://linear.app/gencberke/issue/GEN-75), [GEN-73](https://linear.app/gencberke/issue/GEN-73), [GEN-67](https://linear.app/gencberke/issue/GEN-67) |
| 2 | Several Sessions stay apart and call for the user: a Session in its own Git worktree, macOS notifications, and resume after a usage limit. | [GEN-74](https://linear.app/gencberke/issue/GEN-74), [GEN-41](https://linear.app/gencberke/issue/GEN-41), [GEN-72](https://linear.app/gencberke/issue/GEN-72) |
| 3 | The provider's own commands and Skills run from the slash menu. | [GEN-75](https://linear.app/gencberke/issue/GEN-75) |
| 4 | A provider's own subagents show in the parent chat. This sets the presentation that delegated children reuse. | [GEN-68](https://linear.app/gencberke/issue/GEN-68) |
| 5 | An agent reaches the app, hands work to a child on any provider that shows in the same chat, and messages independent Sessions. | [GEN-300](https://linear.app/gencberke/issue/GEN-300), [GEN-69](https://linear.app/gencberke/issue/GEN-69), [GEN-301](https://linear.app/gencberke/issue/GEN-301) |
| 6 | OpenCode is a provider, on the path the earlier steps opened for Antigravity. | [GEN-302](https://linear.app/gencberke/issue/GEN-302) |
| 7 | Fork a Session, compact an idle one, and show resource use with Keep awake. | [GEN-67](https://linear.app/gencberke/issue/GEN-67), [GEN-73](https://linear.app/gencberke/issue/GEN-73), [GEN-44](https://linear.app/gencberke/issue/GEN-44) |
| 8 | M2 acceptance: the assembled journeys in the installed app on every provider. | Package checklists: [GEN-70](https://linear.app/gencberke/issue/GEN-70), [GEN-76](https://linear.app/gencberke/issue/GEN-76), [GEN-77](https://linear.app/gencberke/issue/GEN-77), [GEN-75](https://linear.app/gencberke/issue/GEN-75) |

Step 1 was recorded on 2026-12-06 in the four
[M2 findings documents](reference/README.md), with real Turns on Codex, Claude
Code and Antigravity, and the owner chose the interface
([D-72](decisions.md#d-72-agents-reach-the-app-through-one-local-endpoint-for-every-provider)).
The Activity view, Session archive and window close preceded this order.
The [December 9 release](archive/m2-delivery-2026-12-09.md) delivered M2
with gaps. Fork was deferred on December 8 by the owner. The
[spec index](specs/README.md) distinguishes draft choices from accepted
behavior. Use [status](status.md) for the installed baseline.

## M1 delivery order

The following sections preserve the original order, dependencies and entry
criteria for interpreting historical issue links. M1 closed under GEN-29.
For current work use the [stabilization scope](#stabilization-before-m3).

### Remaining M1 work

Each row is one user-visible result and its issue. State, order and blockers are
in Linear, not repeated here. A feature starts from the owner's request and an
settled [behavior contract](workflows/spec.md). Design and engine may advance separately, but the feature
closes only when the real app matches the approved design
([separate tracks](workflows/journey.md#design-and-engine-on-separate-tracks)).

The real app at `e3ae7b6` (2026-11-20) includes the core M1 connections.
Packaging and acceptance have separate criteria below. The archived
[M1 closeout](archive/m1-closeout-2026-12-07.md) records the order it followed;
the linked issues hold delivery state.

| Result | Issue |
| --- | --- |
| Claude Code works as a provider: first message, follow-up, approval, Stop, restart and resume | [GEN-15](https://linear.app/gencberke/issue/GEN-15) |
| The color theme (Neutral, Warm or Cool, in light and dark), window transparency and motion are chosen in Settings and applied by the app (D-46, D-47) | [GEN-47](https://linear.app/gencberke/issue/GEN-47) |
| Provider instances and accounts are managed in Settings; providers are rechecked when their settings change (checks at startup and for a workspace already run) | [GEN-16](https://linear.app/gencberke/issue/GEN-16), [GEN-17](https://linear.app/gencberke/issue/GEN-17) |
| A Session can start without choosing a folder | [GEN-18](https://linear.app/gencberke/issue/GEN-18) |
| Steer running work; change model and options (permission changes are already connected, Plan has no control per D-60; queue editing arrived with GEN-293; reordering stays outside M1, D-39) | [GEN-19](https://linear.app/gencberke/issue/GEN-19) |
| A supported blocking provider question offers Answer and Stop | [GEN-20](https://linear.app/gencberke/issue/GEN-20), [GEN-21](https://linear.app/gencberke/issue/GEN-21) (Enter bug) |
| Tasks, token usage and the live plan show in the conversation (saved plan cards already show) | [GEN-22](https://linear.app/gencberke/issue/GEN-22) |
| Files and images can be attached; file links open the chosen editor | [GEN-23](https://linear.app/gencberke/issue/GEN-23), [GEN-24](https://linear.app/gencberke/issue/GEN-24) |
| General settings save; titles are generated, also when Codex has MCP servers configured; error logs are kept | [GEN-25](https://linear.app/gencberke/issue/GEN-25), [GEN-26](https://linear.app/gencberke/issue/GEN-26), [GEN-135](https://linear.app/gencberke/issue/GEN-135), [GEN-27](https://linear.app/gencberke/issue/GEN-27) |
| A newer provider version keeps working; an update shows in the status bar and one action updates every provider (D-54) | [GEN-136](https://linear.app/gencberke/issue/GEN-136), [GEN-80](https://linear.app/gencberke/issue/GEN-80), [GEN-137](https://linear.app/gencberke/issue/GEN-137) |
| A Codex request to approve an MCP tool is answered; a question with an unknown field still shows; MCP tool calls and web searches show what they did | [GEN-131](https://linear.app/gencberke/issue/GEN-131), [GEN-132](https://linear.app/gencberke/issue/GEN-132), [GEN-134](https://linear.app/gencberke/issue/GEN-134) |
| A provider that fails says why | [GEN-133](https://linear.app/gencberke/issue/GEN-133) |
| The app is installable | [GEN-28](https://linear.app/gencberke/issue/GEN-28) |
| Pending designs are approved; keyboard and hover are tried by hand; window chrome matches | [GEN-30](https://linear.app/gencberke/issue/GEN-30), [GEN-31](https://linear.app/gencberke/issue/GEN-31), [GEN-32](https://linear.app/gencberke/issue/GEN-32), [GEN-33](https://linear.app/gencberke/issue/GEN-33) |
| The real app matches the redesigned fixtures on every connected surface (D-53) | [GEN-130](https://linear.app/gencberke/issue/GEN-130) |
| M1 acceptance on Codex and Claude Code | [GEN-29](https://linear.app/gencberke/issue/GEN-29) |

Establish the boundary before expanding a feature. Track structural steps in
its delivery package. [GEN-55](https://linear.app/gencberke/issue/GEN-55)
indexes the earlier work described in [architecture](architecture.md#planned-structure-changes).

- **Providers and Claude Code:** done for the interface: the test and scripted
  providers are out of the production build ([GEN-59](https://linear.app/gencberke/issue/GEN-59)).
  The engine supports instance-owned configuration through the [provider registry](specs/provider-registry.md).
- **Settings, composer and attachments:** feature-owned drafts, actions and
  subscriptions ([GEN-57](https://linear.app/gencberke/issue/GEN-57)); one coordinated path from preparation through
  admission to association ([GEN-58](https://linear.app/gencberke/issue/GEN-58)).
- **Controls and questions:** current controls independent of history. The
  queue rules are narrowed ([GEN-60](https://linear.app/gencberke/issue/GEN-60), done);
  question decisions are still engine methods.
- **M1 acceptance:** the deferred scope (D-41), pending designs and choices, and
  the installed-provider gates.

The current Changes panel and the history foundation are built, and the owner
accepted them in scope on 2026-11-15 ([GEN-12](https://linear.app/gencberke/issue/GEN-12), [GEN-11](https://linear.app/gencberke/issue/GEN-11)).
The review that followed queued fixes in the Foundation cleanup milestone.

### Original package scopes

The original package numbering is kept to explain inventory coverage and
dependencies. It is a scope reference, not a task list.

| Order | Package scope and inventory coverage | Observable completion boundary |
| --- | --- | --- |
| 1a | **Storage and contract foundation (D-27).** Reshape O1, O18 and S1–S4 for many Sessions and Turns: schema v2 with Session/Turn/Item/Request rows, migration that keeps v1 history readable and non-resumable (D-26), Item-level live updates, provider runtimes keyed by Session, a stored provider-instance reference (default instance), and the minimal sidebar path to start and select a Session. | Existing walking-skeleton, Codex and history native regressions (A/C/H cases) pass on the new store; a real v1 store migrates without loss; a second Session is created, selected and restored after restart. No follow-up message yet. |
| 1b | **Subsequent messages and native Codex resume.** Extend O1, O3, O6, O9, O10, O18 and P1/P7 to multiple Turns in one Session; retain a durable provider conversation reference and define runtime reuse/release. Reap owned runtimes left by a lost application run before continuing. Carries the Codex daily-use hardening in D-28 and D-29. | Send a follow-up using the same provider conversation, quit/relaunch, read history without provider availability, then explicitly continue. Stop/crash and missing native history produce truthful states without duplicate work, replayed approvals or a second runtime on the same conversation. |
| 2 | **Projects and saved Sessions.** O2, O24 and R3 Project view: create/list/rename/delete, session/project pinning, project order, folder-only Sessions and historical same-root promotion. Extend storage, snapshots and the real sidebar beyond the singleton. D-41 preserves delivered promotion but excludes new move/adoption work from M1. | Create independent Sessions, navigate between them, restart and reopen the correct history/workspace. Delete semantics are agreed before implementation. Concurrent orchestration and Activity view remain M2. |
| 3 | **Provider instances and Claude Code.** P1–P4, P7/P8 and X19: investigate Claude's supported protocol, implement its adapter, instance/account isolation, installation/sign-in checks, user environment and model/option discovery. Extend existing Codex setup to the same agreed instance boundary. | Both providers pass their relevant running-app first/follow-up/restart/approval/Stop flows with real installed providers. Capability and instance limitations remain visible; unsupported operations are not simulated. |
| 4 | **Complete conversation controls.** O3, O5–O11 and O18: queue/steer, questions as well as approvals, permission/plan modes, plans/tasks, model/option changes and runtime transitions. Finish capability-specific recovery and stream behavior. | User actions reach the chosen provider with correct ordering; queue/steer/Stop and Request races preserve truthful results. Retain Requests across restart only when still answerable. O10's user-controlled automatic continuation needs a separately agreed setting/behavior within this group; it never replays dead-process effects. |
| 5 | **Current uncommitted Changes (D-43).** C2's initial view and the required read-only G1 subset show current workspace changes, including external edits; no per-Turn diff/checkpoint-comparison UI. Preserve the standalone C1 foundation for later policy. Detailed Git/branch actions remain later work. | A real native Changes view agrees with staged/unstaged/nonignored untracked workspace state; unavailable/binary/large/error is honest, with no index/HEAD/ref mutation. Non-Git Sessions continue. Provider file-change cards alone do not close this package. |
| 6 (deferred) | **Exact Revert, beyond M1 (D-41).** Retain the mock and cost/provider/recovery research; tracked as [GEN-42](https://linear.app/gencberke/issue/GEN-42). | No M1 completion gate. A future assignment must establish backup-first restore and coherent workspace/provider/app history, including partial-failure recovery. |
| 7 | **Remaining daily-use flows.** O21, P15, CL11, X13, X15, X21 and X20's display-detail part: file/image attachments and supported document text, reported token/context usage, editor links, generated titles with the agreed global model setting/fallback and manual rename, local error logs and detail settings. | Each feature works through the native UI with durable state where appropriate. File/line links open the selected editor; unsupported attachments/usage and title failures are explicit. Fixture controls are not counted as implementation. |
| 8 | **M1 acceptance and review.** Close the connected CL2 journey surfaces and retained physical-input verification gaps for M1, then verify the combined milestone. | On both Codex and Claude, a real native flow covers first message → follow-up → restart/resume → file work/diff → further work. Session-to-Project move and exact Revert are excluded by D-41. Focused failure/recovery evidence and real keyboard/hover observations complement it. The completion owner obtains independent inspection of scope, source and evidence before declaring M1 complete; no permanent coordination chat is required. |

M1's “one session” goal is a complete daily workflow, not a one-record database
limit. It requires **both Codex and Claude Code** (P7/P8, D-9), plus ordinary
Project/Session management. The pre-M2 phase includes manually running Sessions
in one shared Project folder (D-30, GEN-257). Fork, delegation, worktrees and
the window-close setting retain their M2 scope. Search and
outside-session import keep their M3 assignments; provider updates moved into
M1 (D-54). The Neutral, Warm and Cool
color themes and window transparency moved into M1 (D-46), and the motion setting
followed them (D-47).

## Entry gates for remaining work

- **Paging:** the accepted baseline loads recent Turns first and prepends older
  Turns without moving the reader. The [spec](specs/paged-history.md),
  [contract](specs/paged-history-contract.md) and [GEN-11](https://linear.app/gencberke/issue/GEN-11)
  record the flow and its verification limits.
- **Installed app:** follow [GEN-29](https://linear.app/gencberke/issue/GEN-29)
  for both providers and [GEN-28](https://linear.app/gencberke/issue/GEN-28)
  for packaging. [D-58](decisions.md#d-58-the-app-ships-as-bytebite-code-first-release-010)
  settled the shipping identity. Choose provider runs under current authority.

The groups below follow the original packages; the number in parentheses is the
package's order in the table above.

- **Provider instances and Claude Code (3):** Claude is built on the default instance, with continuation.
  Multiple instances require the P2/settings boundary.
- **Complete conversation controls (4):** both adapters and shared mode/question/plan/steer evidence first.
  Provider questions precede queue/steer; automatic continuation needs an agreed
  setting. Window-close policy stays M2 with CL7/X20.
- **Current uncommitted Changes (5):** Project organization available; agree Git detection, first baseline,
  pre-existing-change treatment and capture failures. D-30 supplies one author per workspace.
- **Exact Revert (6):** deferred beyond M1 by D-41. A later assignment must revisit
  checkpoint behavior, provider rollback, backup-first policy and partial-failure
  recovery; this is not an open M1 gate.
- **Remaining daily-use flows (7):** small independent specs; settings storage precedes title model,
  detail level and logs where required.
- **M1 acceptance and review (8):** both providers, installable app and combined native workflow;
  physical-input and owner visual evidence remain separate requirements.

The [spec index](specs/README.md) lists the implemented engine behaviors for packages 3 to 7, from provider instances
through the remaining daily-use flows. For a remaining behavior without a spec, use the [spec workflow](workflows/spec.md). Fixtures
and old overnight permissions are a source of neither behavior nor authority.
