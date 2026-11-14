# Roadmap

Scope and delivery dependencies. [Status](status.md) owns today's assignments;
[backlog](backlog.md) owns unresolved work, and [plans](plans/README.md) owns
bounded delivery instructions. A row is not permission to start it.

The first release includes every Keep capability and the Keep part of Partial
rows in the [inventory](reference/t3code-inventory.md) (D-13), except the explicit
D-41 deferrals for Session-to-Project move and exact Revert. Later is revisited
after the first release. Behavior follows the [current specs](specs/README.md).

## Foundations and delivery history

Foundations, inventory/triage, walking skeleton, first Codex Turn, durable
history, packages 1a/1b and Project organization have functional delivery records
in the [archive](archive/README.md). Their package-era limitations are historical;
current behavior is described by domain, not by replaying those assignments.
Claude provider support remains required for M1. UI functional delivery does not
establish parity: every visible change follows [UI parity](workflows/ui-parity.md).

## Journey delivery

The [journey board](journeys.md) replaces the former U1–U3 progress tracks.
Each milestone begins with research breadth; every real package begins with
research depth. Follow the [journey workflow](workflows/journey.md): breadth,
walkable mock, owner reference review, mock depth, real connection and real
verification. Mock behavior, visual comparison and owner acceptance remain
separate evidence. A pending owner review does not block the authorized
provisional run. D-41 closes the C3 gate by deferring exact Revert beyond M1.

M1 maps J01 to package 3; J02 to packages 2/7; J03–J05 to packages 1/4;
J06 to package 1 and paging; J07/J10 to package 7; J08 to package 5. J09/package 6
is deferred beyond M1. Package 8 checks the in-scope assembled result. The
[active plan](plans/mock-first-app.md) orders breadth before real depth.
Engine and UI responsibilities may be held by one session or divided across
models (D-36); the completion owner checks the assembled app. Fixture-only
controls do not establish real behavior.

## First release milestones

D-16. Ids refer to [t3code-inventory.md](reference/t3code-inventory.md); for a Partial row only its Keep part is meant. Steps 3 to 5 build the base of M1; step 6 completes M1, then M2 and M3. Each milestone ends with a working app.

| Milestone | Goal | Rows |
| --- | --- | --- |
| M1: daily use | One session with Codex or Claude Code, from first message through file work and restart; Session-to-Project move and exact Revert are deferred (D-41). | Engine and sessions: O1–O10, O11, O18, O21, O24. Providers: P1–P4, P7, P8, P15, X19. Storage: S1–S4. Work history: C1, C2 (turn diff), G1. App: CL2, CL11, X13, X15, X21, X20 (display detail level), R3 (project view). |
| M2: orchestration | Several sessions working together, and the features that keep several sessions manageable. | O12–O17, O20, X1, R1, G2, P18, O22, CL7, X20 (window-close setting), R3 (activity view), R4, R6, X16, R7, R8. |
| M3: visibility and polish | Capabilities that stand on their own and can be added in any order. | O19, O23, P6, P16, C2 (line comments), CL9, X8, X12, X17, X20 (appearance), R5. |

The owner-approved [mock coverage](plans/mock-first-app.md#m1-journey-coverage)
preserves the completed ten-journey mock and its design gaps. D-41 defers
Session-to-Project adoption and J09 exact Revert beyond M1; managed projectless
launch remains required. D-39 retains the separate global title model, attachment
targets and queue policy. X16 moves from M3 to M2; Keep awake (R7) and Sphyrna
slash commands (R8) are also M2. C1/C2 remain M1 independently of the deferred C3. These
are future requirements, not changes already delivered by the packages below.

## M1 delivery order

The original package scopes are retained below to explain coverage and
dependencies. Completion and current next work are in status, not duplicated here.
A package starts from agreed behavior and a current assignment. Integrate the
supported UI with each slice, rather than leaving all UI work until the end.

| Order | Package scope and inventory coverage | Observable completion boundary |
| --- | --- | --- |
| 1a | **Storage and contract foundation (D-27).** Reshape O1, O18 and S1–S4 for many Sessions and Turns: schema v2 with Session/Turn/Item/Request rows, migration that keeps v1 history readable and non-resumable (D-26), Item-level live updates, provider runtimes keyed by Session, a stored provider-instance reference (default instance), and the minimal sidebar path to start and select a Session. | Existing A/C/H regressions pass on the new store; a real v1 store migrates without loss; a second Session is created, selected and restored after restart. No follow-up message yet. |
| 1b | **Subsequent messages and native Codex resume.** Extend O1, O3, O6, O9, O10, O18 and P1/P7 to multiple Turns in one Session; retain a durable provider conversation reference and define runtime reuse/release. Reap owned runtimes left by a lost application run before continuing. Carries the Codex daily-use hardening in D-28 and D-29. | Send a follow-up using the same provider conversation, quit/relaunch, read history without provider availability, then explicitly continue. Stop/crash and missing native history produce truthful states without duplicate work, replayed approvals or a second runtime on the same conversation. |
| 2 | **Projects and saved Sessions.** O2, O24 and R3 Project view: create/list/rename/delete, session/project pinning, project order, folder-only Sessions and historical same-root promotion. Extend storage, snapshots and the real sidebar beyond the singleton. D-41 preserves delivered promotion but excludes new move/adoption work from M1. | Create independent Sessions, navigate between them, restart and reopen the correct history/workspace. Delete semantics are agreed before implementation. Concurrent orchestration and Activity view remain M2. |
| 3 | **Provider instances and Claude Code.** P1–P4, P7/P8 and X19: investigate Claude's supported protocol, implement its adapter, instance/account isolation, installation/sign-in checks, user environment and model/option discovery. Extend existing Codex setup to the same agreed instance boundary. | Both providers pass their relevant running-app first/follow-up/restart/approval/Stop flows with real installed providers. Capability and instance limitations remain visible; unsupported operations are not simulated. |
| 4 | **Complete conversation controls.** O3, O5–O11 and O18: queue/steer, questions as well as approvals, permission/plan modes, plans/tasks, model/option changes and runtime transitions. Finish capability-specific recovery and stream behavior. | User actions reach the chosen provider with correct ordering; queue/steer/Stop and Request races preserve truthful results. Retain Requests across restart only when still answerable. O10's user-controlled automatic continuation needs a separately agreed setting/behavior within this group; it never replays dead-process effects. |
| 5 | **Checkpoints and turn diffs.** C1, C2's M1 part, O4 and G1's M1 part: Git baseline/capture, branch display, turn settlement and real workspace-derived diffs. Specify pre-existing changes, capture failures and the non-Git-to-Git boundary (D-8). | A Turn's diff matches actual workspace changes and its checkpoint; capture failure is visible. Non-Git Sessions continue to work with unavailable checkpoint operations clearly shown. Diff line comments and worktree management retain their later milestone assignments. |
| 6 (deferred) | **Exact Revert, beyond M1 (D-41).** Retain the mock and cost/provider/recovery research in backlog U-16. | No M1 completion gate. A future assignment must establish backup-first restore and coherent workspace/provider/app history, including partial-failure recovery. |
| 7 | **Remaining daily-use flows.** O21, P15, CL11, X13, X15, X21 and X20's display-detail part: file/image attachments and supported document text, reported token/context usage, editor links, generated titles with the agreed global model setting/fallback and manual rename, local error logs and detail settings. | Each feature works through the native UI with durable state where appropriate. File/line links open the selected editor; unsupported attachments/usage and title failures are explicit. Fixture controls are not counted as implementation. |
| 8 | **M1 acceptance and review.** Close the connected CL2 journey surfaces and retained physical-input verification gaps for M1, then verify the combined milestone. | On both Codex and Claude, a real native flow covers first message → follow-up → restart/resume → file work/diff → further work. Session-to-Project move and exact Revert are excluded by D-41. Focused failure/recovery evidence and real keyboard/hover observations complement it. The completion owner obtains independent inspection of scope, source and evidence before declaring M1 complete; no permanent coordination chat is required. |

M1's “one session” goal is a complete daily workflow, not a one-record database
limit. It requires **both Codex and Claude Code** (P7/P8, D-9), plus ordinary
Project/Session management; it does not pull M2's fork, delegation, concurrent
orchestration, worktrees or window-close setting forward. Search, outside-session
import, provider updates and appearance polish keep their M3 assignments.

## Entry gates for remaining work

- **Paging:** D-38's correction narrows the intended UI to ordinary upward
  loading: latest 2–3 Turns, a small top-edge indicator, then an older Turn
  prepended without a jump. The first broad draft was rejected. Review the
  [replacement](design/paging-states.md) and reconcile the draft
  [spec](specs/paged-history.md)/[contract](specs/paged-history-contract.md)
  before dispatching the [plan](plans/paged-history-brief.md). No retention,
  body-navigation or clipboard redesign is implied.
- **Claude and packaging:** the active mock-first run authorizes Claude protocol
  investigation and implementation under its run assignment. [Findings](reference/claude-protocol-findings.md) distinguish read, observed and synthetic evidence. Packaging needs an owner choice of code identity;
  its earlier proposed slot after 1b was not executed and is not a current dispatch.
- **Group 3:** investigate then agree Claude with continuation from the start;
  default instance first. Multiple instances require the P2/settings boundary.
- **Group 4:** both adapters and shared mode/question/plan/steer evidence first.
  Provider questions precede queue/steer; automatic continuation needs an agreed
  setting. Window-close policy stays M2 with CL7/X20.
- **Group 5:** Project organization available; agree Git detection, first baseline,
  pre-existing-change treatment and capture failures. D-30 supplies one author per workspace.
- **Group 6:** deferred beyond M1 by D-41. A later assignment must revisit
  checkpoint behavior, provider rollback, backup-first policy and partial-failure
  recovery; this is not an open M1 gate.
- **Group 7:** small independent specs; settings storage precedes title model,
  detail level and logs where required.
- **Group 8:** both providers, installable app and combined native workflow;
  physical-input and owner visual evidence remain separate requirements.

Groups 3–7 have no agreed detailed specs yet. Do not invent them from fixtures,
reference implementations or old overnight permissions.
