> Historical record, archived 2026-11-13. Original location: `docs/specs/first-codex-turn.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](../README.md), [current status](../../status.md), [open work](../../backlog.md).

# First Codex Turn

Status: implemented (coordination accepted R1–R4 and the concurrent-discovery follow-up on 2026-11-12; evidence and platform/manual-capture limits in `../first-codex-brief.md`).

The original in-memory lifetime/relaunch expectations below are historical. D-24/D-25 and `durable-history.md` supersede that boundary; current A6/C6 restore truthful interrupted history while retaining the original runtime-cleanup guarantees.

`session-continuation.md` now owns the agreed subsequent-message behavior:
durable native conversations, fresh-runtime resume with explicit policy checks,
application-owned crash cleanup, untested-version acknowledgement (D-28), and
non-blocking unsupported activity/output truncation (D-29). Those rules supersede
the original first-message limit and exact-version refusal below. Session-scoped
approval choices say "Allow for this Turn", since the observed file grant did not
survive fresh-runtime resume. Blocking unsupported requests still fail explicitly.
The 1b brief records implementation/acceptance status.

Source: D-21 to D-23; the accepted walking-skeleton lifecycle; inventory O3, O6,
O7 (live approvals only), O8 (one Codex runtime mode), P1, P3/P4 (bounded setup),
P7 and X19. Protocol and T3 Code evidence is recorded in
`../reference/codex-first-provider-findings.md`. Implementation ownership and
delivery instructions are in `../first-codex-brief.md`.

## Purpose

Run one real coding Turn in the native app: choose a workspace and an available
Codex model, submit a message, observe streamed work and file operations, answer
provider approvals, and reach a truthful terminal result. Preserve the skeleton's
process, identity, reconnect and cleanup guarantees while introducing a real
provider and live approval Requests.

## Scope

- One Session and its first Turn per app lifetime remain sufficient. State stays
  in memory until step 5. A renderer reload preserves the live Session; a full
  app restart does not restore it. **Files already changed on disk remain changed**
  after Stop, failure or app quit; there is no rollback in this slice.
- Use the owner's installed Codex CLI and existing sign-in. Detect missing CLI,
  unsupported protocol or missing sign-in and show an actionable setup error.
  Do not install/update the CLI, open a login flow or copy credentials into
  Sphyrna. Passive install/sign-in checks must not create a provider conversation
  or launch its hooks/MCP work (P4). Recheck availability when the user retries setup.
- Before submission, show the resolved workspace, Codex selection and fixed
  runtime mode. A minimal folder selection and provider model/effort selection
  are in scope; project CRUD and a general settings system are not. Use the live
  model catalog and supported options, never fixture names or a wire value of
  `default`. Record the effective model selection on the Turn.
- Workspaces may be ordinary folders without Git. Provider file-change Items
  describe provider work; they are not checkpoint-derived Turn diffs. Checkpoint,
  revert and the full changes panel remain later work.
- Reuse the session, tool-call, approval and receipt composites. Show assistant
  messages, command/tool activity, available output and provider-reported file
  changes with stable Items. Normal tool failure does not itself fail the Turn
  if the provider continues and recovers.
- A Turn can settle without a final result for an individual work Item. Retain
  its output and show the operation outcome as unconfirmed; stop its active-work
  indicator and do not infer operation success from the Turn outcome.
- Handle live command, file-change and requested-permission approvals, including
  a network-access reason when the command approval carries one. Structured
  questions, plan mode, async questions, app/MCP integrations and subagents are
  outside this package. Unsupported blocking requests must produce an explicit
  capability error and bounded cleanup, never silent approval or an endless wait.
- No second message, queue/steer, runtime resume, persistence, provider switching,
  general permissions picker, provider updates or broad U2 redesign.

## Runtime mode

D-23 fixes Codex `workspace-write` with `on-request`; approvals are directed to
the user. Set this for the launched work rather than inheriting a possibly broader
user default. Do not edit the user's global configuration or replace managed
policy. If the requested mode cannot be enforced, show the conflict and do not
silently broaden access or run in another mode.

Normal allowed workspace writes run without an additional Sphyrna approval.
Codex enforces its own protected paths and writable-root rules; this is not a
promise that every path beneath the workspace is writable. Keep command-network
access at the provider's restricted default; network escalation uses its native
approval path. This is distinct from Codex's connection to its model service.
Prompts and paths in messages are not permission grants.

On an approval, display the actual command/path or network target, reason and
requested scope. Preserve native decisions and parameter payloads, including the
scope of an offered session grant or rule amendment. Show their consequences in
the option labels/details. Never promote a one-time answer into a broader grant,
invent an allow rule or automatically select the first affirmative option.
Provider-supplied option ids/order survive normalization; where the wire supplies
a decision variant rather than an option id, the adapter retains an exact mapping
from the displayed option reference to its valid native response. Labels are not
protocol values. A permission grant cannot exceed the requested permission set.

## Entities

| Entity | Identity and meaning |
| --- | --- |
| Session | App-owned identity, selected workspace and Codex selection; survives renderer reload in this engine lifetime. |
| Turn | App-owned identity and effective model/runtime mode; active through work or approval waiting, then completed, interrupted or failed. |
| Item | App-owned identity and stable order; user/assistant content, tool/command activity, file change, approval and outcome notices. Provider item ids are correlation references. |
| Request | App-owned live approval linked to Session, Turn and relevant Item; pending, resolved, cancelled or expired. Stores the native response reference and offered choices. |
| Provider runtime | An owned Codex app-server process and work it launches; native conversation/turn/request ids are references, not Sphyrna identities. |
| Snapshot, event sequence, command receipt | The skeleton's in-memory reconnect and duplicate-delivery protection, extended to Items and Requests. |

Pending approval is observable engine state. It makes the UI show attention and
the approval card while keeping Stop available; it does not settle the Turn.
The composer remains visible with the first-message limitation stated honestly.

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Setup incomplete | Select workspace / refresh availability | Validate the selection and surface install/auth/policy/compatibility errors without starting model work. |
| Ready, no Session | Submit first message | Accept once, allocate app ids, launch the owned runtime, apply the selected workspace/model and fixed mode, then start one native Turn. |
| Active Turn | Provider Item/text/output update | Update the corresponding stable Item; preserve order and reconcile final content without duplicating streamed deltas. |
| Active Turn | Supported approval request | Create one pending Request; show its target, reason and choices; the gated operation must not run before a permitting native response. |
| Pending Request | User chooses a valid option | Accept a response command once, disable competing answers and send the mapped response to the matching live runtime. A command receipt is not proof of provider execution. |
| Response submitted | Provider resolves its response path | Resolve the Request and retain the chosen response in a receipt. Tool/Item outcome still determines whether the operation actually ran or succeeded. |
| Pending Request | User declines | Send the native denial; do not perform the denied operation. The provider may continue its Turn. Denial is not automatically a failed Turn. |
| Pending Request | User chooses a native cancel option | Send that option with its native semantics; keep the Turn active until terminal evidence. |
| Active Turn, including approval waiting | Stop | Stop accepting Request answers, show Stopping and request native interruption. Pending approvals become cancelled/unanswerable; do not send a granting response as cleanup. |
| Active/Stopping Turn | Provider terminal evidence | Flush accepted updates, settle once with the reported outcome and retire remaining live response paths. Completion racing Stop remains completion. |
| Pending Request without a submitted answer | Provider clears its response path / runtime is lost | Make it unanswerable; show an expired receipt ("No longer answerable"), or cancelled when caused by explicit cancellation. Do not claim the user approved it. |
| Any response path | Duplicate response / wrong Request / answer after closure | Return the existing receipt for the same command; reject a new invalid or competing response without another native write. |
| Active Turn | Protocol/process/launch failure | Fail usefully, retain accepted text and reported work, expire live Requests, and clean up the owned runtime. Do not imply disk changes were reverted. |
| Any live engine state | Renderer reload | Restore the same Session/Turn/Items/Requests and response-in-flight state, then consume ordered updates. Do not relaunch the provider or resend an answer. |
| Any state | Explicit app quit | Reject new commands, stop and reap owned processes, then exit. Relaunch has empty app history; disk changes remain. |

If a response may have been written but its resolution cannot be confirmed, make
that uncertainty visible and retire the dead response path. Do not retry it on a
new runtime or report execution success from the local click alone. Late native
events cannot reopen a settled Turn or make a closed Request answerable.

## Commands, events and invariants

Commands cover setup selection/refresh, first-message submission, answering a
Request, Stop and the existing snapshot/subscription boundary. State-changing
commands carry command ids and app-owned target ids. Adapter events normalize
native messages into provider-neutral engine vocabulary. Screens map generated
contracts into view types; composites receive no provider protocol objects.

1. Duplicate first submission produces one Session/Turn/runtime, and one Request
   response can be forwarded at most once. Several pending Requests remain
   separately correlated; answering one must not resolve or grant another.
2. A terminal event, not start/interrupt/approval acknowledgement or an idle status,
   settles the Turn. Accepted final text and Items survive racing controls.
3. Pending approvals are never treated as consent. No additional Sphyrna gate is
   inserted for ordinary allowed writes, and no implicit escalation is inserted
   to avoid a provider approval.
4. Reload preserves identity, order and answerability without missing/duplicate
   Items or stale buttons. The engine is the authority for pending/submitted state.
5. A missing live response path cannot be answered. A stale answer cannot execute
   an operation after Stop, terminal settlement or process loss.
6. Pipe writes, handshake/control waits and shutdown are bounded. Model reasoning,
   command execution or a human's pending approval must not inherit the fake
   provider's 30-second output-idle failure rule. Observe process loss separately;
   Stop remains usable during legitimate silence and while waiting on approval.
7. Explicit quit and terminal/error cleanup leave no owned provider or launched
   work behind and never terminate unrelated user Codex processes. Verify process
   ownership rather than killing by executable name.
8. Declining or stopping does not roll back already-performed allowed edits. UI
   claims about changed files and test assertions distinguish proposed from
   completed work and inspect actual disk effects where required.

## Acceptance

All native scenarios operate the real Tauri UI, generated contracts, engine and
production Codex adapter. Deterministic scenarios replace only the external
Codex executable with a scripted native-protocol child. They do not substitute
the generic fake adapter for the Codex adapter, mock IPC or inject engine state.
Reuse the skeleton's runner, cleanup and artifact conventions (`../testing.md`).

| Id | Deterministic native scenario | Required observations |
| --- | --- | --- |
| C1 | Setup, first message and ordinary allowed write | Missing CLI/auth/unsupported protocol is actionable; valid setup starts once. Partial text/work is visible, normal write has no approval card, final text and file contents are correct. |
| C2 | Approval waits, renderer reload, then allow | No gated disk effect before response. Same pending Request and runtime survive reload; a visible choice unblocks the intended operation once and leaves a truthful receipt/result. |
| C3 | Deny approval | Correct denial reaches the external peer; forbidden effect remains absent, Request closes, provider can report its remaining outcome without a fabricated success. |
| C4 | Stop while approval is pending | Stop remains usable; Stopping is visible, answer controls become inactive, no grant is sent, terminal outcome and text/work are retained. |
| C5 | Runtime/protocol failure with pending work | Useful visible error, no active/answerable orphan Request, retained output and reaped processes. |
| C6 | Explicit quit during running work, then relaunch | Owned runtime and its work are gone; empty app history on relaunch, prior file effects remain accurately understood. |

Headless checks add only the ordering/correlation that ordinary UI cannot force:
competing/duplicate answers, numeric/string RPC ids and multiple pending Requests,
resolution racing Stop/terminal, and final output after closed input. Keep shared
lifecycle conformance for the existing fake and the Codex adapter; reuse scenarios
where possible and retain the skeleton regressions. No coverage quota or broad
component-unit suite is required.

Real-provider acceptance is a separate explicit, bounded command, required to
close this slice. Use the installed Codex and existing account in disposable
workspaces; do not run it automatically on every `pnpm check`.

| Id | Real Codex through the native app | Required observations |
| --- | --- | --- |
| L1 | Read a fixture and create/update a named ordinary workspace file | Real selected model/runtime, streamed work, correct content on disk, no extra approval for the ordinary write, truthful Completed state. |
| L2 | A genuine provider approval, allow | Visible native approval, gated effect absent before response and present after permission, correlated Request receipt and operation outcome. |
| L3 | A genuine provider approval, deny | Visible denial reaches Codex; the denied effect stays absent and Request closes without a hang or silent privilege expansion. |
| L4 | Stop during active provider work | Native interrupt and terminal behavior observed, accepted text/work retained, owned process cleanup verified. |

For L2/L3 choose a harmless test operation demonstrably outside ordinary granted
access or in a provider-protected path. A sibling directory under a generally
writable temporary root is not evidence that approval was required. Record the
effective sandbox and target; do not force approval by changing the user's global
settings. Prompt instructions alone do not prove permission enforcement. No exact
model prose assertion is needed: assert visible lifecycle and real side effects.

Missing authentication, quota/network failure, unavailable native automation or
failure to elicit a real approval leaves the affected L scenario unverified and
the slice open. Report the blocker; never replace that evidence with a scripted
result. Bound calls and retries, retain version/model/build identity, and separate
live results from deterministic results. Inspect approval/receipt/tool states in
native light/dark and full/reduced motion, including keyboard focus.

## Differences and open questions

This is the approved first-turn subset, not the full O7/O8/P7 implementation.
Provider-native session references are retained for correlation, but durable
resume and Requests that remain answerable by a later message are not built.
No T3 Code execution-node hierarchy, checkpoint pipeline or replay-transcript
framework is imported. The existing generic fake remains a regression input.

No further owner choice blocks this bounded package. Installed 0.167.0 compatibility,
GUI executable discovery, native response encodings and owned-process cleanup
are verified on macOS arm64; evidence and remaining limits are in
`../first-codex-brief.md`. Other versions/OSes remain unverified. If current Codex
requires a broader product capability or a different permission policy to satisfy
this spec, report the evidence and required decision before expanding scope.
