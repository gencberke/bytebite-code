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
| What waits for the owner | Test commands, evidence and pictures |
| A short result when a task closes | Technical plans for substantial work |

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
| Todo | Next up. Starts when the owner asks for it. |
| In Progress | Being worked on now. Has a current summary. |
| In Review | Finished technically; waiting for the owner to accept or decide. Assigned to the owner. |
| Done | Its "Done when" list is met and any required owner acceptance was given. |
| Canceled / Duplicate | Dropped, with the reason in the description. |

**Assigned to the owner means waiting for the owner.** Agent work stays
unassigned and names its session in the current summary.

Labels: `engine`, `ui`, `tooling` for the area; `Bug`, `Feature`, `Improvement`
for the kind; `owner-decision` when an owner choice blocks or closes the work;
`needs-spec` when behavior is not agreed yet. Milestones follow the
[roadmap](../roadmap.md): Foundation cleanup, M1, M2, M3. An issue without a
milestone is unscheduled.

## Working an issue

1. **Start.** Read the issue and the documents it links; [AGENTS](../../AGENTS.md)
   still decides what else to read. Move it to In Progress and add the current
   summary at the top of the description:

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
   without finishing, move the issue back to Todo and write in the summary who
   stopped, why and the exact next step. Do not post an update per tool call or
   an artificial daily report.
3. **Finish.** Replace the summary with a `## Result`: what the user can now do,
   what was actually tried, and what remains. Put commands, source identity and
   pictures in their repo home and link them. Commits name the issue; branch
   rules are in the [working agreement](../working-agreement.md#git). If the owner must accept or decide,
   move the issue to In Review, assign the owner and say exactly what to look at.
   Otherwise move it to Done.
4. **Leftovers.** File follow-up work as its own issue and link it. A follow-up
   is something beyond this issue's "Done when" list; a required part of the
   feature cannot be moved out to close it. Closing an issue must not hide an
   obligation in a closed description or in repo evidence.
5. **New work.** Search for an existing issue first. Then file one with a plain
   title, the outcome, a "Done when" list and links. Do not widen the issue you
   are working on.

## Issue shape

Title: the outcome in plain words. Description, in this order and under one
screen: Outcome, Current state if useful, Done when, Links. Write short sentences
for a person. Put agent-only detail in a collapsible "Agent notes" section at
the end.

## Authority

An issue is a record, not permission. Backlog and Todo work starts when the
owner asks. No issue grants commit, push, live-model, packaging or deletion
permission, and scope decisions stay with the owner.

## When Linear is unreachable

Say so. Leave a dated handoff note in [status](../status.md) (the only case
where task state goes there), do not assume
cached ownership or start a competing writer, and move the note into the issue
once access returns.

## Access

Codex uses the `linear` MCP server; Claude Code uses `plugin:design:linear`.
Fresh local sessions of both were verified for issue read and update on
2026-11-15. The [setup record](../archive/linear-transition-2026-11-15.md)
keeps the details and limits.
