# Task tracking

Linear holds tracked work and acceptance. Read this when you start, pause, hand
off or finish tracked work. Use the [issue policy](linear.md) to choose a package,
sub-issue or checklist. The project is
[sphyrna](https://linear.app/gencberke/project/sphyrna-e25be85fa014) in team
`GEN`, so issues are `GEN-<number>`.

## What lives where

| Linear | Repo |
| --- | --- |
| Tasks, priority, order and dependencies | Product scope, specs, architecture, design rules |
| Who works on what, current state, blockers | Decisions and their reasons |
| What waits for the owner | Test commands and check result files |
| The result when a task closes: what was observed, with its pictures | Technical plans for substantial work |

Never keep the same status in both places. A repo document links to an issue
instead of repeating its state.

## Naming

Refer to work by its issue number and a plain description, for example
"GEN-21, the question card Enter bug". Describe what the user can do, not which
package or stage it belongs to. Do not coin stage, round or package codes for
new work. Older records use such codes; the [old identifier map](../backlog.md#old-identifiers)
translates them. Decision numbers (`D-41`) and capability inventory rows remain
reference identifiers, written next to a plain explanation.

## States

| State | Meaning |
| --- | --- |
| Backlog | Known, not scheduled. Not approved to start. |
| Todo | Next up. Starts when the owner asks for it. When the owner asks for a Backlog or Todo issue, move it straight to In Progress. |
| In Progress | Being worked on now. Has a current summary. |
| In Review | Finished technically; waiting for the owner to accept or decide. Assigned to the owner. |
| Done | Its "Done when" list is met and any required owner acceptance was given. |
| Canceled / Duplicate | Dropped, with the reason in the description. |

**Assigned to the owner means waiting for the owner.** Agent work stays
unassigned and names its session in the current summary.

Labels: `engine`, `ui`, `tooling` for the area; `Bug`, `Feature`, `Improvement`
for the kind; `owner-decision` when an owner choice blocks or closes the work;
`needs-spec` when the spec is still to be written, which the agent does from T3
Code's behavior (D-50) and which does not wait for the owner. When you take an
issue labeled `owner-decision`, check whether D-50 already answers it; if so,
remove the label and say so in the issue. Milestones follow the
[roadmap](../roadmap.md): Foundation cleanup, M1, M2, M3. An issue without a
milestone is unscheduled.

## Reading the board

For a project handoff group existing work by the owner's next action.
Show **Review or decide** first (In Review, owner assigned), then **Being
worked on** (In Progress, current writer), then **Ready to resume** (Todo,
including paused work). Keep Backlog outside this short view. Identify
the outcome, next action and any blocker in one line per issue. For a
branch-only fix name the build needed to try it. Flag conflicting states,
missing owners and stale summaries before treating them as reliable.

Keep one visible summary at the top of each issue. Replace it when the work
changes state. Keep old evidence and the trail below, with lengthy technical
notes collapsed. A batch can share one package and one review. Give a
separate card only to work that needs independent tracking under the
[issue policy](linear.md).

## Resuming work

Read the issue description **and discussion**, its parent or independent
children where relevant, and the plan in the checkout containing the work.
Check the current request, latest handoff, branch, dirty paths and test source.
If a summary says “not started” but the code exists, trace the commits and
acceptance criteria before scheduling a rebuild. If an issue is Done, do not
infer that every variant, provider or later build was accepted.

- **Lead → worker.** Pass the authorized outcome, path boundaries, contract
  writer, target checkout, checks and gaps. The lead owns the combined result
  unless another completion owner is named. Follow the
  [working agreement](../working-agreement.md#parallel-sessions).
- **Worker → lead or successor.** Report the revision and dirty paths,
  behavior checked, evidence location, open risks and next action. The
  receiver verifies the revision and contract before continuing. Use the
  issue summary and trail for a durable handoff. A direct message alone
  does not update another checkout.
- **Lead → owner.** Separate what is available in the installed app from
  branch-only changes. Name the build for visual review and give one action
  to try. Record the owner's actual answer and its scope.

During authorized tracked work correct stale summaries without losing earlier
results or sign-offs. In a read-only review, flag the mismatch. If ownership
is unclear, resolve it before editing shared paths. Use the
[offline fallback](#when-linear-is-unreachable) only when Linear is unreachable.

## Working an issue

1. **Start.** Read the issue and the documents it links; [AGENTS](../../AGENTS.md)
   still decides what else to read. Move it to In Progress, add a "Taken"
   line to its [trail](#who-did-what) and add the current summary at the top of
   the description:

   ```markdown
   ## Current

   - **Now:** what is being done, by which session
   - **Next:** the next observable step
   - **Blocker:** none, or what and why
   - **Owner decision needed:** none, or the exact question
   ```

2. **Keep it true.** Update the summary at a meaningful stage change, when
   blocked, at a handoff, and whenever the session stops working, including a
   pause without a blocker. A stopped session must not look active: if you stop
   without finishing, move the issue back to Todo, add a "Paused" trail line and
   write in the summary who stopped, why, the exact next step and whether
   uncommitted work is in the tree. Do not post an update per tool call or
   an artificial daily report.

   **At each batch boundary**, after each commit and before ending a turn
   with uncommitted changes, check what changed since the last handoff.
   Compare the
   [owning document](documentation.md#which-document-to-update) against
   the diff and reconcile affected issues (state, summary and trail),
   including work implemented from Backlog or Todo. Reuse the result's
   Docs line to explain when no update applies. Skip duplicate reports.

3. **Finish.** Commit the finished work yourself once its checks pass. Commits
   name the issue and follow the [Git rules](../working-agreement.md#git). Then
   replace the summary with a `## Result` of three lines: what the user can now
   do, which checks passed, and what remains. The result is the evidence (D-49):
   name the commit and the check result file instead of copying commands and
   source identity, attach pictures to the issue, and write no separate evidence
   record. End it with a `Docs:` line naming the repo documents updated with the
   change, or "none needed" with the reason;
   [documentation maintenance](documentation.md) says which document owns which
   fact. Remove or correct any "Current state" text and any older `Docs:` line
   the work made untrue. Add a
   "Finished" line to the trail. If the owner must accept or decide, move the
   issue to In Review, assign the owner and say exactly what to look at.
   Otherwise move it to Done: work with nothing visible does not wait for the
   owner.
4. **Leftovers.** Keep required acceptance on the package until it is met.
   Use the [issue policy](linear.md) for follow-ups beyond that acceptance.
   Keep obligations visible on the receiving package or issue and link them from
   the result. Verification limits can stay in the result.
5. **New work.** Follow the [issue policy](linear.md) before filing. For work
   that needs a card, use the [template](#issue-shape). An authorized small
   change that fits no package and has no pending obligation records its checks
   and outcome in the commit. Visible work still follows the review rules below.

## Issue shape

Title: the outcome in plain words. Description, in this order and under one
screen: Outcome, Current state if useful, Done when, Links, Trail. Write short
sentences for a person. Put agent-only detail in a collapsible "Agent notes"
section at the end. Template for a new issue:

```markdown
## Outcome

What the user can do when this is finished, in one or two sentences.

## Current state

What exists today and what is missing. Omit if obvious. Replace this section
with Current when taken and Result at handoff for acceptance or completion.

## Done when

- An observable result, checked in the real app where it applies.
- Agreed spec or owner decision, if one is needed first.

## Links

- Spec, design, plan or evidence in the repo.

## Trail

- 2026-11-15 · Reported · GPT-6.1 Sol, Codex · thread 01a1dbdc-e4ff-7730-85bf-cb971c29f69d
```

Set the area label, the kind label, `owner-decision` or `needs-spec` where they
apply, the milestone if the work is scheduled, and blocking relations. File
unscheduled work in Backlog.

## Who did what

Every agent writes to Linear through the owner's account, so Linear's own
"created by" and history cannot tell which agent acted. The trail at the end of
the description records it. Add one line per event, oldest first, and never
rewrite an earlier line:

```markdown
## Trail

- 2026-11-15 · Reported · GPT-6.1 Sol, Codex · thread 01a1dbdc-e4ff-7730-85bf-cb971c29f69d
- 2026-11-16 · Taken · Claude Opus 5.5, Claude Code · session 86c9dc04-546b-435c-a821-6c5fb5853536
- 2026-11-16 · Finished · Claude Opus 5.5, Claude Code · session 86c9dc04-546b-435c-a821-6c5fb5853536
- 2026-11-17 · Accepted · owner
```

- **Event:** Reported, Taken, Paused, Reviewed, Finished; Accepted, Rejected or
  Decided for the owner. A handoff is a Paused line from one session and a
  Taken line from the next.
- **Who:** the model name and version the session actually runs as, then the
  harness (Codex, Claude Code). Do not guess another session's model. The owner
  is written as "owner".
- **Conversation id:** the session or thread id when the harness exposes it, so
  the owner can reopen that conversation. Claude Code: `$CLAUDE_CODE_SESSION_ID`.
  Codex: `$CODEX_THREAD_ID` (the id in a `codex://threads/<id>` link). If the
  value is empty, write "id unavailable"; never invent one.
- A subagent's work is recorded under the session that started it, marked
  "(subagent)" after the harness. Write the subagent's own model.

Issues GEN-8 to GEN-62 were filed on 2026-11-15 in one session during the move
to Linear, and the project description on the board records that. When you
first add a trail to one of them, start it with this line:
`2026-11-15 · Reported · Claude Fable 5.2, Claude Code · session 86c9dc04-546b-435c-a821-6c5fb5853536`.

## Issues with visible UI

An issue labeled `ui` that changes what the user sees is Done only when the
real app matches the approved design in the affected states, or the owner
approved each listed difference. This holds whether or not its "Done when" list
repeats it. Embed the [review screenshots](ui-parity.md#review-screenshots) in
the issue's result.

Visible means the change alters what the user sees in the app: a control, a
state, text, layout or motion. A feature the user reaches through the UI is
visible even when most of its work was in the engine; its engine part done
ahead can be tracked in the package checklist or as a sub-issue under the
[issue policy](linear.md). A fix the user cannot see, a refactor, tooling and
docs close on their own checks.

The owner accepts visible work in batches (D-48). When the affected native case
passes and you have compared the pairs yourself, put the pairs in the result,
write one line saying what to try in the app, move the package or independently
reviewed issue to In Review and assign the owner. Put a shared review in the
package checklist. Then continue with other work. The owner looks at
everything In Review together while using the app. The session that hears the
owner's approval records it and closes the issue when its checks are complete.
If implementation or verification remains on the same issue, return it to
agent work with the next step recorded. A rejection reopens the issue with
what was seen.

Design and engine may run as separate tracks
([journey workflow](journey.md#design-and-engine-on-separate-tracks)). Track a
separate design approval or technical dependency as a sub-issue when it has its
own acceptance. A design waiting for approval is In Review, assigned to the
owner. The package stays open through acceptance of the assembled app.

Put structure work in the package that needs it. [GEN-55](https://linear.app/gencberke/issue/GEN-55)
indexes earlier structure work. A separately tracked change can block the feature
that depends on it.

### Keep reviews current

At a design change, build handoff, owner decision or milestone audit, the
lead checks open reviews for the affected surface or flow, including parent
and child cards. Compare the issue discussion and trail with the
[design checkpoint](../design/ui-implementation-checkpoint.md), current
fixture, actual app and build being offered. A different version number,
elapsed time or an installation alone cannot settle a review.

- Keep **one owner question per decision** on the card for the current
  revision. Name the build or fixture, the change since the last decision
  and what to try. A later draft alone cannot replace the agreed design.
- For an explicit acceptance, record its date, evidence and exact scope.
  Close completed work. Return outstanding implementation or missing
  comparisons to unassigned Todo with a next action. Keep a decision on
  an independent surface separate from the rest of the package.
- When a newer design replaces an older one, link the successor, move
  surviving obligations and retain the original result and trail. If the
  whole request was replaced, use Canceled with the reason, or Duplicate
  for the same request tracked elsewhere. Never record that as acceptance.
  If only part changed, narrow the existing review to the remaining delta.
- Before handing off, check both directions. Every owner assignment must
  still have an answerable question. Each unresolved decision has one
  home. Update changed design pins or behavior decisions in their owning
  documents and link to Linear for review state.

## Authority

Authority comes from the owner's request or a brief passing it on. A
[broad assignment](../working-agreement.md#owning-the-outcome) can cover
several issues and newly discovered work without per-card approval. Take
only the part that serves that goal. An issue alone grants no authority.
Finished work follows the [Git rules](../working-agreement.md#git).
No issue grants push, live-model, packaging or deletion permission, and scope
decisions stay with the owner.

## When Linear is unreachable

Say so. Leave a dated handoff note in [status](../status.md) (the only case
where task state goes there), do not assume
cached ownership or start a competing writer, and move the note into the issue
once access returns.

## Access

Codex uses the `linear` MCP server; Claude Code uses `plugin:design:linear`.
The work above needs four tools: read an issue (`get_issue`), search before
filing (`list_issues`), create or update (`save_issue`) and read the discussion
(`list_comments`). The project settings pre-approve these, plus commenting and
the status, label, milestone and project lookups, for both harnesses:
`.claude/settings.json` for Claude Code and `.codex/config.toml` for Codex
(loaded when the project is trusted). Deleting anything in Linear still asks.
If a tool is refused, say so and continue with what is allowed; do not skip
the issue update silently.

Pictures are attached with the Linear upload tool (`prepare_file_upload`, then
the markdown it returns in the description). It is not pre-approved, so its
first use asks the owner. If it is refused or unavailable, name the local
capture folder in the result instead and say that the pictures are only there.

Fresh local sessions of both were verified for issue read and update on
2026-11-15. The [setup record](../archive/linear-transition-2026-11-15.md)
keeps the details and limits.
