# Specs

A spec owns the intended behavior of one domain. Start with the user action.
For a change that crosses boundaries, follow links to the owning rules.
[Writing a spec](../workflows/spec.md) covers scope, sources and review.

Check the [decision status](#decision-status) before implementing.
Earlier references to D-50 explain how behavior was selected. [D-95](../decisions.md#d-95-bytebite-code-owns-product-decisions)
governs new decisions. For a mixed draft, apply only the settled parts.
For example, Session fork defers Bring back while Extensions remains draft.
History disk space (`Status: agreed`) covers both approved Part 1 reclamation
and opt-in Part 2 cleanup (off by default).

## Index

### Projects and Session management

- [Projects and Sessions](projects-and-sessions.md)
- [Activity view](activity-view.md)
- [Session lifecycle](session-lifecycle.md)
- [Session archive](session-archive.md)
- [Window close and Quit](window-close-and-quit.md)
- [Notifications](notifications.md)
- [Session fork](session-fork.md)

### Conversation and controls

- [Session continuation](session-continuation.md)
- [Side chat](side-chat.md)
- [Queued messages](queued-messages-draft.md)
- [Question Requests](question-requests-draft.md)
- [Message attachments](message-attachments.md)
- [Turn progress](turn-progress.md)
- [Visual replies](visual-replies.md)
- [Model, effort and modes](model-choice.md)
- [Slash menu](slash-menu.md)
- [Idle compaction](idle-compaction.md)

### Providers and coordination

- [Provider registry](provider-registry.md)
- [Extensions](extensions.md)
- [Passive provider checks](provider-checks.md)
- [Provider runtime lifetime and background tasks](provider-runtime-lifetime.md)
- [Codex](codex.md)
- [Claude Code](claude-code.md)
- [Antigravity](antigravity.md)
- [OpenCode](opencode.md)
- [Provider subagents](provider-subagents.md)
- [Session delegation and communication](session-delegation.md)

### Workspaces and files

- [Session worktrees](session-worktrees.md)
- [Branch switching](branch-switching.md)
- [Workspace files](workspace-files.md)
- [Editor links](editor-links.md)
- [Uncommitted changes](workspace-changes.md)
- [Changed files per Turn](turn-changes.md)
- [Git capture](git-capture.md)

### History and local data

- [Durable history](durable-history.md)
- [Paged history](paged-history.md)
- [Paged history contract](paged-history-contract.md)
- [History disk space](history-disk-space.md)
- [Session search and find](session-search.md)
- [Import external Sessions](external-sessions.md)
- [Settings storage](settings-storage.md)
- [Provider communication logs](provider-diagnostics.md)
- [Local error log](local-error-log.md)

### Usage and resources

- [Provider usage limits](usage-limits.md)
- [Limit recovery](limit-recovery.md)
- [Usage history](usage-history.md)
- [Resource usage and Keep awake](resource-usage-and-keep-awake.md)

## Historical references

Original package-era [walking skeleton](../archive/specs/walking-skeleton.md), [first Codex Turn](../archive/specs/first-codex-turn.md), [durable history](../archive/specs/durable-history.md) and [Session foundation](../archive/specs/session-foundation.md) are historical records, not current specifications.

## Decision status

The single Status line in each domain describes the behavior decision.
`draft` leaves choices open. Isolate proposals from settled rules.
`agreed` covers the stated scope under the [decision rules](../working-agreement.md#owner-decisions-and-agent-decisions). A later
proposal does not change an agreed rule. Older filenames ending in
`-draft` are stable link targets. Read the Status line.

Check source for implementation, revision-specific results for verification
and [Linear](../workflows/tracking.md) for delivery and owner acceptance.
Keep those changing states out of this index and the Status line.

## Template

Use the same entry points for short and long specs. Keep relevant specialized
sections and stable anchors. Include only the entities, transitions, events
and reference differences the domain needs. A protocol contract can give
its consumer path instead of a screen walkthrough.

```markdown
# Domain

Status: draft

Source and decisions with revision and paths where applicable.

## Purpose
Who acts, what they are trying to accomplish and what belongs elsewhere.

## Behavior
Normal path, states, transitions, ownership and externally visible effects.

## Invariants
What must hold across callers, interruption and restart.

## Failure modes
What can fail, what survives, what the user sees and how work can resume.

## Acceptance
Observable success and the most consequential failure or recovery case.
Link to detailed scenarios instead of copying them.

## Open questions
Only unresolved decisions, each with a recommendation.
```

Use language-neutral behavior descriptions. Existing headings “Purpose and
boundary”, “Acceptance scenarios” and “Verification” serve the same purposes
as their shorter counterparts. Keep past observations scoped to their builds.
