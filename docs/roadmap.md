# Roadmap

Steps are done in order. Each has an output and a condition for being done. Update the status column in the same change that completes a step.

**Now:** steps 3 and 4 and the first durable-history subset of step 5 are accepted after independent review and corrections. Completed messages and truthful recovery are implemented; package 1a (multi-Session storage/contracts/list foundation) is implemented and strict-reviewed with all required gates passed; 1b native Codex resume and subsequent messages are implemented and strict-reviewed, with all deterministic and live gates passed. Group 2 is implemented and accepted after actual folder-picker input and all 49 native variants passed (see `projects-and-sessions-brief.md`). The overnight UI reserve corrected palette focus return and added honest fixture diagnostics; the later post-Group-2 pass aligns working flows and records verified/remaining design parity in `design/ui-implementation-checkpoint.md`. Owner visual review and broader physical U2 acceptance remain open. See `status.md` for assignments.

The first release includes every capability marked Keep in the inventory and the Keep parts of Partial rows (D-13). Later rows and parts are not included; they are revisited after the first release. The first release is built in three milestones (D-16), listed at the end of this file.

| #   | Step                    | Status      |
| --- | ----------------------- | ----------- |
| 0   | Foundations             | done        |
| 1   | T3 Code inventory       | done        |
| 2   | Triage and open decisions | done        |
| 3   | Walking skeleton        | done        |
| 4   | First real provider     | done |
| 5   | Durable sessions         | done for Codex; Claude pending |
| 6   | Slices by spec          | not started |

## 0. Foundations

Product definition, glossary, architecture sketch, decisions, style guide, design tokens, spec template.

## 1. T3 Code inventory

Read-only pass over `../t3code` at the pinned commit.

Output: `docs/reference/t3code-inventory.md`, one table row per capability: name, one-line description, source paths, what it depends on, and an empty decision column. Group rows by area (orchestration, providers, persistence, checkpointing, git and source control, terminal, auth and remote, clients, cloud). Start from T3 Code's own `docs/orchestration-v2/` and `docs/internals/`.

Also answer in that file, with evidence: which harnesses can be driven without an official SDK and over which protocol, and what Rust libraries exist for those protocols (see D-1).

Done when: every top-level directory under `apps/server/src` and every package under `packages/` is covered by a row or listed as out of scope with a reason. No decisions are made in this step.

## 2. Triage and open decisions

Owner marks each inventory row keep / cut / later. Owner confirms or changes the `proposed` entries in `docs/decisions.md`.

Output: filled decision column; `docs/product.md` non-goals updated from the cuts; `docs/reference/orca-screens.md` mapping Sphyrna's surfaces (sidebar of projects and sessions, session view, composer, diff, approvals) to Orca patterns.

Done when: every row has a decision from the inventory's fixed label set, every part of a Partial row is Keep, Later or Cut, and no decision that step 3 depends on is `proposed`.

## 3. Walking skeleton

The thinnest process-to-UI path, with a scripted fake provider child process. Scope is agreed in `specs/walking-skeleton.md` (D-17 to D-20); implementation ownership is in `walking-skeleton-brief.md` and `status.md`.

Output: Cargo workspace and Tauri app; contracts crate with ts-rs-generated TypeScript types; a scripted fake provider child process; in-memory Tokio engine that starts a session and runs a turn through completion, interruption or failure; UI that shows the streamed turn with the existing composites, mapped from the generated contracts (`architecture.md`, "UI and engine seam"); actual-app acceptance infrastructure and one command that runs format, lint, meaningful tests and type checks, recorded in `AGENTS.md`. SQLite and recovery after application restart remain in step 5.

Done when: the agreed acceptance matrix passes in the running Tauri app, the relevant engine integration checks pass without a window, and the report includes reproducible commands and runtime evidence (`testing.md`). A browser-only or mocked IPC test does not satisfy app acceptance.

## 4. First real provider

Codex is first, using app-server over stdio (D-21), with file writing and approvals (D-22) under workspace-write/on-request (D-23). Behavior and acceptance are agreed in `specs/first-codex-turn.md`; the bounded assignment is `first-codex-brief.md`. Establish protocol compatibility through implementation evidence. The Claude protocol investigation was not done in this step; it is scheduled under "Parallel, document-only work" below. The first release must support both Codex and Claude Code (D-9).

Output: an adapter that satisfies shared lifecycle conformance with the fake provider, plus the spec's scripted and real-provider native acceptance, including real file effects and approvals. Delivery and corrections, including the concurrent-discovery follow-up, are accepted. Evidence and actual build/platform limits are in `first-codex-brief.md`.

## 5. Durable sessions

Output: persistence spec; sessions, turns and their history survive restart; a provider runtime is resumed where the harness supports it. This is required for the first release.

First accepted subset: `specs/durable-history.md` and `durable-history-brief.md` (D-24/D-25). Completed-message history, ownership, transactional writes and truthful recovery come first. Provider resume and subsequent messages are excluded from this package, so its acceptance alone cannot close step 5.

## 6. Slices by spec

One kept domain at a time: spec, owner agreement, implementation, verification. Slices follow the milestones below, M1 first.

## UI track

Runs alongside the engine steps and is owned by the UI track in `status.md`. UI work follows `workflows/ui-composite.md`. The owner schedules alignment passes after engine batches; `design/ui-implementation-checkpoint.md` records their concrete app/design boundary. Until the engine exists, composites run on fixture data only.

| # | Stage | Status |
| --- | --- | --- |
| U1 | Screen map and component foundation | done (hover and focus check left as debt, `design/ui-backlog.md`) |
| U2 | Shell and screens | partial: connected Codex launch/continuation and Project/Session screens; parity checkpoint in `design/ui-implementation-checkpoint.md` |
| U3 | Engine wiring | partial: accepted foundation, Codex continuation and Project/Session organization; later M1 domains remain |

- **U1. Screen map and component foundation.** Output: `reference/orca-screens.md`, and composites with fixtures for the M1 surfaces (session list, session view, timeline Items, Requests, turn changes, composer). Done when every M1 surface in `orca-screens.md` has a composite whose fixtures pass the `ui-composite.md` checks, and the remaining work is in `design/ui-backlog.md`.
- **U2. Shell and screens.** Starts when step 3 creates the Tauri shell. Output: `apps/desktop/src/screens/` laying out the composites in the shell; the WebKit check from the backlog. Done when the app opens the session view in Tauri on fixture data.
- **U3. Engine wiring.** Follows the engine slices of each milestone. Output: one mapping module per feature from the generated contracts to view types. Done when a milestone's surfaces show real engine data.

## First release milestones

D-16. Ids refer to `reference/t3code-inventory.md`; for a Partial row only its Keep part is meant. Steps 3 to 5 build the base of M1; step 6 completes M1, then M2 and M3. Each milestone ends with a working app.

| Milestone | Goal | Rows |
| --- | --- | --- |
| M1: daily use | One session with Codex or Claude Code, from first message to revert, surviving restart. | Engine and sessions: O1–O10, O11, O18, O21, O24. Providers: P1–P4, P7, P8, P15, X19. Storage: S1–S4. Work history: C1, C2 (turn diff), C3, G1. App: CL2, CL11, X13, X15, X21, X20 (display detail level), R3 (project view). |
| M2: orchestration | Several sessions working together, and the features that keep several sessions manageable. | O12–O17, O20, X1, R1, G2, P18, O22, CL7, X20 (window-close setting), R3 (activity view), R4, R6. |
| M3: visibility and polish | Capabilities that stand on their own and can be added in any order. | O19, O23, P6, P16, C2 (line comments), CL9, X8, X12, X16, X17, X20 (appearance), R5. |

## M1 delivery plan

Planning update, 2026-11-12. This breaks the existing M1 scope into a recommended
delivery order; it does not dispatch implementation or settle open product
behavior. Each numbered group may need smaller spec/implementation/review
packages. Complete a bounded package and review its evidence before opening the
next. UI wiring travels with each engine slice, not in a final integration batch.

**Accepted base:** one Session and its first Codex Turn, real file operations and
live approvals, Stop/failure/Quit, completed-Item SQLite history and truthful
restart recovery. These are bounded subsets of the M1 rows, not completion of
their full scope. The subsequent accepted 1a/1b packages add multiple Sessions and explicit native
Codex follow-up after restart. Provider-reported file changes are not checkpoint-based turn diffs.

| Order | Remaining work and inventory coverage | Observable completion boundary |
| --- | --- | --- |
| 1a | **Storage and contract foundation (D-27).** Reshape O1, O18 and S1–S4 for many Sessions and Turns: schema v2 with Session/Turn/Item/Request rows, migration that keeps v1 history readable and non-resumable (D-26), Item-level live updates, provider runtimes keyed by Session, a stored provider-instance reference (default instance), and the minimal sidebar path to start and select a Session. | Existing A/C/H regressions pass on the new store; a real v1 store migrates without loss; a second Session is created, selected and restored after restart. No follow-up message yet. |
| 1b | **Subsequent messages and native Codex resume.** Extend O1, O3, O6, O9, O10, O18 and P1/P7 to multiple Turns in one Session; retain a durable provider conversation reference and define runtime reuse/release. Reap owned runtimes left by a lost application run before continuing. Carries the Codex daily-use hardening in D-28 and D-29. | Send a follow-up using the same provider conversation, quit/relaunch, read history without provider availability, then explicitly continue. Stop/crash and missing native history produce truthful states without duplicate work, replayed approvals or a second runtime on the same conversation. |
| 2 | **Projects and saved Sessions.** O2, O24 and R3 Project view: create/list/rename/delete, session/project pinning, project order, folder-only Sessions and promotion into a Project. Extend storage, snapshots and the real sidebar beyond the singleton. | Create independent Sessions, navigate between them, restart and reopen the correct history/workspace. Delete semantics are agreed before implementation. Concurrent orchestration and Activity view remain M2. |
| 3 | **Provider instances and Claude Code.** P1–P4, P7/P8 and X19: investigate Claude's supported protocol, implement its adapter, instance/account isolation, installation/sign-in checks, user environment and model/option discovery. Extend existing Codex setup to the same agreed instance boundary. | Both providers pass their relevant running-app first/follow-up/restart/approval/Stop flows with real installed providers. Capability and instance limitations remain visible; unsupported operations are not simulated. |
| 4 | **Complete conversation controls.** O3, O5–O11 and O18: queue/steer, questions as well as approvals, permission/plan modes, plans/tasks, model/option changes and runtime transitions. Finish capability-specific recovery and stream behavior. | User actions reach the chosen provider with correct ordering; queue/steer/Stop and Request races preserve truthful results. Retain Requests across restart only when still answerable. O10's user-controlled automatic continuation needs a separately agreed setting/behavior within this group; it never replays dead-process effects. |
| 5 | **Checkpoints and turn diffs.** C1, C2's M1 part, O4 and G1's M1 part: Git baseline/capture, branch display, turn settlement and real workspace-derived diffs. Specify pre-existing changes, capture failures and the non-Git-to-Git boundary (D-8). | A Turn's diff matches actual workspace changes and its checkpoint; capture failure is visible. Non-Git Sessions continue to work with unavailable checkpoint operations clearly shown. Diff line comments and worktree management retain their later milestone assignments. |
| 6 | **Revert.** C3: restore workspace and Session history to an agreed checkpoint, with provider rollback/resume consistency and protection for unrelated local changes. | Real files, visible history and the next provider Turn agree after revert and restart. Provider limitations, dirty-workspace policy and partial failure/recovery are specified and exercised before acceptance. |
| 7 | **Remaining daily-use flows.** O21, P15, CL11, X13, X15, X21 and X20's display-detail part: file/image attachments and supported document text, reported token/context usage, editor links, generated titles with the agreed global model setting/fallback and manual rename, local error logs and detail settings. | Each feature works through the native UI with durable state where appropriate. File/line links open the selected editor; unsupported attachments/usage and title failures are explicit. Fixture controls are not counted as implementation. |
| 8 | **M1 acceptance and review.** Close the connected CL2/U2/U3 surface and retained physical-input verification gaps for M1, then verify the combined milestone. | On both Codex and Claude, a real native flow covers first message → follow-up → restart/resume → file work/diff → revert → further work. Focused failure/recovery evidence and real keyboard/hover observations complement it. Coordination inspects scope, source and evidence independently before declaring M1 complete. |

M1's “one session” goal is a complete daily workflow, not a one-record database
limit. It requires **both Codex and Claude Code** (P7/P8, D-9), plus ordinary
Project/Session management; it does not pull M2's fork, delegation, concurrent
orchestration, worktrees or window-close setting forward. Search, outside-session
import, provider updates and appearance polish keep their M3 assignments.

### Package 1: accepted direction and remaining spec

Revised 2026-11-12 after the independent review (`independent-review-2026-11-12.md`);
the owner approved its recommendations.

- **Why 1a comes first.** D-26 keeps old history while a new Session is created,
  so the store, contracts and sidebar must hold more than one Session before any
  follow-up can be sent. The pre-foundation store rewrote the whole application history
  on every commit and the live stream resent the whole Session on every delta;
  both were reshaped once, for many Sessions and Turns, instead of once per package
  (D-27). General Project/Session management (group 2) stays separate.
- **Before the 1b spec:** record a short protocol investigation in `reference/`,
  as was done for the first Codex Turn. The installed 0.167.0 stable schema has
  `thread/resume`, `turn/steer`, `thread/fork` and `thread/revert` (history only,
  no file changes); runtime behavior is unverified. Establish what happens when
  the native history or workspace is missing, whether policy is re-applied on
  resume, and whether a session-scoped approval grant survives resume.
- **Failure behavior:** preserve the history and show an explicit
  unavailable/retry state; never silently start a context-free replacement
  conversation, and never present saved Items as a resumable provider conversation.

### Parallel, document-only work

Neither item changes product code or blocks 1a.

- **Claude protocol findings.** M1 cannot close without Claude (D-9) and its
  protocol is unknown. Investigate now so the provider boundary reshaped in 1a/1b
  is not fitted to Codex alone; implementation stays in group 3. Output: a findings
  file in `reference/` covering transport, approvals, interrupt, resume, rollback
  and what remains unverified.
- **Packaging investigation.** The app runs only through `pnpm dev`
  (`bundle.active` is false). Establish what an installable macOS `.app` with a
  stable code identity needs: the adjacent runtime launcher, protected-folder
  consent, and GUI-launch environment (X19). A bundled app is also the accessible
  native surface the open hover/keyboard verification needs. Build the installable
  app right after 1b so daily use starts before the remaining groups.

### Notes for later groups

- **Group 3:** deliver the Claude adapter on the default instance first; several
  instances per provider (P2) need a settings store, which the inventory makes a
  dependency (P2 depends on X20) and which no earlier group provides.
- **Group 4:** provider questions come first; today a question fails the Turn.
  Queue/steer, modes and automatic continuation follow.
- **Group 5:** one active Turn per workspace in M1 (D-30), so a Turn's diff has
  one author.
- **CL2:** its window-close setting is delivered in M2 with CL7 and X20, not in M1.

### Readiness to M1

State on 2026-11-13. Implementation happens in a separate implementation session
from the briefs; a package starts only from an `agreed` spec.

| Order | Spec and brief | Before implementation can start |
| --- | --- | --- |
| 1a | `specs/session-foundation.md` (implemented), `session-foundation-brief.md` | Complete and strict-reviewed; all required deterministic/live gates passed. |
| 1b | `specs/session-continuation.md`, `session-continuation-brief.md` | 1a complete. Complete and strict-reviewed; T1–T8, headless and live LT1/LT2/L2 passed. |
| A, B | `m1-investigations.md` | Technically independent; owner explicitly excluded them from this overnight run. Await a separate request. |
| Installable app | Follows investigation B | Its findings and the owner's choice on code identity. Build it right after 1b. |
| 2 | `specs/projects-and-sessions.md` (implemented) | 1b accepted. Brief agreed under conditional overnight authority. Complete and strict-reviewed; actual picker follow-up and final combined check passed. See `projects-and-sessions-brief.md`. |
| 3 | not written | Investigation A and the owner's choice of Claude path. Then a first-Claude-Turn spec modeled on `specs/first-codex-turn.md`, with continuation included from the start. Provider instances (P2) are specified separately, once a settings store has a home. |
| 4 | not written | Both adapters accepted. Needs an investigation of shared permission modes (D-7) and of each provider's question, plan and steer protocol. Provider questions are specified first. |
| 5 | not written | Group 2 accepted. Needs the D-8 answers: how a folder is detected as Git, the first baseline, and what happens to changes that existed before the Turn. |
| 6 | not written | Group 5 accepted, and each provider's history rollback verified (Codex has a history-only revert in the 0.167.0 schema; Claude is unknown). Needs the dirty-workspace and partial-failure policy. |
| 7 | not written | Independent small specs; a settings store is the shared prerequisite for titles' model setting, detail level and logs. |
| 8 | no spec | Installable app available for physical input verification; both providers pass the combined flow. |

Groups 3 to 7 are deliberately unspecified: each depends on evidence or on an
owner answer that does not exist yet, and a spec written now would be guesswork.
