# Compaction and native fork per provider: findings

Research for [GEN-73](https://linear.app/gencberke/issue/GEN-73) (idle
compaction) and [GEN-67](https://linear.app/gencberke/issue/GEN-67) (fork),
2026-12-06. Observations, not acceptance. Installed versions: codex-cli
0.172.0, Claude Code 2.1.330, agy 1.5.24, opencode 2.4.2. T3 Code at
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`.

Each statement is marked **verified** (the lead session read the primary source
or ran the probe itself) or **reported** (from a read-only subagent, not
repeated). No compaction and no fork was run on any provider.

## Compaction

| Provider | How it starts | What proves it finished | Signals an idle rule could use |
| --- | --- | --- | --- |
| Codex | `thread/compact/start {threadId}` (verified) | Reported: a `contextCompaction` Item completes, then `turn/completed`; the compaction is an ordinary Turn. | `thread/tokenUsage/updated` with `last`, `total` and `modelContextWindow` (verified). No cache expiry. |
| Claude Code | The user message `/compact`, with optional instructions after it. `compact` is in the command list (verified). | Reported: `system/status` with `compact_result`, after a `system/compact_boundary` frame. | Reported: `usage.cache_creation` splits tokens written with a 1-hour and a 5-minute lifetime. |
| Antigravity | `/compact` is in `available_commands_update`: "Compact the conversation now" (verified). Whether it is handled as a command over ACP is unknown. | Unknown. | `usage_update {used, size}`; a fresh session reported a size of 1,048,576 (verified). No cache expiry. |
| OpenCode | Reported: `compact` is listed. | Unknown. | Reported: `usage_update {used, size, cost}`. |

Findings that change the plan:

- **Claude Code has its own idle compaction.** The 2.1.330 binary contains an
  `idleCompaction` setting, the variable `CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS`
  and the text "Compacted while idle" (strings verified). Reported from its
  documentation: on by default, from 2.1.290, for a long conversation left idle
  on the 1-hour cache lifetime. Whether it runs in the print mode the adapter
  uses is unknown. If it does, an app rule for Claude Code would duplicate it.
- **Codex compacts on its own too.** Reported: `model_auto_compact_token_limit`,
  capped at 90% of the window, and the app-server does not report the limit in
  effect.
- **T3 Code switches compaction off for Antigravity** (verified,
  `AntigravityAdapterV2.ts:274`). Reported: its comment says an older agy
  treated `/compact` as ordinary model input.
- The adapter already shows a Codex compaction as a "Context compacted" notice
  once it completes (verified, `crates/sphyrna-codex/src/lib.rs:1672`) and
  starts none itself.

T3 Code's rule (constants verified in `IdleCompaction.ts`; the rest reported):

- Three modes: on return, before the cache expires, and off. With nothing
  stored it resolves to on return.
- **Before the cache expires** runs only on Claude: the latest Turn completed
  with at least 200,000 tokens of context and a known future cache expiry; it
  starts two minutes before that expiry. Its timers do not survive a restart.
- **On return**: when the user sends into a stale Claude conversation, the app
  queues `/compact` first and the message behind it.
- Not eligible: an archived or snoozed conversation, a pending Request, pending
  background work, or a provider conversation that no longer matches.
- New work during a compaction: steering is refused; a queued message stops the
  compaction and runs as its own Turn.
- The compaction shows as a timeline item with running, completed, failed and
  interrupted states.

For Codex and Antigravity an idle rule can use only the tokens in use against
the window, the time since the last Turn and the eligibility checks above,
since neither reports a cache expiry.

## Fork

| Provider | Request | From an earlier point | Status |
| --- | --- | --- | --- |
| Codex | `thread/fork {threadId, lastTurnId?}`; the reply is a new thread with `forkedFromId` | Yes: `lastTurnId` is inclusive and the Turn it names must not be in progress | verified in the schema |
| Claude Code | `--resume <id> --fork-session` | `--resume-session-at <message id>` exists in the binary but not in `--help`; the combination is untried | flags verified, behavior not |
| Antigravity | ACP `session/fork`, advertised under `sessionCapabilities.fork` | Reported: only through an unstable cursor field, so assume the latest point only | capability verified |
| OpenCode | `sessionCapabilities.fork` is advertised | Unknown | capability verified |

- Codex has `thread/revert {threadId, beforeTurnId}` (verified). Reported:
  `thread/rollback` was removed in its favor, and a fork inherits stored
  history but not approvals.
- Reported for Claude Code: the fork's new conversation id is the `session_id`
  of its first `system/init`, and the source stays unchanged. T3 Code does not
  use the CLI flags; it calls the SDK's fork with the assistant message id it
  recorded per Turn.
- T3 Code declares fork from an earlier Turn for Codex and Claude (verified,
  `canForkFromTurn: true` in both adapters) and, reported, none for
  Antigravity.

T3 Code's model, reported from `ThreadForkService.ts` and
`docs/orchestration-v2/thread-lineage-and-context-transfer.md`: a fork is
created idle with a link to its source and no provider conversation; its first
Turn forks natively when the provider and a native reference allow it;
returning the result to the source is a summary handed to the source's next
message, not a native operation.

What the app holds today (reported): one provider conversation reference per
Session. No provider event carries a per-Turn native boundary, the Codex turn
id or the Claude assistant message id, although both adapters see it. Fork
from an earlier Turn needs that recorded for each Turn. The ACP client has no
`session/fork` request.

## Still to probe

- Claude Code: whether `--resume X --resume-session-at M --fork-session` leaves
  out later content, reports a new id and leaves X unchanged; whether its own
  idle compaction runs in print mode; the frames of a real `/compact`. Blocked
  on 2026-12-06 by an expired CLI sign-in.
- Codex: a real `thread/compact/start` and a fork at an earlier Turn.
- Antigravity: whether `/compact` over ACP compacts or is answered as text, and
  what `session/fork` returns. Needs a model the owner allows.
