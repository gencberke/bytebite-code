# Task tracking

Maintainer board [ByteBite Code](https://linear.app/gencberke/project/sphyrna-e25be85fa014)
uses team `GEN`. Name work by issue and user outcome. See the
[old identifier map](../backlog.md#old-identifiers) for prior codes.

Contributors use [GitHub](../../CONTRIBUTING.md). Maintainers use Linear for
new features, coordination, later action or owner review. A routine fix
completed in one session needs only a commit with its result and checks.
Keep work order, blockers and handoffs on the issue. Keep lasting decisions
and behavior in the repo.

## From GitHub to release

Search public reports and Linear for the same outcome first. Preserve the
original issue or PR as the public thread. Check the affected build, impact,
reproduction and evidence. Link a confirmed bug to an existing issue or file
one in Backlog, even if found during other authorized work. Bring ideas to
the owner before adding them. For example, [#5](https://github.com/gencberke/bytebite-code/issues/5)
links into [GEN-373](https://linear.app/gencberke/issue/GEN-373) on the private side.

Prioritize lost work, control, runaway cost and broken upgrades before
polish. Keep a bounded outcome and a next action. Split recurring reports by
cause and close completed work. Never leave a catch-all issue running.
The release maintainer checks linked reports against shipped builds, then
drafts the version, fix, remaining limitations and a way to retry. Get explicit
permission before posting or closing publicly. Keep private links, diagnostics
and identities out of public replies. Track pending follow-up separately.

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
work; `needs-spec` when the agent still has to settle the affected contract. Milestones follow the [roadmap](../roadmap.md).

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

1. **Start.** Read the description, latest handoff and relevant links.
   Use older comments to resolve gaps. Move it to In Progress and comment that you took it.
2. **Stop.** Whenever you stop without finishing, comment what is done, the
   exact next step and whether uncommitted work is in the tree, and move the
   issue to Todo. After a commit that changes what the owner can try, update
   the status block. No update per tool call and no daily report.
3. **Finish.** Commit under the [Git rules](../working-agreement.md#git). Replace
   the status block: what the user can now do, what to try, what remains. Put
   the evidence in a comment: the commit, the check result file, the pictures,
   and the repo documents you updated
   ([which one owns what](documentation.md#which-document-to-update)). For a specific outstanding owner decision, give the
   question and assign In Review to the owner. Otherwise close on evidence
   once acceptance is met. Missing engineering proof stays with the agent.
4. **Leftovers.** Required acceptance stays on the issue until met. Anything
   beyond it follows [where work belongs](#where-work-belongs).

## Resuming work

Trust the checkout over the card. Check the current request, branch, dirty
paths and the latest comments before acting. If the card says "not started"
but the code exists, trace the commits before rebuilding. A Done issue does
not mean every provider, variant or later build was accepted. Correct a stale
status block when you are working the issue; flag it in a read-only review.

Hand off the revision, dirty paths, evidence, risks and next action.
Distinguish the installed build from branch-only work.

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
| Package issue | One user outcome. Link a [plan](../plans/README.md) for significant dependencies, risk or handoffs. |
| Sub-issue | A part that needs its own priority, evidence, decision or review. |
| Checklist item | Implementation steps, small fixes and polish that share the package's delivery and review. |

A fix to existing behavior and a new capability are separate work. New scope
goes to Backlog and waits for the owner. When retiring a card, move every
unfinished obligation with its acceptance criteria first and keep its result
reachable. Archive rather than delete; deletion needs the owner's approval of
the exact list.

## Issues with visible UI

Compare affected states in the real app against the approved design.
Attach [evidence](ui-parity.md#review-screenshots). A correction matching
that design can close immediately after verification. Preview a new design
before integration. Ask about specific differences or outstanding acceptance.
Keep implementation, comparison and owner decisions distinct, including for
[separate tracks](journey.md#design-and-engine-on-separate-tracks).

Beta can ship before final visual acceptance. Update **Try** on affected
reviews with the available build. For [Stable](release.md), show the owner
only pending decisions included in the candidate. Record the date, build and
items explicitly covered by their answer. Close only those with technical
evidence and acceptance. Return rejected work to Todo with a next step.
Publication alone settles no review.

### Keep reviews current

Every issue assigned to the owner must hold one question the owner can still
answer on a build or preview they can open. Check this at a design change, a build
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
If a tool is refused,
say so and continue; do not skip the update silently. Pictures use
`prepare_file_upload`; if it is refused, name the local capture folder and say
the pictures are only there.

If Linear is unreachable, say so, leave a dated handoff note in
[status](../status.md) and move it into the issue once access returns.
