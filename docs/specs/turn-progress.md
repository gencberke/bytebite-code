# Turn progress

Status: draft

## Purpose

Show the task snapshot, plan and usage reported for a Turn without mixing them with other work.

Source: [GEN-22](https://linear.app/gencberke/issue/GEN-22),
[GEN-122](https://linear.app/gencberke/issue/GEN-122),
[conversation research](../reference/journey-j03-conversation-findings.md),
[Claude CLI findings](../reference/claude-protocol-findings.md), and T3 Code
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`
(`apps/server/src/orchestration-v2/Adapters/{CodexAdapterV2,ClaudeAdapterV2}.ts`,
`apps/server/src/provider/{CodexTurnTokenUsage,ClaudeTurnTokenUsage}.ts`).

## Plan text and task lists

A proposed plan stays a Plan Item. Codex plan deltas and final text follow the
existing Item rules. Claude's plan proposal from ExitPlanMode stays a completed
Plan Item and its mode transition remains denied. The user chooses the mode of
a later Turn as before.

The latest task snapshot belongs to the Turn reporting it. ByteBite enables
`tools.update_plan.enabled` on Codex thread start and resume. It takes tasks
and optional explanation from the matching native Turn's `turn/plan/updated`.
On Claude work launches, the session setting `CLAUDE_CODE_ENABLE_TODO_TOOLS=1`
opts models such as Haiku into Claude's native task tools. Root `TodoWrite`
supplies a snapshot. Recognized root task tool
results can establish or update a list when they report native task identities
and enough information to identify the change. A failed or denied tool result
does not change the task list. Subagent calls, uncorrelated results, and
`system/task_summary` do not supply task rows. A TaskUpdate with no known task
in the current process waits for a native task snapshot.

Codex steps and Claude TodoWrite entries have stable positions within a Turn
because their native snapshots carry no step IDs. Reordering updates the rows
at those positions. Structured Claude tasks retain the native task ID. The
adapter retains the last valid snapshot if an update has invalid or
over-limit data. A snapshot admits up to 64 rows with up to 512 UTF-8 bytes per
task text, 80 bytes per ID and 1,024 bytes for the optional explanation.
An explicitly reported empty list is valid.

## Progress without a task report

For user and continuation Turns on every provider, show a compact Progress list as soon as
work starts. Derive it from the current Turn and its loaded work rows.
Starting work, requesting input, running and successful groups of actions, and completion
of the Turn are observable. Group like actions with counts, omit child work,
and never mark failed or unconfirmed actions successful. The final step
finishes on successful settlement. Stop, failure, compaction and unsaved
outcomes have no inferred completion. This summary uses the same history
window as the transcript and adds no model calls, prompts or saved plan.

The first valid provider snapshot takes precedence, including an explicit
empty list. Preserve its counts and statuses. In settled history a step
last reported in progress shows a static pause mark with “Completion not
reported”. A successful Turn alone cannot confirm a provider's unfinished
tasks. Claude acknowledgements may be plain text or one text content block.

## Reported token usage

The Turn usage and latest context snapshot are separate. Both stay absent
until the provider supplies usable data. The Turn labels usage scope as the
main agent and records its source and coverage. Cache input counts are
subsets of total input, and reasoning output is a subset of output. Context
occupancy uses the latest provider response report and a provider-reported
window size when available.

- Codex's `total` counts across its native thread. A fresh thread uses zero
  as its initial offset. A resume can use a counter scoped to the predecessor
  identified by the native resume response, provided that counter arrives
  before the current Turn's samples. Current Turn totals replace the projection
  using that offset, so a repeated snapshot cannot count twice. Without the
  predecessor, only the latest known response and subsequent proven counter
  growth belong to this Turn. A regressing counter begins a partial segment.
  Old reports never alter a current Turn's context or settled Turn history.
  Context uses `last.totalTokens` and optional `modelContextWindow`.
- Claude's root assistant usage is a latest-response snapshot. A repeated
  message does not add counts. Input includes reported uncached tokens plus
  cache reads and creation, with absent subset counts left unknown. Context
  uses input plus output and the window reported for the same model when
  available. A fresh native conversation can report complete Turn usage at
  successful settlement from its `result.usage`. Resumed native CLI results
  can contain earlier conversation totals, so resumed Turns retain their
  latest root assistant report as partial when it is present. Child reports,
  process-wide model ledger totals, costs, limits and thinking-token estimates
  do not supply these counters.

Complete usage requires valid input and output counts with coverage of the
whole Turn and successful settlement. Live reports and interrupted or
unconfirmed work carry partial usage. The engine commits complete usage with
the terminal Turn update. Reopening history shows the last committed task,
usage and context values without contacting the provider.

## Integration

Live `turnChanged`, Session control and paged history expose the same optional
`TurnOverview.progress`, containing `tasks`, `usage`, and `context`. Older
saved Turns omit progress. Plan Items remain available through the Plans
collection and stay visible when the Turn folds.

The latest message in the live conversation is followed by the current
Turn's collapsible task list (GEN-310). The same Turn supplies the context
indicator. The list shows the model's own roadmap
while it works (D-60); the app asks for no written plan. An empty task snapshot clears the task rows. The context indicator
shows a percentage only with a reported window size. With just a used count, it
shows that count and identifies the missing window size. If the latest Turn
has no context report, the composer omits its indicator.

Each saved Turn uses its own paged progress for the task list inside the work disclosure and the settled Turn
bar. Complete usage shows the sum of input and output. Partial usage labels
the reported count as partial, identifying input or output if only one is
known. With no usable count, the bar reads “Usage not reported”. Status and
elapsed time come from the Turn lifecycle. Providers currently supply no
explicit Finalizing phase for the conversation to show.

Deterministic adapter-to-engine tests cover counters, stable tasks and
reopening SQLite. Installed-provider and conversation UI checks remain
separate evidence.

## Acceptance

Update a task list in one Turn while another Session works. Check that progress remains with its Turn and omitted usage does not create invented token counts.
