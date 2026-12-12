# Linear issue policy

Choose the unit of tracking before creating an issue. [Task tracking](tracking.md)
owns states, handoffs and closeout. The repository roadmap and capability
inventory own product scope. Linear owns the backlog and acceptance.

| Unit | Use it for |
| --- | --- |
| Milestone | A phase such as M2 or M3. Keep future packages in Backlog until assigned. |
| Package issue | One user outcome with a reviewable acceptance list. Group related work here and link a repo plan when the technical work is substantial. |
| Sub-issue | A related capability, dependency, handoff or decision that needs its own priority, owner, evidence or status. Link it to the package and keep shared acceptance on the package. |
| Checklist or ordinary change | Put implementation steps, small fixes and polish in the package checklist. An authorized one-off with no outstanding work can close in Git with its evidence. |

## Intake

For stabilization, look up the existing feature and its review or defect
issues before filing. A design discussion can identify alternatives without
choosing one. Keep any M3 capability separate from a fix to existing behavior.
For example, preserving the reader's position in a long conversation and
adding conversation search have different acceptance criteria.

Search the relevant package and its children first. Add an in-scope item to
its acceptance checklist when it can share the same delivery and review. For
example, a file viewer's spacing fix belongs with the viewer. A separately
approved file mention flow can have its own sub-issue under the Session context
package. Keep new scope in Backlog and get the owner's direction before
starting it. A visible change needs the usual acceptance, either on its
package or on a separate issue if the owner needs a distinct review.

A personal project journal can record dated small changes for later recall.
Consult it when a dated observation is relevant. It is optional during work
and after delivery. Shared decisions, open obligations and acceptance stay in
their repo or Linear homes.

## Consolidation and archive

Reuse a package when its outcome still fits. Preserve existing links, recorded
results and independent dependencies. Transfer every unfinished obligation
with its acceptance criteria before retiring the old card. Keep M1 delivery
and approval records retrievable. A closed slice can leave the active package
list once its result has a durable link.

Prefer archiving completed history to recover quota. Linear's UI uses
[automatic archive](https://linear.app/docs/delete-archive-issues), and its
[public API](https://github.com/linear/linear/blob/master/packages/sdk/src/schema.graphql)
supports a direct archive mutation with authenticated write access. Check the
exact IDs and their children before an archive batch. Get the owner's approval
of the exact list before deletion. If the quota blocks creation, reuse fitting
issues and keep the current handoff on the package.

Package checklists and phase guides lead to [task tracking](tracking.md) for
who is working, what comes next and what the owner needs to accept.
