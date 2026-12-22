# Antigravity protocol findings

Investigation recorded 2026-11-30 for [GEN-287](https://linear.app/gencberke/issue/GEN-287), the Antigravity provider package. It
chooses how the engine drives Antigravity and records what that interface can
and cannot do. The [Antigravity adapter spec](../specs/antigravity.md) turns the
recommendation into behavior; this file is evidence, not an implementation.

**Recommendation:** drive the user's installed `agy` executable through its
Agent Client Protocol server (`agy acp`, JSON-RPC 2.0 over stdio). Split the
work into a provider-neutral ACP client and a thin Antigravity adapter on top,
so OpenCode (D-9) and generic ACP agents (inventory P9) can reuse the client
later. Do not use `agy --print` stream-JSON: it has no observed approval
channel.

Every finding carries one of three labels:

- **Read:** stated in a document or source file named next to it.
- **Observed:** run locally in this investigation, as described.
- **Assumed:** a conclusion not yet backed by a run.

## Baselines

- Installed Antigravity CLI: `~/.local/bin/agy`, version `1.5.20` (observed with
  `agy --version`), signed in with a personal Google account on the Google AI
  Pro tier (observed in `session/new` `_meta.antigravity.tier`).
- T3 Code at the pinned `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, read only:
  `docs/user/providers-antigravity.md`,
  `apps/server/src/orchestration-v2/Adapters/AntigravityAdapterV2.ts`,
  `apps/server/src/provider/acp/AntigravityAcpSupport.ts`,
  `AntigravityProtocol.ts`, `AntigravityTurnOutcome.ts`.
- Probes ran from a throwaway Python client against `agy acp` in an empty
  `/tmp` workspace, with Gemini 3.8 Flash at low thinking (owner approved the
  live probe on 2026-11-30). The probe scripts are not kept.

## Interfaces the CLI offers

| Interface | What it is | Verdict |
| --- | --- | --- |
| `agy acp` | ACP stdio server (`--stdio` is the default transport). Flags include `--dangerously-skip-permissions`, `--sandbox`, `--add-dir`, `--gemini-dir`, `--app-data-dir`, `--process-per-session`, `--disable-telemetry`, `--login`. | **Use.** Observed below. |
| `agy -p --input-format stream-json --output-format stream-json` | One NDJSON message per line, a Turn per message, like Claude Code's print mode. | Not used. Help lists no approval or control channel, only `--dangerously-skip-permissions` and `--mode` (Read, `agy --help`). |
| `agy models` | Prints `id<TAB>name` per model and thinking level after `Fetching available models...`; took 2 s and opened no session (Observed). | **Use for checks:** it proves sign-in and lists the catalog without creating a conversation. |
| `agy conversations` | Lists, cleans and compacts saved conversations. | Not needed: ACP loads conversations. |

## Handshake (Observed)

- `initialize` with protocol version 1 returns protocol version 1,
  `agentInfo {name: "Antigravity ACP Server", version: "1.5.20"}`, and:
  - `loadSession: true`; `sessionCapabilities` with `resume`, `close`, `load`,
    `list`, `additionalDirectories` (each also repeated in snake_case);
  - `promptCapabilities {image: true, audio: false, embeddedContext: true}`;
  - `auth.logout`, and `_meta.antigravity {tier: true, systemPrompt.append: true}`;
  - four `authMethods`: `oauth-personal`, `oauth-business`, `gemini-api-key`,
    `agent-platform`.
- `session/new {cwd, mcpServers: []}` succeeded **without an `authenticate`
  call**: the ACP server reuses the sign-in the user already made in the CLI.
  This matches D-10 (the user signs in; ByteBite Code detects it). T3 Code manages
  its own runtime and sign-in instead (Read, T3 user doc), which is P5, Later.
- The `session/new` result carries the session id, `models`
  (`availableModels`, `currentModelId`), `modes` and `configOptions`:
  - `model`: 11 base models in this account, including Gemini 4 variants,
    Gemini 3.8 Flash, Claude Opus 5.5, Claude Sonnet 5.5 and GPT-OSS 120B;
  - `thought_level`: `low`, `medium`, `high`, `xhigh`; the set narrows to the
    levels the selected model supports (Flash reported no `xhigh`);
  - `mode`: `default` (asks before edits and commands), `accept-edits`, `auto`
    (approves edits and safe commands, asks before irreversible actions), `plan`.
- `models.availableModels` repeats each model per thinking level
  (`gemini-4-neon-high`). `configOptions` separates model and thinking level,
  the shape T3 Code uses since runtime 1.4 (Read, `AntigravityAcpSupport.ts`).

## Turn (Observed)

- `session/set_config_option {configId, value}` changed model, thinking level
  and mode on a live session and answered with the full option list, followed
  by a `config_option_update` notification. No restart is needed.
- Updates seen during a Turn: `available_commands_update` (slash commands such
  as `goal`, `compact`, `plan`, `browser`, `teamwork`), `usage_update {used,
  size}` (context window: 1,048,576 tokens), `session_info_update {title}`,
  `tool_call`, `tool_call_update`, `agent_message_chunk`. A reasoning stream
  (`agent_thought_chunk`) and `plan` were not exercised.
- Tool calls carry the standard ACP fields (`toolCallId`, `status`, `kind`,
  `title`, `locations`, `rawInput`, `rawOutput`, `content`) plus non-standard
  `name` and `args` (`write_file`, `run_command`). A completed edit carries a
  `diff` content block with `path` and `newText`.
- The prompt result is `{stopReason, usage {inputTokens, outputTokens,
  cachedReadTokens, cachedWriteTokens, thoughtTokens, totalTokens}}`.
  A two-tool Turn finished in 4.6 s.
- **Observed** in the December 16 AL1 real CLI trace (GEN-318). One result
  had 2,334 input, 8,920 cache reads and 34 output including 28 thoughts.
  Its `totalTokens` was 11,288. All three results followed this convention.

## Approvals and questions

- **Observed:** in `default` mode a file write and a shell command each sent
  `session/request_permission` with the tool call (including the diff for the
  write) and two options: `allow` (`allow_once`) and `deny` (`reject_once`).
  Answering `allow` ran the write; `hello.txt` held `hi`.
- **Observed:** request ids from the agent are strings (`"1"`, `"2"`), not
  numbers. The client must echo them unchanged.
- **Observed:** in `auto` mode the shell command `sleep 15 && …` ran without a
  permission request.
- **Read (T3):** a request whose `toolCallId` starts with `interaction_` is a
  question with fixed choices, not an approval; the answer is the chosen
  `optionId`. Allow-always options may carry an `agy.security.warning` in
  `_meta`. **Not observed** with 1.5.20, which asks as described next.
- **Observed (live acceptance, Gemini 4 Hydrogen at low thinking):** the agent
  asks with its `ask_question` tool. The tool call goes `in_progress`, then
  `pending`. What follows depends on `clientCapabilities.elicitation.form` in
  `initialize`:
  - Without it, the agent writes the question and its numbered options into
    the chat (`Which color?`, `- [1] Amber`, `- [2] Blue`) and ends the Turn
    with `end_turn`. The binary's own message for this is "asking in chat
    instead".
  - With it, the agent sends the request `elicitation/create` (string id) with
    `{sessionId, toolCallId, mode: "form", message: "The agent has 2
    questions.", requestedSchema}`. Each question is a property: single choice
    is `{type: "string", title, oneOf: [{const: "1", title: "Amber"}, …]}`,
    multiple choice is `{type: "array", title, items: {anyOf: [{const, title},
    …]}}`, and each has a companion `q<n>_other` `{type: "string", title:
    "Other"}` for a free-form answer. The schema lists no `required` fields.
  - The response `{action: "accept", content: {q1: "2", q2: ["1"]}}` completed
    the tool call and the agent replied with the chosen answers ("Blue,
    Small"). `decline` and `cancel` are the other actions.
- **Observed:** in `default` mode a file write into a workspace under the
  process's temporary directory (`TMPDIR`) ran with no permission request. The
  same prompt in a workspace under `/private/tmp`, outside `TMPDIR`, asked
  first. The mode's own description is "Ask before edits and commands, per
  your permission settings".

## Stop (Observed)

- Stop while an approval was pending: `session/cancel` then answering the
  request with `{outcome: "cancelled"}`. The tool call failed with a
  "user denied permission" output and the prompt returned
  `stopReason: "cancelled"` within 3 s.
- Stop while a command ran: `session/cancel` 3 s into `sleep 15 && echo slept
  > slept.txt`. The tool call failed, the prompt returned `cancelled` 1.8 s
  after the cancel, and `slept.txt` did not exist 20 s later, so the command
  was killed.

## Continuation (Observed)

- A fresh `agy acp` process accepted `session/load {sessionId, cwd,
  mcpServers}` for the earlier session in 1.2 s. It replayed the history as
  `user_message_chunk`, `tool_call` and `agent_message_chunk` updates before
  answering. A follow-up asking what was created earlier answered correctly,
  so the native context survived the process restart.
- After `session/load` the session reported the account's default model and
  thinking level again, not the ones set before the restart (observed in live
  acceptance). Settings must be applied again after every load.
- `session/resume` (advertised) was not tried. The replay from `load` must not
  be written as new history (Assumed: the adapter drops updates that arrive
  before the load result).

## Limits and risks

- **No rewind:** Antigravity cannot roll back its conversation (Read, T3 user
  doc). Rollback and fork stay unavailable.
- **No steering:** ACP has no message for adding input to a running prompt.
- **Errors ending as `end_turn`:** T3 Code reads the native session log
  (SQLite under the agent's Gemini home) to detect Turns that ended on an
  upstream error such as `QUOTA_EXHAUSTED` (Read, `AntigravityTurnOutcome.ts`).
  Not observed here. The adapter must at least surface a Turn with no output.
- **Version drift:** T3 gates behavior on exact runtime versions (1.4.2–1.4.5
  rewrote a workspace skill file; 1.5.1 opened non-Gemini models to every
  client). Treat 1.5.20 as the observed floor and re-run these probes when
  raising it.
- **Workspace side effects:** T3 reports empty `.gemini/skills` and
  `.agents/skills` folders created on session start with its managed runtime
  (Read). With the user's `agy` 1.5.20 the probe workspace held only the file
  the Turn wrote (Observed).
- **Sign-out:** the error `session/new` returns without a sign-in was not
  observed.
