# Task tracking

Linear holds tracked work and what waits for the owner. Read this when you
start, pause, hand off or finish tracked work, or decide where new work
belongs. The project is [ByteBite Code](https://linear.app/gencberke/project/sphyrna-e25be85fa014)
in team `GEN`, so issues are `GEN-<number>`.

Linear has tasks, their order, who works on what and the result of each task.
The repo has scope, specs, design, decisions, plans and check result files.
Never keep the same status in both: a repo document links to an issue instead
of repeating its state.

Name work by issue number and what it does for the user ("GEN-21, the question
card Enter bug"), not by a stage or package code. The
[old identifier map](../backlog.md#old-identifiers) translates older codes.

## States

| State | Meaning |
| --- | --- |
| Backlog | Known, not scheduled. New scope waits here for the owner's direction. |
| Todo | Next up, or paused with its next step written down. |
| In Progress | A session is working on it now. |
| In Review | Technically finished; the owner must look or decide. Assigned to the owner. |
| Done | Its "Done when" list is met and any needed owner acceptance was given. |
| Canceled / Duplicate | Dropped, with the reason. Never a form of acceptance. |

**Assigned to the owner means waiting for the owner.** Agent work stays
unassigned. Labels: `engine`, `ui`, `tooling` for the area; `Bug`, `Feature`,
`Improvement` for the kind; `owner-decision` when an owner choice blocks the
work; `needs-spec` when the agent still has to write the spec from T3 Code's
behavior. Milestones follow the [roadmap](../roadmap.md).

## The issue

The description is for the owner and stays under one screen: **Outcome** (what
the user can do when this is finished), **Done when** (observable results),
**Links**, and on top exactly one status block that is replaced, never stacked:

```markdown
## Now

- **State:** what is true today, in the user's terms
- **Try:** what the owner can try and in which build, or "nothing yet"
- **Open:** what remains or is unverified, and any owner question
```

Everything else is a comment: taking the issue, pausing, a handoff, a review,
the evidence of a result. Comments are the history; do not copy them into the
description. Sign each comment with the model, harness and conversation id
(`$CLAUDE_CODE_SESSION_ID`, `$CODEX_THREAD_ID`), because every agent writes
through the owner's account. Write "id unavailable" rather than inventing one.
Older issues keep a `## Trail` list in the description; leave it and add no more.

## Working an issue

1. **Start.** Read the description and the comments, then the documents it
   links. Move it to In Progress and comment that you took it.
2. **Stop.** Whenever you stop without finishing, comment what is done, the
   exact next step and whether uncommitted work is in the tree, and move the
   issue to Todo. After a commit that changes what the owner can try, update
   the status block. No update per tool call and no daily report.
3. **Finish.** Commit under the [Git rules](../working-agreement.md#git). Replace
   the status block: what the user can now do, what to try, what remains. Put
   the evidence in a comment: the commit, the check result file, the pictures,
   and the repo documents you updated
   ([which one owns what](documentation.md#which-document-to-update)). Work the
   owner must see goes to In Review, assigned to the owner. Work with nothing
   visible goes to Done without waiting.
4. **Leftovers.** Required acceptance stays on the issue until met. Anything
   beyond it follows [where work belongs](#where-work-belongs).

A small authorized change that fits no issue records its checks and outcome in
the commit.

## Resuming work

Trust the checkout over the card. Check the current request, branch, dirty
paths and the latest comments before acting. If the card says "not started"
but the code exists, trace the commits before rebuilding. A Done issue does
not mean every provider, variant or later build was accepted. Correct a stale
status block when you are working the issue; flag it in a read-only review.

A handoff, in either direction, names the revision, dirty paths, what was
checked and where the evidence is, open risks and the next action. The lead
tells the owner what is in the installed app, what exists only on a branch
and one thing to try.

## Reading the board

For a project brief show **Review or decide** (In Review, owner assigned)
first, then **Being worked on**, then **Ready to resume** (Todo), one line
each: outcome, next action, blocker. Keep Backlog out of the short view. Name
the build needed to try a branch-only fix.

## Where work belongs

Search the existing package and its children before filing.

| Unit | Use it for |
| --- | --- |
| Milestone | A phase such as M2 or M3. |
| Package issue | One user outcome with a reviewable acceptance list; link a plan when the technical work is substantial. |
| Sub-issue | A part that needs its own priority, evidence, decision or review. |
| Checklist item | Implementation steps, small fixes and polish that share the package's delivery and review. |

A fix to existing behavior and a new capability are separate work. New scope
goes to Backlog and waits for the owner. When retiring a card, move every
unfinished obligation with its acceptance criteria first and keep its result
reachable. Archive rather than delete; deletion needs the owner's approval of
the exact list.

## Issues with visible UI

An issue that changes what the user sees (a control, state, text, layout or
motion) is Done only when the real app matches the approved design in the
affected states, or the owner approved each listed difference. Attach the
[review screenshots](ui-parity.md#review-screenshots). A feature reached
through the UI is visible even when most of its work was in the engine. Fixes
the user cannot see, refactors, tooling and docs close on their own checks.

The owner reviews visible work in batches while using the app. When the
affected native case passes and you have compared the pairs yourself, write
the **Try** line, move the issue to In Review, assign the owner and continue
with other work. The session that hears the owner's answer records its date
and exact scope in a comment and closes the issue, or returns it to Todo with
the next step. Design and engine may be tracked apart
([separate tracks](journey.md#design-and-engine-on-separate-tracks)); the
package stays open until the assembled app is accepted.

### Keep reviews current

Every issue assigned to the owner must hold one question the owner can still
answer on a build they can open. Check this at a design change, a build
handoff and an owner decision for the affected surface:

- An installation, a version number or elapsed time never settles a review.
- When a newer design replaces an older one, link the successor, move the
  surviving obligations and cancel the old request with the reason.
- What the owner already accepted is not asked again; narrow the review to
  what changed.
- Work that still needs implementation or comparison goes back to Todo,
  unassigned.

## Authority

Authority comes from the owner's request or a brief passing it on. A
[broad assignment](../working-agreement.md#owning-the-outcome) covers several
issues and newly discovered work that serves its goal. An issue alone grants
nothing, and none grants push, live-model, packaging or deletion permission.

## Access

Codex uses the `linear` MCP server; Claude Code uses `plugin:design:linear`.
The project settings (`.claude/settings.json`, `.codex/config.toml`)
pre-approve reading, searching, saving and commenting. If a tool is refused,
say so and continue; do not skip the update silently. Pictures use
`prepare_file_upload`; if it is refused, name the local capture folder and say
the pictures are only there.

If Linear is unreachable, say so, leave a dated handoff note in
[status](../status.md) and move it into the issue once access returns.
