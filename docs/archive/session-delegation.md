> Historical assignment retired 2026-12-25 from `docs/plans/session-delegation.md`. Original statuses, links and steps confer no authority or acceptance. See [session-delegation](../specs/session-delegation.md). Separate scope remains with [GEN-70](https://linear.app/gencberke/issue/GEN-70), [GEN-302](https://linear.app/gencberke/issue/GEN-302).

# Delegated tasks and messages between Sessions

Status: active. The original slice order below records the build from its
starting revision. Check the linked issues and [M2 baseline](../status.md)
before resuming. Earlier review results cover only their named revisions.

Build plan for [GEN-69](https://linear.app/gencberke/issue/GEN-69) (an agent
hands work to a child on any provider and the user follows it in the parent's
chat) and [GEN-301](https://linear.app/gencberke/issue/GEN-301) (an agent
messages any Session). The behavior is in the
[spec](../specs/session-delegation.md); this plan holds the code map, slices,
checks, probes and risks. Written on 2026-12-07 from `main` `2ef66500`, after
the agent endpoint ([plan](agent-endpoint.md), GEN-300) reached slice 4.

- **Scope:** `delegate` and `send_message`; the delegated task, its child
  Session and the child entry in the parent's chat; result delivery; the
  parent's Stop reaching children; the built reads and Stop extended to
  children; sender attribution; the store step; scripted and live evidence on
  Codex, Claude Code and Antigravity, with OpenCode as a target.
- **Not in scope:** OpenCode as a caller (GEN-302 slice 7 connects it; this
  plan only adds the new tool names it must allow), agents started outside the
  app, other machines, scheduled tasks, T3 Code's thread list, metadata,
  batch and secret tools.
- **Dependencies:** GEN-300 slices 1 to 4 are on `main`; its slice 5 (live
  evidence) is not and does not block slices 1 to 7 here. GEN-68's child entry
  and its composite are on `main`, pending the owner's review of its design
  (GEN-308). GEN-74's worktrees are built, pending owner review.
- **Owner answers:** the spec's six [questions](../specs/session-delegation.md#open-questions),
  answered on 2026-12-07 and written into the spec. The slices below were
  marked with the question they waited for.
- **Completion owner:** use the active package in Linear. One writer per slice;
  slices 2 and 3 both touch `agent_calls.rs` and the endpoint's tool list, so
  they land one after the other.

## Acceptance

GEN-69's Done when, mapped to evidence:

- Child ownership, status, cancellation, questions and result delivery agreed:
  the spec, once its questions are answered.
- The child shows in the parent's chat with the provider subagents
  presentation and its approval is answered there: slice 7 and the native
  case in slice 11.
- D-71's measures: brief only and result only (slice 3's prompt check and
  slice 4's delivery text check); several children at once (slice 4's
  batching and live L3); no result lost or delivered twice across a restart
  (slice 4's recovery tests and live L5); Stop reaches the children (slice 5
  and live L4).
- Real cross-provider flows, cancellation, restart and duplicate handling:
  slice 11's live cases.
- Real-app flow and design parity, limits explicit: slices 7 and 10 with the
  parity workflow; the spec's provider table.

GEN-301's Done when: the agreed spec; two agents messaging one Session at once
with both arriving once in one order (slice 2's race test and live L6);
accepted messages surviving a restart (slice 2); the receiving Session showing
who sent each message (slice 10, which needs design).

## Code map

The tree at `2ef66500`, read for this plan. Paths are relative to the
repository root.

### What exists and is reused

| Piece | Where |
| --- | --- |
| Endpoint tool names, descriptions, input schemas and parsing | `crates/bytebite-code-agent-endpoint/src/mcp_protocol.rs`: `tools()`, `tool_call()` |
| Tool names that adapters approve by name (Antigravity, Claude Code in Plan) | `crates/bytebite-code-provider/src/agent_endpoint.rs`: `AGENT_TOOLS`, `is_agent_tool` |
| Call and reply types, error codes, bounds | `crates/bytebite-code-contracts/src/agent_calls.rs`: `AgentCall`, `AgentReply`, `AgentErrorCode`, `AGENT_RESULT_BYTES`, `AGENT_TEXT_CHARACTERS` |
| The answer entry, caller check, fences and ceilings | `crates/bytebite-code-engine/src/agent_calls.rs`: `Engine::agent_call`, `locked`, `check_caller`, `working_turn`, `caller_level`, `permission_level`, `wider`, `stop_session`, `agent_wait`, `waited_turn`, `concerns`, `read_session`, `final_reply` |
| `start_session`'s admission, settings resolution, receipt replay and commit | `crates/bytebite-code-engine/src/agent_session_start.rs`: `agent_start_session`, `plan`, `effort`, `replay`, `commit_start`, `digest`, `refusal` |
| Receipts and the store's schema steps | `crates/bytebite-code-engine/src/history_store.rs`: `CURRENT_SCHEMA` (15), `migrate_agent_requests`, `AgentRequestRecord`, `agent_request` |
| Writing changes with a receipt in one transaction | `crates/bytebite-code-engine/src/lib.rs`: `Engine::transition`, `transition_recording`, `dispatch_locked`, `execute` |
| The user's Stop | `crates/bytebite-code-engine/src/lib.rs`: `Command::Interrupt` in `dispatch_locked` (Stopping, `close_requests`, `bytebite_code_queue::hold_waiting`, `Effect::Interrupt`) |
| Recovery at startup | `crates/bytebite-code-engine/src/lib.rs`: `recovery`; restart offers in `crates/bytebite-code-engine/src/restart_continuation.rs` (`armed`, `start_restart_continuations`) |
| Shutdown | `crates/bytebite-code-engine/src/lib.rs`: `Engine::shutdown_within` |
| Follow-up Turns from a Send | `crates/bytebite-code-engine/src/continuation.rs`: `send_message`, `send_follow_up` |
| Steering | `crates/bytebite-code-engine/src/steering.rs`: `Engine::steer`, `SteerInput`, `SteerTarget`; capability `ProviderCapabilities::steering` in `crates/bytebite-code-contracts/src/lib.rs`, set only in `crates/bytebite-code-codex/src/lib.rs` |
| Queue commands and queued starts | `crates/bytebite-code-engine/src/queue.rs`: `decide_queue_command`, `schedule_queue`, `start_queued_prepared`, `hold_queue_head` |
| Outcome delivered as a queued entry (the model for result delivery) | `crates/bytebite-code-engine/src/provider_continuation.rs`: `notice`, `enqueue`, `queued_prompt`, `hold_reason` |
| New Turns | `crates/bytebite-code-engine/src/turn_start.rs`: `NewTurn` (with `opening_notice`), `StartedTurn` |
| Provider children | `crates/bytebite-code-engine/src/subagents.rs`: `ingest_subagent`, `apply_subagent`, `settle_children`, `lose_subagents`, `Engine::subagent_working`; reads `read_session_subagents`, `read_subagent_activity` in `crates/bytebite-code-engine/src/history_live.rs` |
| Archive blockers | `crates/bytebite-code-engine/src/session_archive.rs`: `archive_blocker` |
| Contracts | `crates/bytebite-code-contracts/src/lib.rs`: `Subagent`, `SubagentState`, `Item` (`subagent`, `child_item_id`), `ApprovalRequest` (`child_item_id`, `child_title`), `QueuedMessage` (`background_task_id`), `SessionSummary` (`created_by_session_id`), `TurnOrigin` |
| Worktrees | `crates/bytebite-code-engine/src/session_worktrees.rs`; `WorkspaceChoice::NewWorktree { base }` in `crates/bytebite-code-contracts/src/worktrees.rs` |
| Host | `apps/desktop/src-tauri/src/agent_endpoint.rs` (unchanged by this plan) |
| Child line and panel | `apps/desktop/src/screens/subagent-lines.tsx` (`useChildLine` takes the Session's mark), `screens/subagents-pane.tsx`, `screens/use-session-subagents.ts`; composite `components/session-timeline/child-work-{row,panel,view,samples,wording}.ts(x)` with `delegatedReview` and `onOpenSession` |
| Request cards | `apps/desktop/src/screens/request-mapping.ts`, `components/session-requests/` |
| Sidebar rows | `apps/desktop/src/screens/session-list-mapping.ts` (`childCount: 0`), `components/session-list/session-row.tsx` (nesting level, `ChildSessionsToggle`) |
| User messages and the queue tray | `components/session-timeline/user-message.tsx`, `components/composer/work-control-dock.tsx` |
| Notifications | `apps/desktop/src/app/session-notifications.ts` decides; `apps/desktop/src-tauri/src/notifications.rs` delivers |
| Tests to extend | `crates/bytebite-code-engine/src/agent_calls_tests.rs` (scripted peers held working with `hold:` prompts, a test endpoint, restart fixtures), `crates/bytebite-code-engine/src/subagents_tests.rs`, `crates/bytebite-code-engine/src/session_archive_tests.rs`, `crates/bytebite-code-agent-endpoint` endpoint tests, each adapter's `agent_endpoint` suite |

### What the build adds

| Path | Adds |
| --- | --- |
| `bytebite-code-contracts/src/agent_calls.rs` | `DelegateCall`, `SendMessageCall`, `AgentDelegate`, `AgentSend`, a `task` block (`AgentTask`) and `delegated_by` on `AgentSessionRead` and `AgentWait`, `sender_session_id` on `AgentMessage`; codes `SessionArchived`, `NotSteerable`, `LimitReached` (the last after question 2). |
| `bytebite-code-contracts/src/lib.rs` | `SubagentOrigin`, and on `Subagent`: `origin`, `task_id`, `child_session_id`, `provider_instance`, `provider`; `sender_session_id` on `Item` and `QueuedMessage`; `delegated_task_ids` on `QueuedMessage`; `delegated_by` on `SessionSummary`. Generated into TypeScript; the UI ignores them until slice 7. |
| `bytebite-code-engine/src/history_store.rs` | Schema 16: table `delegated_tasks` with indexes by parent and child Session; receipts' digest gains the tool name. |
| new `bytebite-code-engine/src/delegated_tasks.rs` | The task record, settlement, delivery state, acknowledgement and disposal, the open-wait registry, recovery. Concept-named, beside `subagents.rs`. |
| new `bytebite-code-engine/src/agent_delegate.rs` | `delegate`'s admission and commit, sharing `agent_session_start::plan` and its commit path. |
| new `bytebite-code-engine/src/agent_task_wait.rs` | `task_wait`: the wait in the caller's Turn, its reads and wake-ups, the Requests each parent's agent was told of (`ReportedRequests`, also marked by `queue.rs` when a notice starts a Turn); its tests in `agent_task_wait_tests.rs`. |
| new `bytebite-code-engine/src/agent_messages.rs` | `send_message`: ceiling, mode choice, ordering, receipts, steer status. |
| `bytebite-code-engine/src/agent_calls.rs` | Dispatch of the two calls; `read_session`, `wait`, `stop_session` and `capabilities` additions. |
| `bytebite-code-engine/src/lib.rs` | `Command::Interrupt` reaches delegated descendants; `recovery` runs task recovery before admission. |
| `bytebite-code-agent-endpoint/src/mcp_protocol.rs`, `bytebite-code-provider/src/agent_endpoint.rs` | The two tools' definitions and parsing; their names in `AGENT_TOOLS`. |
| UI screens | Child mark from the child's provider, the panel reading the child Session's history, Open Session, the child's Requests in the parent's dock, sender attribution (after design), sidebar nesting (after question 3 and design). |

No new crate and no new dependency edge: the work sits inside the engine, its
contracts and the endpoint's protocol module, which already depend as
required (`pnpm check:rust-boundaries` unchanged).

## Slices

Each slice ends with its checks passing and a commit, checks selected by
[impact](../testing.md#select-checks-by-change-impact): focused engine suites
through `pnpm test:engine`, one test process at a time, and
`pnpm check --quick` before each commit. A regression test must fail without
its change. Nothing up to slice 10 opens a window. Live cases use only Claude
Haiku 5.5 at medium, GPT-6 Luna at medium (D-63), Gemini 4 Hydrogen at medium
(D-73) and, for OpenCode as a target, `opencode/deepseek-v4.1-flash-free` at
`low` (the owner's answer in the [OpenCode plan](opencode-adapter.md#owner-answers-and-decisions)).

**Start now, no owner answer needed:** probes P1 to P4, slices 1, 2, 3, 4,
5 and 7's engine part. **Wait for an answer:** slice 6 (question 1), slice 8
(probe P1), slice 9 (questions 2, 4, 5 and 6, one small part each), slice 10
(question 3 and design). Slice 11 needs slices 1 to 7.

1. **Store and contracts.** Schema 16 as the spec's
   [store section](../specs/session-delegation.md#state-the-store-holds)
   lists; the contract fields above; generated TypeScript. No behavior.
   Checks: a `history_store` migration test from a schema 15 store with
   Sessions, receipts and subagent Items that keeps every one and adds the
   table, failing without the step; an older-reader test that a schema 16
   store is refused as each step does; `pnpm contracts:check`; desktop
   typecheck.
2. **`send_message` (GEN-301).** Mode choice (`auto`, `queue`, `steer`),
   archived and unknown targets, the caller's Turn fence for another Session,
   the ceiling on level and interaction mode, a started Turn through the
   Send's admission with `not_admitted` reasons, a held queue left held,
   receipts with replay and conflict, steer status within the call, and the
   sender recorded on the Item or queued entry. The endpoint gains the tool
   and `AGENT_TOOLS` its name. Checks in `agent_calls_tests`: each mode on an
   idle, a working and a held target; a Codex-like steerable peer and a
   non-steering peer (`not_steerable`); two concurrent sends from two callers
   committing in one order with both once in history (held peers, a barrier),
   failing when the commit leaves the lock; receipts replayed after an engine
   restart; a Plan caller refused against a Default target. Endpoint test:
   the tool listed and parsed. The scripted Antigravity and Claude Code (Plan)
   peers call it with no Request, failing when the name is missing from
   `AGENT_TOOLS`.
3. **`delegate`, commit only.** Settings through `agent_session_start::plan`;
   brief with the role line; `shared` workspace; task, child Session, first
   Turn, child entry and receipt in one transaction; `delegated_by` and
   `created_by_session_id`; the entry at the call's position. Checks: the
   child's provider receives exactly the brief (scripted peer records its
   prompt), failing when a role or any parent text is added wrongly; settings
   inherited, stepped down, refused as `start_session`'s tests do; a caller
   settling during the version check commits nothing; a `request_id` replayed
   across restart creates one task; two `delegate` calls in one Turn give two
   entries in call order.
4. **Settlement and result delivery.** Task states from the child's Turns and
   owed work; settlement and the delivery entry in one commit; batching into a
   queued entry not yet started; the delivery prompt within 16,000 bytes and
   the opening notice; the parent's Stop and deletion disposing; a held queue
   holding; recovery at startup settling and queuing before admission; the
   Quit path (settled interrupted at relaunch, queued held). Acknowledgement
   by a read lands in slice 6. Checks in a new `delegated_tasks_tests`: one
   delivery per task across a restart at every step (after settle, after
   queue, after start), failing when the entry is not recorded with the task;
   three children settling while the parent works ride in one entry; a child
   whose own child still runs stays running; a parent Stop disposes a queued
   delivery; Quit then relaunch queues one held delivery; a failed child's
   error leads its delivery text.
5. **Stop reaches children.** `Command::Interrupt` on a parent walks its
   running tasks and their descendants: each active Turn Stopping, each queue
   held, each task cancelled with no delivery; `stop_session` on one's own
   child does the same for that task; the user's Stop in a child settles it
   interrupted and delivers. Checks: a three-level tree stopped from the root
   leaves no active Turn and no delivery, failing without the walk; a
   settled sibling keeps its result; the walk runs in the Stop's own hold of
   the lock, as `stop_session`'s fence does.
6. **Task tools, acknowledgement and steered delivery** (question 1,
   answered: the task tools apart from the Session tools). State: the task
   tools and acknowledgement are built (`87b1360e`), and `task_answer`, the
   owner's later yes to answering a child's question, with `task_status`
   listing the child's Requests (approvals may be denied, and allowed once
   at full access outside Plan by the owner's answer of 2026-12-08 to the
   spec's question 7), and the parent's agent told by one queued message
   from the child when it asks (owner, 2026-12-08), and `task_wait`, a
   blocking task tool that hands a child's result or question to the
   parent's working Turn on every provider (owner, 2026-12-08: a result
   waiting for the Turn to end is never acceptable); the steered delivery
   and probe P3, now over eleven tools, are not. Before the answer it
   read: if answered as recommended: `read_session` and `wait` gain `task`, `delegated_by` and
   `sender_session_id`; returning a settled result to its owner acknowledges
   it and leaves its queued entry; the open-wait registry (a count per target
   Turn, held by `agent_wait` and dropped with its future) lets a Codex parent
   take a steered delivery when no wait is open. If the owner keeps T3 Code's
   tools instead, this slice adds `task_status` and `task_cancel` (and
   `answer_question` if chosen) with the same records. Checks: a read
   acknowledging before the entry starts removes the entry, failing without
   it; a wait open on the child keeps the delivery queued, not steered; a
   steerable scripted parent gets the steer, a rejected steer falls back to
   the queue; the tool-definition cost re-measured (probe P3) and the spec's
   cap replaced.
7. **The child in the parent's chat.** Engine: the child entry mirrors its
   task's state and result, carries the child's provider, and reports live
   progress from the child Session; a child's or descendant's pending Request
   is surfaced to the parent (the parent counts as waiting; answering from
   either view answers the one Request); a child running after its parent's
   Turn lights the popover without pinning the parent's runtime. UI: the
   line's mark from the child's provider, the panel reading the child
   Session's history page by page, Open Session, the Request card in the
   parent's dock naming the child. The composite's delegated samples are the
   contract; any change to them goes through the parity workflow. Checks:
   engine tests for the mirrored states and the parent's waiting count; app
   tests on the scripted connection for the line, the panel's reads and
   Open Session; `pnpm check:ui`; a fixture comparison against
   `session-timeline/child-work` (`delegatedReview`).
   State: built (`e1e63fee`, `849721ab`, then the UI commits up to
   `0a15f65b`), with the sidebar part of question 3; compared on scripted
   captures against the fixtures, not native, waiting for the owner.
8. **`isolation: worktree`** (after probe P1). A new linked worktree from the
   parent checkout's commit; refusals without Git or without the commit.
   Checks in `bytebite-code-engine::session_worktrees`: the child works in its own
   worktree at the parent's commit, uncommitted edits absent; refusals commit
   nothing.
9. **Answered rules, one part each.** State: question 2 (`3e5df74d`, depth 1
   and eight running per tree), question 4's engine part (`87bea41d`) and
   its dialog A, the owner's choice (engine `a7a96c05`, UI `e64b4543`,
   app test `cfc763b5`), question 5 (`bdf81a82`, widened by `d8c47cad` and
   `339894cf`) and question 6 (the
   built recovery, held by `6d9a46cc`; the armed-continuation exception is
   not built) are on `main`. Question 3 needs no slice-9 part; slice 7
   keeps a child off the sidebar while its parent is active.
   Planned: question 2: depth and count limits
   with `limit_reached` and `capabilities`, tests at the boundary. Question 4:
   archive of a parent with a running child (`archive_blocker` and
   `session_archive_tests`). Question 5: notification rules for a child
   (`session-notifications.ts` tests). Question 6: a crash-interrupted child
   settled at recovery or held for an armed continuation
   (`restart_continuation` tests).
10. **Presentation that needs design** (after design, and question 3 for the
    sidebar). Sender attribution on a user message, a steered message and a
    queued entry; the child Session's own view naming its parent with a way
    back; delegated children nested under their parent in the sidebar with
    the count. Each surface goes through the UI composite and parity
    workflows and independent design review.
11. **Live and native evidence**, run one at a time and named first, through
    the real app (the headless engine driver that the
    [agent endpoint plan](agent-endpoint.md) names for its slice 5 is not in
    the tree yet):
    - L1: a Codex parent (GPT-6 Luna) delegates to a Claude Code child (Haiku
      5.5) and ends its Turn; the result arrives once as a delivery Turn.
    - L2: a Claude Code parent in Manual delegates to an Antigravity child
      (Gemini 4 Hydrogen) whose command needs approval; the user approves in
      the parent's chat.
    - L3: an Antigravity parent delegates to Codex and Claude Code children
      at once; both results in one delivery or two, each once.
    - L4: the parent's Stop while two children run; no active Turn remains,
      no delivery.
    - L5: Quit while a child runs, relaunch; one held delivery, Resume
      delivers it once.
    - L6: two agents `send_message` to one Session at once; both once, one
      order; the target shows both senders.
    - L7: a Codex parent delegates to an OpenCode child
      (`opencode/deepseek-v4.1-flash-free` at `low`).
    Record from engine state: tasks, deliveries, history. Native cases open
    windows over the owner's work: run only the cases of these flows, a few
    at most, and say so first (D-48).
12. **Docs.** The spec's answers written in and its status set; the glossary's
    proposed terms settled; architecture's crate and module maps; the provider
    specs' Interface sections listing the new tools.

## Design surfaces

Produced later as one or two variants for the owner; named here, not
designed:

- **Sender of a message:** `session-timeline/user-message` (a message an
  agent sent, naming the sending Session, with a way to it), the steered
  message (`steer-message.tsx`) and a queued entry in
  `composer/work-control-dock`.
- **Child Session's parent:** the child Session's own view naming the parent
  and its task, with a way back. No composite exists for it.
- **Sidebar nesting** (question 3): `session-list/session-row` already has a
  nesting level and a child toggle; its picture under today's design (D-75)
  and the count need the design pass.
- **Reused, to confirm in parity:** the delegated child line and panel
  (`child-work`, `delegatedReview`), the line opening a delivery Turn (GEN-308's
  line for a Turn a child's end woke), a result delivery in the queue tray
  (like a background task's end), and the child's Request card naming the
  child.

## Probes before building

- **P1, worktree from a commit.** Read and, with a scripted test, try
  `WorkspaceChoice::NewWorktree { base }` with a commit ID instead of a
  branch. Decides slice 8's shape.
- **P2, Codex steer during an endpoint call.** Live, GPT-6 Luna at medium: a
  parent inside a slow call to the app's tool receives a steer; observe
  whether the steer applies, waits, or ends the call. Decides whether slice
  6's open-wait rule is enough or every open call must block steering.
- **P3, cost of seven tools.** Measure the definitions with the two new tools
  as the five were measured: Claude Code's `/context` (Haiku 5.5, no Turn),
  Codex's input tokens on a fresh thread (GPT-6 Luna), and one Antigravity
  Turn (Gemini 4 Hydrogen). Input to question 1.
- **P4, an agent told to end its Turn.** Live on each provider: a parent that
  delegates and reads `next` ends its Turn rather than polling. If a provider
  polls anyway, `read_session`'s acknowledgement keeps delivery single, but
  the cost and the wording change.

## Risks

- **Two Sessions in one commit.** A task's commit and its settlement touch the
  parent and the child together. One engine lock and one store transaction
  hold them; recovery must run before admission so a half-settled task never
  meets new work.
- **A result twice in one Turn.** A steered delivery and a `wait` returning the
  same result. The open-wait registry prevents the known case; P2 checks the
  rest; an uncertain steer falls back to the queue and can repeat a result
  the model may already hold.
- **Queue interplay.** Deliveries ride the queue, which D-51 holds on Stop,
  failure and restart, and which the user can edit. A user removing a
  delivery entry is a disposal and must be recorded as one.
- **Runaway delegation:** each child is a provider process and plan
  allowance. Answered: one level and eight running tasks per tree.
- **Tool cost.** Four more definitions in every Session's context on every
  provider, nine in all (question 1 answered for separate task tools; P3
  re-measures).
- **Shared checkout.** A `shared` child edits the parent's folder while the
  parent may work (D-30 amended allows it); conflicting edits are the
  agents' to avoid, as in T3 Code. `worktree` isolation is the remedy.
- **Provider drift.** New tool names must stay in `AGENT_TOOLS` for the
  adapters that approve by name; a missing name asks the user, which fails
  safe but breaks "never asks".
- **Restart continuation.** A child's offer, a parent's offer and the queue's
  hold interact (question 6); the tests must cover each order.

## Known decisions

D-50 (T3 Code as the default), D-71 (child on any provider in the same chat,
any Session a target, never wider than the caller), D-72 (one endpoint, waits
within 50 s), D-51 (queues hold on Stop), D-63 and D-73 (live models), D-64
(runtime lifetime), the lead's decisions of 2026-12-07 recorded in the spec
(the app's tools never ask, the origin check, Claude Plan, a caller in Plan has
the narrowest level), and GEN-309's archive rule for provider children.

## Implementation review

- **GEN-368, no blocking findings.** On 2026-12-23, independent reviewer
  Codex `/root/quotaqa` (GPT-6.3 Astra) reviewed the agent receipt and self-send
  changes against `92abbaf3`, with final source tree `e1defb66`. No open
  findings for this change. Follow-up covered the parent alias, definite
  steer refusal and replay after a late steer. Scripted engine tests and the
  endpoint protocol check cover the shared path. Live provider and packaged
  app behavior remain unverified for this revision.

- **State:** slices 1 (`1ab043d3`, store schema 16 and contracts), 2
  (`a45aa4e4`, `send_message`), 3 (`8b983b75`, `delegate` commit only), 4
  (`f1cda528`, settlement and result delivery, `delegate` on the endpoint)
  and 5 (`bab1e03b`, Stop reaches children) are on `main` with their
  checks; `611dc82f` fixed the fourth outside review's `send_message`
  findings. After the owner's answers of 2026-12-07: slice 6's task tools
  and acknowledgement (`87b1360e`) and slice 9's parts for questions 2, 4
  (engine), 5 and 6 (`3e5df74d`, `87bea41d`, `bdf81a82`, `6d9a46cc`). Their
  as-built details are in the spec under each tool, under result delivery,
  limits, and Stop, Quit, restart, archive and delete.
- **Last review:** the fifth outside review (2026-12-07,
  `artifacts/night-shift/gemini-review-5.md`), its delegation findings
  answered: a delivery entry takes the parent's next settings in modes its
  provider offers (`c242bda0`); archiving after the tasks end keeps their
  results owed until the archive commits and any new work ends the
  request, and stopping them and archiving is one commit (`285f2061`);
  delegated tasks are read through the running and owed ones, with the
  running tasks kept in memory (`80f95efd`); a failure stays in a delivery
  whose result is cut, a refused `task_cancel` write is an endpoint error,
  and the scripted Claude peer asks for all nine tools (finding 5).
- **Sixth outside review** (2026-12-08,
  `artifacts/night-shift/gemini-review-6.md`), its delegation, desktop and
  endpoint findings answered: a parent mirrors only its running tasks'
  child Requests, and a child's progress is compared before it is cloned
  (`36c7168c`); a delegated entry's brief is cut to the subagent bound, and
  older oversized entries are cut as history opens (`747bc54f`);
  `task_answer` is held to the caller's ceiling and Plan, a live response
  path, a bounded answer and its own receipt namespace (`3cc8d4f5`,
  `d34939e7`); owed deliveries queue in one commit (`76d6c56b`); the
  restart test waits for the history to be released (`9b4be6d6`); an
  archive that stops its tasks is announced once (`220863a5`); an idle
  parent whose child asks reads waiting and `task_status` counts only
  unanswered asks (`260e7bff`); an idle kept-alive endpoint connection
  yields its slot (`329727fd`); a child's later Turns page on their own
  history budget (`ef1c5143`); the desktop wiring, archive choice and wait
  count (`d1efc0f3`), a gap's stale child reads and a double publish
  (`5902e180`), and a child Turn another agent started notifying
  (`55949a5e`). Refuted: `acknowledge_delivery`'s stale pause and missing
  admission cancel, and an archive wait surviving a failed continuation.
  Left: the endpoint's connection-owner walk and the Claude and
  Antigravity withdrawals belong to the runtime and adapters; a child's
  generated title is not copied to its task (an owner choice).
- **Open findings:** the tool definitions number nine since slice 6; probe
  P3 re-measures their cost. The lead decided on 2026-12-07 that a child
  whose parent is gone, and a Turn the user's own message started in a
  child, notify like any Session (notifications spec).

## Next step

The December 9 [delivery record](../archive/m2-delivery-2026-12-09.md)
supersedes the earlier sequence of probes. Mid-Turn delivery is built.
Check [the remaining scope](../specs/session-delegation.md#what-is-built-and-what-is-missing),
including child worktrees and sender presentation, against
[GEN-70](https://linear.app/gencberke/issue/GEN-70) and
[GEN-301](https://linear.app/gencberke/issue/GEN-301).
The archive dialog's scripted pairs in
`artifacts/night-shift/design/gen-69-archive-wired/` are distinct from
native checks and owner acceptance. For post-release delivery changes
check [GEN-313](https://linear.app/gencberke/issue/GEN-313) on its own source.
