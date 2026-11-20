# Task tracking

Linear owns tasks; the repo owns facts. Read this when you start, pause, hand off
or finish a task, or when you find new work. The project is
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
4. **Leftovers.** File follow-up work as its own issue and link it. A follow-up
   is something beyond this issue's "Done when" list; a required part of the
   feature cannot be moved out to close it. Closing an issue must not hide an
   obligation in a closed description or in repo evidence. File one only when
   someone should act on it; a limit that the result already states, such as an
   untested edge, needs no issue of its own.
5. **New work.** Search for an existing issue first. Then file one from the
   [template](#issue-shape) with a plain title, the outcome, a "Done when" list,
   links and a "Reported" trail line. Do not widen the issue you are working on.

## Issue shape

Title: the outcome in plain words. Description, in this order and under one
screen: Outcome, Current state if useful, Done when, Links, Trail. Write short
sentences for a person. Put agent-only detail in a collapsible "Agent notes"
section at the end. Template for a new issue:

```markdown
## Outcome

What the user can do when this is finished, in one or two sentences.

## Current state

What exists today and what is missing. Omit if obvious.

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
repeats it. The result links the fixture/app pairs.

Visible means the change alters what the user sees in the app: a control, a
state, text, layout or motion. A feature the user reaches through the UI is
visible even when most of its work was in the engine; its engine part done
ahead is a sub-issue that closes on its checks. A fix the user cannot see, a
refactor, tooling and docs are not visible and close without the owner.

The owner accepts visible work in batches (D-48). When the affected native case
passes and you have compared the pairs yourself, put the pairs in the result,
write one line saying what to try in the app, move the issue to In Review and
assign the owner. Then continue with other work; do not wait. The owner looks at
everything In Review together while using the app. On the owner's word the
session that hears it adds the "Accepted" line and moves the issue to Done; a
rejection reopens the issue with what was seen.

Design and engine may run as separate tracks
([journey workflow](journey.md#design-and-engine-on-separate-tracks)). Then the
feature issue stays the user-visible result, and work done ahead is a
sub-issue titled by what it delivers ("Design: attachment states", "Engine:
attachment intake"). A finished sub-issue does not move the feature to Done. A
design waiting for approval is In Review, assigned to the owner.

Structure changes (no visible or behavior change) are sub-issues of
[GEN-55](https://linear.app/gencberke/issue/GEN-55) and block the feature that needs them.

## Authority

An issue is a record, not permission. Backlog and Todo work starts when the
owner asks: the owner's request in the conversation, or a lead session's brief
that passes it on, is what starts an issue, and nothing in the repository or in
the issue itself does. Finished work is committed under the [Git rules](../working-agreement.md#git).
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

A project hook (`scripts/tracking-reminder.mjs`, registered in
`.claude/settings.json` and `.codex/hooks.json`) runs when a session starts
and when the agent is about to stop. After a new commit, or once uncommitted
changes have stayed for three turns since its last check, it asks the agent
once to bring the issue and the owning documents up to date, or to say in one
line why nothing applies. `SPHYRNA_TRACKING_EVERY` sets the turn count (`1`
checks every turn). It is a reminder, not a gate: it cannot see Linear, it
counts any session's changes in the checkout, and it stays quiet when nothing
changed. Codex runs
it only after the owner reviews and trusts the hook.
Fresh local sessions of both were verified for issue read and update on
2026-11-15. The [setup record](../archive/linear-transition-2026-11-15.md)
keeps the details and limits.
