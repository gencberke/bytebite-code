# Claude Code protocol findings

Investigation E6, 2026-11-14. Recommendation is a **provisional** native CLI
adapter with an external scripted peer, preserving Sphyrna's engine and process
ownership. The stream/control seam is version-sensitive and not yet proven for
interactive approvals, questions, Stop or resume. This is evidence and a peer
proposal, not an implementation or approval of the provider spec.

**Observed** means run in this investigation; **read** means source inspection;
**inferred** means a conclusion, recommendation or unknown. The Sphyrna source
baseline is `0b2c1e79371260b101d9bf5bf71d806b987c17e9`. T3 Code
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41` and Orca
`668089d638c0b72ddf43384696438f61b3b72193` matched their pins and were clean on
inspection. T3 paths below are relative to that checkout; no reference code was
built or edited. One passive `claude --version` lookup was inadvertently run with
T3 as the working directory; both reference checkouts remained clean afterwards.
No authentication secret was read, no configuration changed, and no provider was
installed or signed in.

## Sources and supported paths

- **Read:** [Anthropic's Agent SDK overview](https://code.claude.com/docs/en/agent-sdk/overview)
  and [programmatic CLI guide](https://code.claude.com/docs/en/headless),
  retrieved 2026-11-14, describe TypeScript/Python Agent SDKs that run the Claude
  Code binary and a documented `claude -p` subprocess path for other languages.
  CLI stdout supports text, JSON and newline-delimited `stream-json`; the SDK
  offers interactive callbacks. The TypeScript SDK needs a JavaScript runtime;
  the Python SDK needs Python. **Inferred:** a prebuilt native `claude` binary
  need not add Node for the host, but executable packaging varies by installation;
  this investigation did not establish every installer layout.
- **Read:** Anthropic's [TypeScript SDK reference](https://code.claude.com/docs/en/agent-sdk/typescript),
  retrieved 2026-11-14, documents SDK message/types, `interrupt()` and a direct
  control request's `cancel_queued` capability. The CLI guide documents streaming
  output and input options. **Inferred:** these sources do not establish a complete,
  stable, versioned standalone specification for every raw approval/control frame.
  A direct Rust control implementation needs versioned evidence and compatibility
  tests; passing `--output-format stream-json` alone is not interactive parity.
- **Read:** Anthropic's Python SDK at commit
  [`32e96114c1a5fea0fa794ce48ff04f96553d871f`](https://github.com/anthropics/claude-agent-sdk-python/tree/32e96114c1a5fea0fa794ce48ff04f96553d871f),
  resolved and inspected 2026-11-14, contains concrete control envelopes in
  [`_internal/query.py`](https://github.com/anthropics/claude-agent-sdk-python/blob/32e96114c1a5fea0fa794ce48ff04f96553d871f/src/claude_agent_sdk/_internal/query.py)
  and examples in
  [`tests/test_tool_callbacks.py`](https://github.com/anthropics/claude-agent-sdk-python/blob/32e96114c1a5fea0fa794ce48ff04f96553d871f/tests/test_tool_callbacks.py).
  This is pinned SDK implementation evidence, not a promise that installed CLI
  2.1.311 accepts every current SDK frame.
- **Read:** T3 `apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts`
  imports `@anthropic-ai/claude-agent-sdk`, spawns the executable for the SDK,
  requests partial messages, handles tool callbacks, controls, resume, fork and
  native results. `apps/server/src/provider/ClaudeProvider.ts` probes SDK
  initialization and `ClaudeModelCatalog.ts` merges provider-reported models
  with its manifest. **Inferred:** T3 is evidence for SDK behavior, not proof of
  a fully supported direct-control wire contract in Rust.
- **Read:** [Engine reuse findings](engine-reuse-findings.md) surveys Harness
  Bridge at its documented snapshot, `claude-codes` at
  `e4223edcf8daf8ca28ba0b8d85473425ee72618a`, and AionCore at
  `503a87199eb978790ca77675b39c84b241535bf3`. The first supplies a native protocol
  state-machine reference and passive auth command, the second candidate wire
  types, and the third parser/request examples. It records tested limits,
  versions, licenses and why none is a complete Sphyrna interactive provider.
  Any actual code adaptation must settle licensing and update third-party notices.
- **Read:** The same reuse findings describe ACP via the official ACP Rust SDK
  and separate Claude ACP adapter, with a second adapter/runtime release boundary
  and Node or bundled-runtime requirements. **Inferred:** ACP is an alternative,
  not evidence that approvals, resume, options or Claude parity work here.
- **Read:** The Agent SDK overview states that, absent prior approval, third-party
  developers may not offer claude.ai login or rate limits for their products.
  **Inferred:** the applicability to this personal app controlling an existing
  local CLI/account has not been determined; do not infer a legal conclusion from
  T3's account setup or treat this finding as a new local investigation gate.

## Installed version and bounded observation

- **Observed:** `/opt/homebrew/bin/claude --version` returned `2.1.311 (Claude
  Code)`. `claude --help`, `claude auth --help` and `claude auth status --help`
  described `--input-format stream-json`, `--output-format stream-json`,
  `--include-partial-messages`, `--model`, `--effort`, `--resume`,
  `--fork-session`, `--permission-mode`, `--permission-prompts`, `--tools`,
  `--safe-mode`, `--no-session-persistence` and `auth status --json`. Help is
  not an observation of the side effects or result of `auth status`.
- **Read:** Help says `--bare` avoids hooks and configuration discovery but also
  does not read OAuth/keychain auth; `--safe-mode` disables customizations while
  retaining normal auth. Noninteractive `-p` skips workspace trust. A general
  adapter must explicitly choose configuration and verify effective policy; a
  safe-mode research probe is not a production policy.
- **Observed:** One authorized inference ran from a fresh temporary directory,
  using existing authentication and the exact command below. The directory was
  removed at the end. The arguments request no tools, MCP, permission host or
  session persistence; no tool/file effects, resume or approvals were tested.

  ```text
  claude -p 'Reply with exactly the word OK.' --model claude-haiku-5-5 --effort medium --output-format stream-json --verbose --include-partial-messages --safe-mode --strict-mcp-config --tools '' --permission-prompts none --no-session-persistence
  ```

- **Observed:** Exit 0 in 2.42 s, no stderr, 11 newline-delimited JSON frames:
  `system/init`, `system/status`, `stream_event/message_start`,
  `stream_event/content_block_start`, `stream_event/content_block_delta`
  (`text_delta`), `assistant`, `stream_event/content_block_stop`,
  `stream_event/message_delta`, `stream_event/message_stop`, `rate_limit_event`,
  and `result/success`. Init and assistant model were `claude-haiku-5-5`;
  init reported zero tools and MCP servers. Result had `is_error: false`,
  `stop_reason: end_turn`, text `OK`, `usage` and a `modelUsage` entry for that
  model. The reported init `permissionMode` was `auto`; no permission flag was
  supplied. Effective effort was not exposed in the retained, redacted fields;
  only requested `medium` is known. No account identifiers, tokens, session IDs
  or raw message payloads were retained.
- **Observed:** the child exited and no member of its original process group
  remained immediately afterward. **Inferred:** this narrow check does not prove
  removal of reparented or new-session descendants, nor Sphyrna's macOS
  coalition cleanup. The one result proves neither authentication-check semantics
  nor compatibility beyond the command and installed version recorded above.

## Read control-wire shapes

- **Read:** In the pinned Python SDK `src/claude_agent_sdk/_internal/query.py`,
  streaming mode sends a newline-terminated `control_request` with an outer
  `request_id` and nested `request.subtype`, including `initialize` and
  `interrupt`. It correlates `control_response.response.request_id`; a success
  has `response.subtype: success` and a nested `response` payload, while an
  error has `response.subtype: error` and an error. The SDK's
  `src/claude_agent_sdk/_internal/transport/subprocess_cli.py` sends
  `--input-format stream-json` and keeps stdin/stdout piped.
- **Read:** That SDK's test requests and handler represent a native tool prompt
  as `control_request` with `request.subtype: can_use_tool`, `tool_name`,
  `input`, `permission_suggestions` and optionally `tool_use_id`. The host's
  success payload carries `behavior: allow` plus `updatedInput` (the SDK uses
  original input if none was supplied), or `behavior: deny` plus `message`;
  optional `updatedPermissions` can change rules. A
  `control_cancel_request` identifies the withdrawn `request_id`; the SDK
  cancels the handler and sends no late answer. `request_id` and `tool_use_id`
  are different identifiers and must not be conflated.
- **Inferred:** These shapes are suitable starting fixtures for the proposed
  external peer, not observations of approval or interrupt traffic from CLI
  2.1.311. Verify callback activation, exact framing, terminal/receipt ordering
  and cancellation with controlled installed-version evidence before calling
  the adapter compatible.

## Operation comparison and semantics

| Boundary operation | Codex in Sphyrna | Claude evidence / limit |
| --- | --- | --- |
| Start, workspace, model | **Read:** `crates/sphyrna-codex/README.md`: app-server stdio, policy verified, one runtime per Turn. | **Read:** SDK `cwd` and `model`, and CLI working directory/`--model`; **observed:** requested model was reported by init and assistant in the one probe. Effective enforcement of workspace and requested effort remain unverified. |
| Text, work and terminal | **Read:** Codex emits item/delta and Turn terminal events; completed content is persisted by Sphyrna. | **Observed:** text delta, complete assistant and success result in the sequence above. **Read:** [streaming output](https://code.claude.com/docs/en/agent-sdk/streaming-output) and T3 adapter map tool use/results too; result subtype and `is_error` must both be interpreted. De-duplicate partial and complete messages. Tool events were not observed here. |
| Approval / question | **Read:** Codex adapter retains native request IDs and response variants; answer selection, pipe submission, native resolution and operation outcome are separate. | **Read:** [user-input](https://code.claude.com/docs/en/agent-sdk/user-input) gives `canUseTool` allow with `updatedInput` or deny with message. `AskUserQuestion` is a distinct tool: return original questions plus answers keyed by question text, with labels, multiple selections or free text. T3 keys pending requests to native tool-use ID and cancels when callback signal withdraws. **Inferred:** direct wire envelopes, exact answer lifetime and delivery confirmation remain unobserved. |
| Permission policy | **Read:** existing Codex mode is workspace-write/on-request with user approval and explicit verified policy. D-7 requires equivalent provider enforcement before sharing labels. | **Read:** [permission modes](https://code.claude.com/docs/en/permission-modes) distinguish manual/SDK `default`, `acceptEdits`, `plan`, `auto`, `dontAsk` and `bypassPermissions`; allow/deny/ask rules and hooks change evaluation. `acceptEdits` automatically covers edits and common filesystem commands, `dontAsk` denies prompts, and `auto` uses a classifier. T3 maps its own policy in `ClaudeAdapterV2.ts` around `permissionModeForClaudeRuntimePolicy`. **Inferred:** none proves equivalence to Codex's sandbox and network boundaries; the probe's `auto` result makes implicit defaults especially unsuitable. |
| Approval scope | **Read:** Codex options have provider-specific scope and session approval is conservatively labelled for the Turn under one-runtime-per-Turn. | **Read:** [SDK types](https://code.claude.com/docs/en/agent-sdk/typescript) list `session`, `cliArg`, `userSettings`, `projectSettings`, `localSettings` destinations; [user-input](https://code.claude.com/docs/en/agent-sdk/user-input) says a local-settings suggestion writes a file. **Inferred:** avoid silently persisting permissions; exact accepted options and lifetime need spec and native verification. |
| Stop | **Read:** Codex interrupt is a request; terminal evidence and owned-process cleanup finish the Turn. | **Read:** SDK `interrupt()` has a receipt on supported CLIs; a direct `interrupt` may request `cancel_queued` if advertised, and receipt is not terminal. `-p` SIGTERM leaves the Turn unfinished, while documented SIGINT/SDK interrupt ends it ([headless](https://code.claude.com/docs/en/headless), [SDK reference](https://code.claude.com/docs/en/agent-sdk/typescript)). T3 interrupts its active query and closes it. **Inferred:** exact raw wire frames, races and effective descendant cleanup require tests. |
| Resume / missing | **Read:** Codex stores confirmed conversation reference, resumes explicitly with same instance/workspace/policy and never creates a fresh replacement if missing. | **Read:** [sessions](https://code.claude.com/docs/en/agent-sdk/sessions) and CLI `--resume` use a session ID; no-session-persistence cannot resume. T3 refuses an empty transcript and delegates unreadable/missing transcript behavior to the CLI. **Inferred:** actual missing-ID behavior, identity confirmation and policy verification need installed-version tests; never infer successful native resume from a supplied ID. |
| Rewind / fork / steer | **Read:** Codex schema exposes revert/fork/steer; this app does not yet offer them as real capabilities. | **Read:** SDK reference offers `resumeSessionAt` with `resumeDropsTurn` guard and `forkSession(upToMessageId)`. T3 stores a resume head for rollback and sends priority-now input for active steering, refusing a steer that races the terminal. **Inferred:** their exact direct CLI availability/behavior, retained conversation and workspace coherence are unverified. `rewindFiles()` is not conversation rollback and misses most Bash and subagent effects ([file checkpointing](https://code.claude.com/docs/en/agent-sdk/file-checkpointing)). C3 remains gated. |
| Check / catalog | **Read:** Codex setup does passive version/initialize/account/model reads without starting a Turn, documented in its README. | **Observed:** help exposes `auth status --json`; status itself was not run. **Read:** T3 `ClaudeProvider.ts` initializes an SDK query for account/models without a prompt, but a provider session can load hooks/MCP; this is not automatically P4-safe. SDK `supportedModels()` returns model info including supported effort when available, while T3 also uses a refreshable manifest. **Inferred:** prove passive status and model-discovery side effects separately; return unknown on failed checks and do not substitute a stale list for current access. |
| Usage | **Read:** Codex reports token usage where available. | **Observed:** Claude success had `usage` and `modelUsage`. **Read:** [usage guide](https://code.claude.com/docs/en/agent-sdk/cost-tracking) says result `usage` excludes subagent activity and `modelUsage` includes it; both success and error results can be incomplete, cost is estimated, and streamed multi-Turn accounting is cumulative. **Inferred:** display unavailable when not reported and do not sum repeated cumulative values. |
| Ownership | **Read:** `crates/sphyrna-codex/src/runtime_job.rs` and README use a per-store launchd job/coalition, durable ownership record and identity-checked cleanup before terminal. | **Inferred:** the same kernel ownership mechanism may contain a Claude process and its fork/exec descendants if launched through it, but module names/launcher packaging and escaped-process behavior need refactoring and real-process tests. This investigation did not establish unchanged reuse. |

## Recommended adapter and scripted-peer proposal

- **Inferred:** Keep the engine, storage, provider trait and current ownership
  guarantees. Start with version-scoped CLI streaming in a dedicated provider
  adapter; isolate wire parsing and request IDs from the engine, retain complete
  native context for answers, and preserve the app's existing no-replay and
  cleanup-before-terminal invariants. Compare direct control against a small
  SDK bridge and ACP if the missing wire semantics would require rebuilding a
  large unstable SDK (D-1). Do not claim that the path is ready for release yet.
- **Read:** `crates/sphyrna-provider/src/lib.rs` offers start, inspect, interrupt,
  answer and reaping; its present `ProviderEvent` has no structured question,
  capability registry, checkpoint or rollback action. **Inferred:** the peer
  must exercise the real adapter through the process boundary; any missing
  contract extension belongs to the single engine/contract owner.
- **Inferred:** A deterministic external `sphyrna-scripted-claude` should accept
  the same version-appropriate launch args and stdin/stdout framing as the chosen
  adapter. Scripts should cover: fragmented JSON lines and stderr separation;
  init/model/cwd mismatch; partial and complete text without duplication; tool
  call and result; approval/question with correlated IDs, allow/deny and
  withdrawal; Stop before/during prompt, acknowledgement then terminal and late
  output; process exit without terminal; resumable ID, missing/mismatched ID and
  no replacement conversation; stale or malformed messages; bounded output and
  descendant cleanup. Exercise failed writes and response/Stop races so a local
  click cannot be mistaken for provider delivery.
- **Inferred:** Populate exact control envelopes only from installed-version
  captures or pinned wire types, and document which are not official protocol
  guarantees. A peer passing its own invented messages cannot establish live
  compatibility. Separately prove that checks never start MCP/hooks/login, and
  conduct approved, disposable live gates with actual tool effects, permission
  enforcement, approvals, Stop, resume and process cleanup.

## Open decisions and residuals

- **Inferred:** Recommend a provisional native path, with SDK bridge or ACP as
  fallback if version maintenance or missing controls violate D-1. Reversal
  swaps the adapter behind the same engine boundary; the process/contract tests
  should remain valid. Wire format stability and dependency/license cost remain
  to be assessed before implementation.
- **Inferred:** Recommend expose Claude-native permission modes if no fully
  equivalent cross-provider policy can be proved; alternative shared labels are
  acceptable only once sandbox, network, rule, hook and approval behavior match.
  Verify the effective mode rather than relying on a name or default.
- **Inferred:** Choose a P4-safe instance/auth/catalog design after separately
  measuring `auth status` and provider model discovery side effects. Alternative
  a clearly stale manifest keeps offline context but cannot guarantee new models
  or account access. No credentials or global settings need to be changed here.
- **Inferred:** Claude rollback via a resume head and native fork are candidates,
  not accepted exact Revert. Keep the C3 cost/provider/recovery gate and assess
  partial failure before offering it. All owner-facing choices remain reversible
  through a provider capability/spec change.
