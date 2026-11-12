# Roadmap

Steps are done in order. Each has an output and a condition for being done. Update the status column in the same change that completes a step.

**Now:** steps 3 and 4 and the first durable-history subset of step 5 are accepted after independent review and corrections. Completed messages and truthful recovery are implemented; provider resume/subsequent messages remain the next unscheduled product slice. The overnight UI reserve corrected palette focus return and added honest fixture diagnostics; physical hover/keyboard acceptance remains open, as does broader U2. See `status.md` for assignments.

The first release includes every capability marked Keep in the inventory and the Keep parts of Partial rows (D-13). Later rows and parts are not included; they are revisited after the first release. The first release is built in three milestones (D-16), listed at the end of this file.

| #   | Step                    | Status      |
| --- | ----------------------- | ----------- |
| 0   | Foundations             | done        |
| 1   | T3 Code inventory       | done        |
| 2   | Triage and open decisions | done        |
| 3   | Walking skeleton        | done        |
| 4   | First real provider     | done |
| 5   | Durable sessions         | history subset done; resume pending |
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

Codex is first, using app-server over stdio (D-21), with file writing and approvals (D-22) under workspace-write/on-request (D-23). Behavior and acceptance are agreed in `specs/first-codex-turn.md`; the bounded assignment is `first-codex-brief.md`. Establish protocol compatibility through implementation evidence and investigate the later Claude path separately. The first release must support both Codex and Claude Code (D-9).

Output: an adapter that satisfies shared lifecycle conformance with the fake provider, plus the spec's scripted and real-provider native acceptance, including real file effects and approvals. Delivery and corrections, including the concurrent-discovery follow-up, are accepted. Evidence and actual build/platform limits are in `first-codex-brief.md`.

## 5. Durable sessions

Output: persistence spec; sessions, turns and their history survive restart; a provider runtime is resumed where the harness supports it. This is required for the first release.

First accepted subset: `specs/durable-history.md` and `durable-history-brief.md` (D-24/D-25). Completed-message history, ownership, transactional writes and truthful recovery come first. Provider resume and subsequent messages are excluded from this package, so its acceptance alone cannot close step 5.

## 6. Slices by spec

One kept domain at a time: spec, owner agreement, implementation, verification. Slices follow the milestones below, M1 first.

## UI track

Runs alongside the engine steps and is owned by the UI track in `status.md`. UI work follows `workflows/ui-composite.md`. Until the engine exists, composites run on fixture data only.

| # | Stage | Status |
| --- | --- | --- |
| U1 | Screen map and component foundation | done (hover and focus check left as debt, `design/ui-backlog.md`) |
| U2 | Shell and screens | partial: native first-Turn setup/history; broader surfaces remain fixtures |
| U3 | Engine wiring | partial: first Codex Turn and durable-history subset |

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
