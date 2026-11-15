# Linear tracking transition (completed 2026-11-15)

> Historical record. The transition is complete: all open work was moved to Linear on 2026-11-15 instead of the single-issue pilot proposed below. Current rules are in [tracking](../workflows/tracking.md).

Status: draft. Prepared 2026-11-15 at the owner's request. This is the tracking
transition plan, not another A4 implementation assignment. The preparing session
owns these documentation changes; the existing A4 completion owner retains code,
native-run and acceptance ownership.

## Outcome and activation

The owner can see current work, blockers and pending decisions in one board;
an agent can continue a bounded task from its issue and linked repo documents.
Linear owns operational state only after the corresponding issue is created,
read back successfully and linked from its former repo entry. Until then the
existing repo trackers remain authoritative. No issue IDs or migration success
are claimed by this plan.

Start with one project, Sphyrna, and one pilot issue. Confirm the authenticated
workspace/team before creating it. Do not import the historical evidence log or
all backlog entries. Authentication/setup does not assign implementation work.

## Document ownership

| Existing document | Target responsibility |
| --- | --- |
| [Status](../status.md) | Keep a short startup pointer: Linear project/active issue links, checkout/run constraints and access instructions. Move task progress, priority and blockers to Linear after cutover. |
| [Backlog](../backlog.md) | Move open actionable entries incrementally to Linear, preserving legacy IDs, scope, dependencies and evidence links. Replace migrated rows with stable issue pointers, not copied statuses. Unmigrated entries remain authoritative here. |
| [Journeys](../journeys.md) | Keep journey definitions and dated build-specific behavior/visual/owner evidence. Move current assignments, next actions and owner-review queue to Linear; replace migrated live rows with links. Historical observations remain unchanged. |
| [Roadmap](../roadmap.md) | Keep M1/M2/M3 scope, delivery dependencies and explicit deferrals. Linear tracks scheduling and progress against that scope. |
| [Plans](../plans/README.md) | Keep technical sequencing, contracts, risks and acceptance matrices. Linear owns assigned owner/session, blocker and task status after transfer. Do not copy a whole plan into an issue. |
| [UI checkpoint](../design/ui-implementation-checkpoint.md) | Keep visual comparison and acceptance evidence. Linear points to pending decisions and records their operational disposition; accepted design changes still update the owning repo document. |
| Product, glossary, specs, architecture, design, decisions, testing, workflows, references and archives | Stay in the repo. These define behavior, constraints, rationale and reproducible evidence, not a second task board. |

For each migrated task, preserve the old identifier and replace its live tracking
entry with the verified issue URL in the same change. Update startup/workflow
instructions for that scope before declaring it transferred. Do not remove open
obligations or infer completion from old test results. The current recovery plan
continues to own A4 scope and order throughout the pilot.

## Pilot: delayed revisions on an open history diff

Suggested issue title: **Preserve the latest revision in an open history diff card**.
This is one slice of [A4 completion](architecture-recovery-2026-11-15.md#a4-completion-run--2026-11-14),
not the current-workspace Changes panel and not full A4 closure.

User outcome: when a provider file-change card updates while its earlier diff
read is delayed, the open card shows the latest revision and a late older response
cannot overwrite it. Failed reads are truthful and recovery does not require
reopening the Session.

Before activation, ask the existing A4 completion owner for the slice's actual
state and exact source/build identity. The repo currently records this boundary
as pending assembled evidence; it may already have source fixes. Reuse applicable
current evidence rather than implementing or testing completed work again. If the
slice is already fully closed, retain its evidence and select another genuinely
open A4 boundary with that owner before creating an active issue.

Issue contents:

- Goal and exclusions above; preserve existing display/copy and reader-position
  requirements. No cache-policy redesign, A5 cleanup or Stage B scope.
- One completion owner, concrete session identity and coordinated write paths;
  no new writer is dispatched by this plan.
- Link the A4 plan, [paged-history spec](../specs/paged-history.md), current source
  snapshot and resulting journey evidence. Local ignored artifacts need an
  accessible transfer or reproducible rerun, not an assumed public Git link.
- Acceptance: the same mounted card receives a newer revision while an old read
  is delayed; releasing that read does not restore old content. Cover the
  applicable revision/read failure recovery and adjacent selection/removal races
  from A4, preserving complete current content/copy and reader position.
- Verify through the assembled native app with controlled external-provider
  timing; record exact commands/build, observations and gaps in repo evidence.
  Keep source-fixed, behavior-verified, visual comparison and owner acceptance
  distinct. Apply existing parity rules if appearance changes.
- Close only this issue's criteria; remaining A4 PH/resource obligations stay open.

## Operating protocol

Use the team's existing equivalents of Backlog, Ready, In Progress, Verification,
Owner Review and Done. Keep blockers visible with reason and dependency; do not
invent a parallel status vocabulary if the team already has one.

At task start, read the issue and linked repo constraints, confirm ownership and
record the session/checkout. Keep a short, dated current summary in the issue:
**Now / Next step / Blocker / Owner decision needed**. State explicitly when no
blocker or owner decision is pending. Update it at task start, meaningful stage
changes, blockers, handoffs, completion and whenever the session stops work,
including a pause without a blocker. A stopped session must not look like an
actively running agent. Do not post per-tool updates or artificial daily reports.
A handoff also includes source identity, evidence and remaining work.

Verification requires assembled behavior. Owner Review is reserved for an actual
required owner decision or acceptance. Keep the issue there until that requirement
is resolved. If a technical slice can legitimately close independently, first
link an open acceptance/decision issue that preserves the pending obligation and
appears in the owner-review queue; technical closure must not hide it in repo
evidence alone. Done requires the issue's acceptance criteria. This adds no new
approval gate to routine work. Issue assignment alone grants no new execution or
publication permission.

If Linear is unavailable, report the access gap and preserve a clearly dated
pending handoff in the existing status document. Do not silently assume cached
ownership or start a competing writer. Reconcile that handoff once access returns
and remove the temporary duplicate operational state.

## Exit criteria and next step

Pilot success: the owner can identify current work, blocker and requested decision
within a minute; a fresh agent can identify scope, evidence and next action from
the issue plus repo links without this chat; no task status needs two routine
updates. At activation, use a read-only continuation check under the
[documentation workflow](../workflows/documentation.md#continuation-check).

After one completed pilot, decide whether to migrate the remaining active A4/M1
work and backlog in small batches. Preserve history; do not bulk rewrite docs or
add synchronization automation before the pilot demonstrates a need.

Local setup observed on 2026-11-15: Codex registered the enabled `linear` server
at `https://mcp.linear.app/mcp` and reported successful OAuth login. The current
chat did not expose its tools at setup time. Fresh CLI verification below now
establishes Codex MCP access. This is user-level Codex configuration, not a repo
credential or a verified connection in every agent harness.

Owner-requested playground, 2026-11-15: the native Linear app confirmed workspace
`gencberke`, team `Gencberke` (`GEN`) and an existing `sphyrna` project. Created a
separate [Sphyrna — Tracking Playground](https://linear.app/gencberke/project/sphyrna-tracking-playground-92003b16eb54/issues)
with three explicitly fictional issues, verified in its issue list:

- [GEN-5](https://linear.app/gencberke/issue/GEN-5/mock-preserve-reading-position-while-older-messages-load): Todo, ready-work example.
- [GEN-6](https://linear.app/gencberke/issue/GEN-6/mock-keep-the-newest-diff-visible-work-in-progress): In Progress, fictional progress summary.
- [GEN-7](https://linear.app/gencberke/issue/GEN-7/mock-owner-review-choose-the-retry-message): In Review, fictional pending owner choice.

All are unassigned and marked `[MOCK]`; no agent is dispatched. Existing team
statuses were reused, with the owner-review intent explicit in GEN-7. These are
UI read/write observations, not MCP verification, real A4 evidence or tracking
cutover. The owner can change these examples while exploring Linear.

### MCP read/write verification — 2026-11-15

The owner explicitly approved permanent automatic approval for only `save_issue`.
User-level `~/.codex/config.toml` now includes:

```toml
[mcp_servers.linear.tools.save_issue]
approval_mode = "approve"
```

This tool permission applies to issues accessible to that account, not only the
playground. Other tool permissions are unchanged. An earlier read-only CLI probe
read GEN-5 successfully but its write was rejected because tool approval was
required with approval policy `never`; it made no change.

After the explicit permission change, a fresh `codex exec --ephemeral` session
used the ordinary user configuration, filesystem sandbox `read-only` and approval
policy `never`. It performed `linear.get_issue` → `linear.save_issue` →
`linear.get_issue`, all successful, with no browser or application UI interaction.
It verified workspace `gencberke`, team `Gencberke` and the playground project.
GEN-5's description gained exactly one paragraph:

> MCP verification (2026-11-15): A fresh Codex CLI agent read this mock issue and updated its description through Linear MCP.

The completion owner compared the actual MCP responses: the original description
was preserved exactly, the marker occurred once, and the only changed shared
fields were `description` and server-managed `updatedAt`. Status remained Todo;
title, project and assignee were unchanged. Local diagnostic events and report
are under `/tmp/sphyrna-linear-mcp-check/` and are temporary, not portable evidence.
Verification session: `01a1dc01-6540-7d82-82ba-ae746b97bbae`.

This proves fresh local Codex agents can read and update issues using MCP. It does
not prove hot reload into an already-running chat or another machine. Claude's
separate verification follows below. New sessions must load the configured server; do not
infer connection health from configuration alone.

### Claude Code MCP verification — 2026-11-15

Reused the installed `design` plugin's `plugin:design:linear` HTTP server instead
of adding a duplicate server. `claude mcp login 'plugin:design:linear'` completed
OAuth after the owner requested a fresh authorization attempt. The new agent's
startup catalog reported that server connected.

User-level `~/.claude/settings.json` now allows only these two additional tools,
carrying the requested read/update scope into Claude Code:

- `mcp__plugin_design_linear__get_issue`
- `mcp__plugin_design_linear__save_issue`

Other tool permissions are unchanged; these permissions are account-access scoped,
not restricted to the playground. The plugin must remain installed and enabled.
Authentication and permission settings contain no repo credentials.

The initial fresh agent read GEN-6, appended a Claude MCP verification paragraph
and read back the preserved content. A second fresh `claude -p` session used
`--permission-mode dontAsk`, ordinary saved settings and no `--allowedTools`
override. It sequentially read GEN-6, appended the paragraph below with
`save_issue`, awaited the result and read the issue again:

> Saved-permission verification: This update used the normal Claude Code user settings without command-line tool grants.

The completion owner compared the MCP responses: original description preserved
exactly, marker present once, and title/status/assignee/project unchanged. All
calls passed without permission denials. No UI, browser, comments, production
issues or application code were used by either verification agent. ToolSearch
loaded the MCP tool schemas. The final verification session was
`b42d599b-32a8-4861-81b9-b0f308229b35`; temporary diagnostic events are in
`/tmp/sphyrna-linear-mcp-check/claude-saved-events.jsonl`.

Fresh local Codex and Claude Code agents are now verified for issue read/update.
This does not establish hot reload for existing sessions, Claude Desktop or cloud
agents. The only writes were explicit verification paragraphs on mock issues.

Next: reconcile the real pilot with the A4 owner, create/read back its production
issue and add its real URL before activating the tracking transfer. Playground
verification does not transfer A4 tracking authority.

## Implementation review

- State: not applicable; documentation and connection preparation only.
- Plan review: `/root/linear_plan_review`, strict reviewer, 2026-11-15,
  reviewed plan SHA-256 `516b91f9aa3fdf76e42a8044d9946820729361eb8a9dae76d3b41839984b5c5f`.
  Supported the ownership split and gated cutover; raised two P2 findings:
  stale daily summaries and potentially hidden pending owner acceptance.
  Owner accepted both corrections; incorporated above. No follow-up independent
  review of the revised text or product/native verification is claimed.
