# Compaction and native fork per provider: findings

Research for [GEN-73](https://linear.app/gencberke/issue/GEN-73) (idle
compaction) and [GEN-67](https://linear.app/gencberke/issue/GEN-67) (fork),
2026-12-06. Observations, not acceptance. Installed versions: codex-cli
0.172.0, Claude Code 2.1.330, agy 1.5.24, opencode 2.4.2. T3 Code at
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`.

Each statement is marked **verified** (the lead session read the primary source
or ran the probe itself) or **reported** (from a read-only subagent, not
repeated). **Verified live** means a real Turn on Codex (GPT-6 Luna at
medium), Claude Code (Haiku 5.5 at medium) or Antigravity (Gemini 4 Hydrogen at
medium, D-73). OpenCode was not run.

## Compaction

| Provider | How it starts | What proves it finished | Signals an idle rule could use |
| --- | --- | --- | --- |
| Codex | `thread/compact/start {threadId}`, which answers `{}` (verified live) | A Turn starts, a `contextCompaction` Item starts and completes, the thread goes idle and `turn/completed` arrives with no Items (verified live, 5 s on a short conversation). | `thread/tokenUsage/updated` with `last`, `total` and `modelContextWindow` (verified). No cache expiry. |
| Claude Code | The user message `/compact`, with optional instructions after it (verified live) | `system/status {status: "compacting"}`, then `system/status` with `compact_result: "success"` and `system/compact_boundary` with `compact_metadata {trigger: "manual", pre_tokens, post_tokens, duration_ms}`. The `result` frame reports zero turns and a cost (verified live: 29,516 to 9,196 tokens in 8 s). | Reported: `usage.cache_creation` splits tokens written with a 1-hour and a 5-minute lifetime. |
| Antigravity | The prompt text `/compact` (verified live on agy 1.5.24) | Nothing explicit: the prompt ends with `end_turn`, no message text and no update kind of its own. The only evidence is the next Turn's usage (see below). | `usage_update {used, size}`; a fresh session reported a size of 1,048,576 (verified). No cache expiry. |
| OpenCode | Reported: `compact` is listed. | Unknown. | Reported: `usage_update {used, size, cost}`. |

In all three live runs the conversation continued afterward and the agent still
knew what came before the compaction. On Antigravity, 12,641 tokens were in use
before `/compact`; the next Turn sent 11,762 input tokens with no cached read
and recalled the word it had been asked to remember, so the history was
replaced rather than answered as text. An app rule for Antigravity has to infer
completion from the prompt's return and the next `usage_update`.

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
  treated `/compact` as ordinary model input. agy 1.5.24 handles it as a
  command (verified live, above).
- The adapter already shows a Codex compaction as a "Context compacted" notice
  once it completes (verified, `crates/bytebite-code-codex/src/lib.rs:1672`) and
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
| Codex | `thread/fork {threadId, lastTurnId?}`; the reply is a new thread with `forkedFromId` | Yes: `lastTurnId` is inclusive and the Turn it names must not be in progress | verified live |
| Claude Code | `--resume <id> --fork-session` | Yes: `--resume-session-at <uuid>`, where the value is the `uuid` of an assistant frame on the stream. The flag is in the binary but not in `--help`. | verified live |
| Antigravity | ACP `session/fork {sessionId, cwd, mcpServers}`; the reply is a new `sessionId` with its models and options | Reported: only through an unstable cursor field, so assume the latest point only | verified live for the latest point |
| OpenCode | `sessionCapabilities.fork` is advertised | Unknown | capability verified |

Verified live, each on a conversation of two Turns that asked the agent to
remember ALPHA and then BETA:

- **Codex.** A fork at the first Turn held one Turn, named its source in
  `forkedFromId` and answered ALPHA only. The source still held two Turns and
  answered both words. The fork does not keep the source's model: with no
  `model` in the request it reported the Codex default model from the user's
  configuration and its Turn ended in `systemError`. With the model, sandbox and
  approval policy passed again it worked. Which of the three it inherits was not
  separated. The request also accepts `beforeTurnId`, `ephemeral` and
  `excludeTurns` (schema).
- **Claude Code.** A fork at the first Turn's assistant frame answered ALPHA
  only, reported a new session id in `system/init`, and left the source's
  transcript file byte for byte unchanged. Passing the API message id
  (`message.id`) instead of the frame's `uuid` produced no session and zero
  turns.
- **Antigravity.** The fork recalled the word from the source, and the source
  answered a later prompt. Whether later work in one reaches the other was not
  checked.

- Codex has `thread/revert {threadId, beforeTurnId}` (verified). Reported:
  `thread/rollback` was removed in its favor, and a fork inherits stored
  history but not approvals.
- Reported: T3 Code does not use Claude's CLI flags; it calls the SDK's fork
  with the assistant message id it recorded per Turn.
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
Session. No provider event carries a per-Turn native boundary, although both
adapters see it: the Codex turn id, and on Claude Code the `uuid` of the Turn's
last assistant frame (verified live: the message id does not work with the
CLI). Fork from an earlier Turn needs that recorded for each Turn. The ACP
client has no `session/fork` request.

## Still to probe

- Claude Code: whether its own idle compaction runs in the print mode the
  adapter uses, which decides whether an app rule would duplicate it; a fork at
  a Turn that has several assistant frames.
- Codex: which of model, sandbox and approval policy a fork inherits; whether
  the automatic compaction limit can be read.
- Antigravity: whether a fork and its source stay separate afterward.
- OpenCode: compaction and fork in a real session.
