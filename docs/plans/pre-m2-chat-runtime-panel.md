# Pre-M2 chat flow, runtime lifecycle and right panel consolidation

Status: draft

## Why this plan exists

On 2026-11-24 the owner reviewed the project's direction before entering M2
multi-session orchestration and confirmed a strategic choice:

1. **Keep the Rust engine ([D-1](../decisions.md#d-1-the-engine-is-written-in-rust)).**
   The owner wants a lightweight native desktop application and a genuine,
   production-grade Rust engine with first-class Codex and Claude Code adapters,
   rather than forking an Electron/TypeScript backend.
2. **Consolidate the core chat experience, runtime lifecycle and side panel
   before M2.** Slice-by-slice M1 delivery proved individual capabilities, but
   left holistic gaps that break daily trust:
   - **Process lifecycle blind spots:** Under [D-31](../decisions.md#d-31-one-provider-runtime-per-turn)
     and launchd coalition cleanup, finishing a Turn killed the provider CLI and
     its child processes. When Claude started a background dev server and paused
     for the owner to inspect it, the port died immediately because "Turn ended"
     was conflated with "process may be killed".
   - **Raw and uneven chat presentation:** Tool calls still surface raw labels
     (such as `"Running a command"`) instead of describing what is actually
     happening; reasoning disclosures sometimes expand to an empty body; the
     centered Turn divider feels heavy compared with Codex Desktop's quiet
     left-aligned line; rich Markdown (tables, emphasis, inline code, inline
     image previews) and interactive file links are incomplete.
   - **Client history fragility and WebKit cost:** The multi-collection
     residency/paging cache in `apps/desktop/src/app/session-history-state.ts`
     and `history-*.ts` adds complexity to basic chat flows while M2 Air
     measurements show WebKit streaming CPU and RAM remain a primary bottleneck.
   - **Under-used right side panel:** The right panel currently holds only
     `Changes`, leaving no in-app home for inspecting referenced files, viewing
     session outputs, or seeing and stopping live background tasks.

Future agents reading this plan should treat it as the **foundation gate before
M2**: adding multi-session orchestration, delegation, worktrees and MCP servers
on top of an unstable chat loop or a destructive per-Turn runtime model would
only multiply defects.

## Goal and user outcome

Before M2 starts, daily one-session work with both Codex and Claude Code feels
calm, predictable, fast and trustworthy:

- Conversations can grow indefinitely without breaking scroll position,
  duplicating streamed text, or degrading WebKit responsiveness.
- A provider pausing after launching a background task or dev server keeps that
  work alive, visible and user-controllable in the right panel instead of
  silently killing it.
- Tool activity reads in plain human language, reasoning only opens when real
  content exists, and replies follow Codex Desktop's calm reading rhythm
  (left-aligned `Worked for <duration> ›` with subtle model/token info, clean
  borderless tables, inline image previews, and compact `Edited N files` cards).
- Clicking a file reference in chat opens that file at the target line inside
  the tabbed right side panel (`Files`), with one-click handoff to the user's
  preferred external editor.

## Architectural principles

Every workstream in this plan preserves four invariants:

1. **Closed, extensible Item alphabet.** Future capabilities (MCP tool calls,
   provider skills, web search, background tasks, subagents) must not require
   bespoke chat state machines. Every Turn item maps to one of seven structural
   primitives:
   - User message (text + attachments)
   - Assistant prose (streamed Markdown)
   - Reasoning (expandable only when readable content exists)
   - Work / Tool item (human-readable action title, grouped consecutive runs,
     status, structured output/diff/detail)
   - Interactive Request (Approval, Question, or MCP elicitation docked in the
     composer slot, leaving a one-line receipt in the timeline)
   - Background / Child Work row (live status, summary, link to detail/stop)
   - Notice / Fallback (errors, interruption, compaction, and any unrecognized
     non-blocking provider event per [D-29](../decisions.md#d-29-non-blocking-unsupported-provider-activity-is-shown-not-fatal))
2. **Hot vs Cold timeline separation.** Settled Turns are immutable and cold:
   their intermediate work folds into one collapsed summary row, and older Turns
   stay out of the live DOM. Only the single active Turn at the bottom (and its
   active tail item) mutates during streaming.
3. **Session-aware runtime lifecycle (revising D-31).** Turn settlement does not
   imply process teardown:
   - **Pinned alive:** Any Session with an active Turn, a pending Request, or a
     live background task / child process is never idle-evicted.
   - **Bounded warm pool (performance / latency sweet spot):** Quiet Sessions
     with no background work stay warm in an LRU pool of **2–3 runtimes** with
     a **5–10 minute idle TTL** (prioritizing the currently open Session).
     Back-and-forth turns get zero cold-start delay while RAM stays bounded on
     M2 Air class hardware. Evicted Sessions transparently resume on the next
     message via native provider continuation.
   - **Explicit cleanup:** Live background tasks stop only on user Stop
     (per-task or Session-wide), Session deletion, or explicit App Quit.
4. **Evaluate mature open-source libraries first.** Before building generic UI
   or platform machinery—such as the file tree (`Headless Tree`), code/file
   previewer (extending Pierre or a lightweight highlighter), virtualization,
   and later features like embedded Browser, Side Chat, or Computer Use—conduct
   a bounded evaluation of maintained open-source solutions under the rules in
   [architecture.md](../architecture.md#libraries-for-generic-interface-work).

## Scope and exclusions

### In scope (four connected workstreams)

1. **Engine runtime lifecycle and background task ownership**
   - Replace strict per-Turn teardown ([D-31](../decisions.md#d-31-one-provider-runtime-per-turn))
     with the warm LRU pool + idle TTL + background-work pin policy ([D-56 #5](../decisions.md#d-56-hardening-round-choices-before-the-critique)).
   - Track live background tasks / long-running child processes started by Codex
     and Claude Code as explicit Session entities with status, bounded log tail,
     and user-triggered Stop.
   - Preserve crash/quit cleanup guarantees so no orphaned provider processes
     outlive explicit Quit.

2. **Adapter normalization and meaningful activity metadata**
   - Extract human-readable action titles and targets from provider tool calls
     and shell commands (for example `Read native.rs`, `Searched for ...`,
     `Running vite`, `Executing stb_run_atomic_guarded.sql`, `Created run.py`)
     instead of raw `"Running a command"` / `"tool call"` labels.
   - Support consecutive tool-run grouping summaries (such as
     `Edited a file, read files, ran commands`).
   - Fix reasoning ingestion and projection so blocks without readable text
     never surface an empty expandable disclosure.
   - Expose per-Turn edited-file rollup data (`Edited N files +A -D`) and
     Session-produced file references (`Outputs`) cleanly through contracts.

3. **Codex-inspired chat timeline and Hot/Cold UI logic**
   - Adopt Codex Desktop's calm, readable timeline hierarchy:
     - Left-aligned Turn line (`Worked for 22s ›`) with subtle model and token
       metadata beside it, replacing the heavy centered divider.
     - Borderless, crisp Markdown tables (out of a card well), clean code
       blocks, proper bold/inline-code/accent typography, inline image previews
       (thumbnail + expandable preview), and clickable file/line chips.
     - Compact `Edited N files` Turn rollup card with `View changes` jump to the
       right panel.
   - Simplify the frontend history/residency layer
     (`apps/desktop/src/app/session-history-state.ts` and `history-*.ts`) around
     the Hot/Cold model to eliminate state-machine fragility and lower WebKit
     streaming CPU and memory usage.
   - Harden scroll ownership: zero anchor jump while reading older history,
     prepending older Turns, or toggling disclosures; clean bottom `↓`
     jump-to-latest control.

4. **Tabbed right side panel and bidirectional chat integration**
   - Upgrade the right side panel from a single `Changes` view to a per-Session
     tabbed workspace supporting three tools in this phase:
     - **Changes** (existing uncommitted workspace diff panel, reachable from
       chat's `Edited N files → View changes`).
     - **Files** (project file tree + in-panel file viewer that opens directly
       to a referenced line, with a one-click `Open in <Editor>` action).
     - **Background tasks** (list of running/recent background processes for the
       Session, live bounded output tail, and per-task Stop control).
   - Wire clickable file/line references in chat prose, tool lines and outputs
     to open in the right panel's `Files` tab by default.
   - Add a compact **Session Inspector popover** in the session bar (modeled on
     Claude Desktop's overview): Environment / Git branch, Context %, connected
     MCP / Connectors status, `Outputs`, and `Changes` summary.

### Exclusions and boundaries

- **Permanent non-goals (unchanged from [product.md](../product.md#non-goals)):**
  user-operated in-app Terminal and iOS Simulator / Android Emulator panel.
- **Deferred beyond this phase (kept for M2 / Later, with open-source research
  before implementation):** embedded Browser panel, Side Chat, Computer Use,
  multi-session delegation / fork / worktrees / app MCP server.
- **No silent architecture regressions:** Rust engine boundary invariants
  ([D-3](../decisions.md#d-3-the-engine-is-a-ui-independent-core-behind-a-typed-protocol),
  `pnpm check:rust-boundaries`), SQLite atomic receipts, and UI layer lint rules
  remain in force.

## End-to-end edge-case matrix

Implementation specs and tests for each workstream must explicitly cover these
transitions so daily-use regressions cannot slip through:

| Scenario | Required behavior |
| --- | --- |
| Agent starts a dev server or background task, then finishes its Turn | Turn settles normally; runtime and child process stay pinned alive; task appears in right panel `Background tasks` with output and Stop control. |
| Quiet Session has no background tasks and exceeds warm pool size or idle TTL | Runtime closes cleanly with no error notice; next user message transparently resumes native provider conversation. |
| User clicks Stop during an active Turn while a background task is also running | Active Turn interrupts and settles truthfully; partial text stays visible until relaunch ([D-37](../decisions.md#d-37-project-groups-recents-approval-options-and-launch-connection)); explicit policy defines whether Stop affects only the Turn or asks/offers stopping background tasks. |
| User quits the app (⌘Q) while warm runtimes or background tasks are alive | Explicit Quit awaits bounded cleanup of all owned runtimes and child coalitions so no stray server or CLI survives. |
| Provider emits reasoning duration or encrypted block with empty text | Timeline shows duration/status truthfully with **no** expandable empty box. |
| Provider emits unknown tool type, MCP call, or out-of-order stream event | Adapter normalizes into a readable generic Work item or non-blocking Notice ([D-29](../decisions.md#d-29-non-blocking-unsupported-provider-activity-is-shown-not-fatal)); Turn continues without stalling or corrupting item order. |
| Live streaming item transitions to persisted SQLite item on settlement | Zero visual jump, zero duplicated text, no dropped trailing tokens; composer draft stays intact if a send fails or times out. |
| User scrolls up to read older history while a Turn streams, prepends older Turns, or toggles a tool card | Reading anchor stays fixed; auto-follow pauses cleanly and `↓` jump-to-latest pill appears. |
| User clicks a file reference in chat (`path:line`) | Opens in right panel `Files` tab scrolled to `line` (with one-click external editor button); deleted, binary, or oversized files render an honest notice instead of failing silently. |
| Long conversation (50+ Turns) and parallel open Sessions on M2 Air | Settled Turns stay cold/folded; warm pool caps idle CLIs; streaming WebKit CPU and RSS stay within [GEN-62](https://linear.app/gencberke/issue/GEN-62) measurement budgets. |

## Execution order and dependencies

Workstreams proceed in this dependency order. No workstream starts implementation
until its spec/design slice is agreed or authorized by the owner.

1. **Specifications, decisions and library evaluation**
   - Write the session-aware runtime lifecycle and background-tasks spec
     (superseding [D-31](../decisions.md#d-31-one-provider-runtime-per-turn) via
     a new accepted decision).
   - Evaluate open-source candidates for the `Files` tree/viewer (such as
     `Headless Tree` and extending `Pierre Diffs` / syntax viewer) and record
     results in [architecture.md](../architecture.md#libraries-for-generic-interface-work).
   - Finalize design fixtures for the Codex-inspired Turn line, grouped tool
     runs, `Edited N files` card, tabbed right panel (`Files`, `Background
     tasks`), and Session Inspector popover (building on the 2026-11-23
     `fullness-proposal` fixture).
2. **Engine runtime lifecycle and background tasks**
   - Implement the bounded warm LRU pool, idle TTL, background-task pin,
     bounded output tail, and Stop commands across `sphyrna-runtime`,
     `sphyrna-engine`, `sphyrna-codex`, `sphyrna-claude`, and
     `sphyrna-contracts`.
3. **Adapter normalization and Turn summaries**
   - Implement human-readable action title derivation, tool-run grouping fields,
     truthful reasoning content gating, and per-Turn edited-files / outputs
     projections.
4. **Hot/Cold frontend history simplification and timeline overhaul**
   - Simplify `session-history-state.ts` and `history-*.ts` around the Hot/Cold
     model, harden scroll/follow/prepend ownership, and connect the approved
     Codex-inspired timeline composites, rich Markdown, inline image previews,
     and Turn rollup cards.
   - Re-run M2 Air streaming CPU/RAM measurements to verify WebKit overhead
     drops rather than regresses.
5. **Tabbed right side panel and chat-to-panel wiring**
   - Build the tabbed right panel shell (`Changes`, `Files`, `Background
     tasks`), Session Inspector popover, and default in-panel file link routing
     with external-editor handoff.

## Ownership, acceptance and checks

- **Path owners:**
  - Engine, runtime and adapters: `crates/sphyrna-runtime/`,
    `crates/sphyrna-engine/`, `crates/sphyrna-codex/`, `crates/sphyrna-claude/`,
    `crates/sphyrna-contracts/`, `apps/desktop/src-tauri/`
  - Frontend state, timeline and right panel: `apps/desktop/src/app/`,
    `apps/desktop/src/real-source/`, `apps/desktop/src/screens/`,
    `apps/desktop/src/components/`
  - Specs and design docs: `docs/specs/`, `docs/design/`, `docs/decisions.md`
- **Completion owner:** To be assigned per Linear issue when the owner
  dispatches each workstream; one completion owner verifies the assembled
  real-app flow before moving visible work to `In Review` ([D-36](../decisions.md#d-36-model-independent-responsibilities-combined-completion-and-impact-based-checks),
  [D-48](../decisions.md#d-48-agents-carry-work-to-the-end-the-owner-tries-the-app)).
- **Acceptance criteria:** Every row of the edge-case matrix above is verified
  in the real native app on both Codex and Claude Code (scripted peers for
  automated checks; owner daily-use acceptance on installed providers before
  declaring the phase closed), with design parity pairs attached for visible
  surfaces.
- **Impact-based check selection (proposed; not a grant for full native or live
  runs):**
  - Docs/plan changes: `pnpm docs:check` and `git diff --check`.
  - Engine/adapter work: `pnpm check --quick`, `pnpm check:rust-boundaries`,
    `pnpm contracts:check`, and focused `pnpm test:engine --suite <target>`.
  - Frontend/UI work: `pnpm check --quick`, `pnpm check:ui`, `pnpm test:app`,
    `pnpm --dir apps/desktop test`, affected fixture/app parity captures, and
    only the affected native case(s) after notifying the owner ([D-48](../decisions.md#d-48-agents-carry-work-to-the-end-the-owner-tries-the-app)).
  - Performance verification: release measurement run ([GEN-62](https://linear.app/gencberke/issue/GEN-62))
    only when explicitly authorized.

## Known decisions and open choices

- **Confirmed by owner on 2026-11-24:**
  - Keep the Rust engine ([D-1](../decisions.md#d-1-the-engine-is-written-in-rust)).
  - Consolidate chat flow, runtime lifecycle, Hot/Cold history, and the right
    side panel before starting M2.
  - Right panel scope for this phase: `Changes`, `Files` (tree + viewer), and
    `Background tasks` (+ Session Inspector popover). `Terminal` and `iOS
    Simulator` remain non-goals; `Browser`, `Side chat`, and `Computer Use` stay
    later with an open-source research gate.
  - Clicking a file path in chat opens it in the right panel `Files` tab at the
    referenced line, with a one-click action to open in the external editor.
  - Simplify the frontend history/residency layer around the Hot/Cold model.
  - Target Codex Desktop's visual calmness and readability for the chat timeline
    (human-readable tool actions, truthful reasoning, left-aligned Turn line
    with model/token info, clean tables, inline media, `Edited N files` card).
- **Still to settle during Step 1 specs:**
  - Exact warm LRU pool cap (2 vs 3) and idle TTL (5 vs 10 minutes), informed by
    observed CLI RAM on M2 Air.
  - Whether pressing Stop during an active Turn leaves already-spawned
    background servers running by default (stopping only the Turn) while
    offering one-click Stop in `Background tasks`.
  - Whether the Session Inspector popover lands inside Step 5 or as an optional
    follow-up right after `Files` + `Background tasks`.

## Implementation review

- **State:** `not applicable` — draft phase plan with no implementation changes
  yet.
- **Last review:** none.
- **Open findings:** not assessed.

## Next step

1. File the parent Linear issue and workstream sub-issues once Linear access is
   available (tracked under `Waiting to move into Linear` in
   [status.md](../status.md#waiting-to-move-into-linear)).
2. With the owner's go-ahead, start Step 1: draft the runtime-lifecycle and
   background-tasks spec (revising D-31) and run the bounded open-source library
   evaluation for the `Files` tree/viewer.
