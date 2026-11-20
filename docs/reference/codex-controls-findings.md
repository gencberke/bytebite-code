# Codex controls: question and steer evidence

Research, 2026-11-14. **Read** means source/schema; **observed** means a bounded installed CLI probe; **inferred** means a provisional implementation recommendation. This is not Sphyrna native-app, scripted-peer, real-gate or owner acceptance. Reference checkouts were reported at T3 `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41` and Orca `668089d638c0b72ddf43384696438f61b3b72193`; see [J04](journey-j04-work-control-findings.md) and [J05](journey-j05-requests-findings.md) for their behavior and limitations.

## Identity and method

**Observed:** the probe report identifies `codex-cli 0.167.0`, executable SHA-256 `030316ecfbb41f4e7946e584b0063ef333b7a36cd312ba349f2f6869e39b62cc`, matching [the pinned manifest](../../artifacts/codex/protocol-0.167.0/manifest.json). Nine decisive schema files were independently hashed against that manifest while consolidating these findings. The schema set hash in the manifest is `0d1cb4543914f199cac123b0b778f951597bb699a9461f57f80e0d4b06a91335`. The observed process used stdio app-server, experimental API enabled, ephemeral threads, a disposable empty non-Git workspace, `gpt-6-luna`, `medium`, workspace-write, on-request approval with user reviewer, no additional writable roots, sandbox network disabled, and both temporary-root exclusions. Web search, hooks, plugins, apps, multi-agent and shell snapshots were disabled; inherited MCP servers were disabled. Provider service transport still used network. Model/effort are provider-reported settings, not independent backend attestation. Account and configuration payloads remain redacted.

The coordinator retained the redacted [report](../../artifacts/codex/controls-2026-11-14/report.md), [first trace](../../artifacts/codex/controls-2026-11-14/first-wire.jsonl), [live trace](../../artifacts/codex/controls-2026-11-14/live-evidence.jsonl), passive/startup-failure records and [hash manifest](../../artifacts/codex/controls-2026-11-14/manifest.json). These artifacts are git-ignored local evidence, not checked-in fixtures; transfer or rerun is needed elsewhere. Probe scripts remain under `/tmp/sphyrna-codex-control-probe-20261114/`. The first trace lines 27–34 record the unanswered request and interrupt; the second lines 20–28, 548–560 and 577–581 record steer, Plan settings, answer and completion. The [earlier Codex findings](codex-first-provider-findings.md) and [provider spec](../specs/codex.md) describe existing implemented scope; this observation adds no verified capability to it.

## Questions

**Read:** the pinned [request schema](../../artifacts/codex/protocol-0.167.0/schema/ToolRequestUserInputParams.json) requires thread, Turn, item, blocking flag and questions; question options contain labels and descriptions, with no native option ID. [ServerRequest](../../artifacts/codex/protocol-0.167.0/schema/ServerRequest.json) and [RequestId](../../artifacts/codex/protocol-0.167.0/schema/RequestId.json) allow string or integer RPC IDs. The [response schema](../../artifacts/codex/protocol-0.167.0/schema/ToolRequestUserInputResponse.json) maps question IDs to arrays of strings. The JSON type is significant: integer `0` is not string `"0"`, and the RPC ID is distinct from the item ID. The schema itself does not establish multiselect, optionality, secure persistence or callback lifetime. Experimental API is opt-in in the [initialize schema](../../artifacts/codex/protocol-0.167.0/schema/v1/InitializeParams.json).

**Observed:** the first request was `isBlocking:false`, unanswered, and followed by a successful `turn/interrupt` acknowledgement; the process was closed immediately afterward. Neither terminal behavior nor later resolution, cancellation or asynchronous answerability was observed. The Plan attempt sent `collaborationMode: {mode:"plan", settings:{model:"gpt-6-luna", reasoning_effort:"medium"}}`; `thread/settings/updated` reported Plan and those settings. The extension is absent from the pinned [TurnStartParams](../../artifacts/codex/protocol-0.167.0/schema/v2/TurnStartParams.json) properties despite this observed effect; compatibility beyond this run is unknown.

In that Plan Turn, request integer RPC ID `0` was associated with distinct native item `call_c589f3fc3ffa4138813d721f2ff8d6cc`; both `color` and `shape` were non-secret with `isOther:true`. `color` offered `Amber` and `Blue`; `shape` offered `Circle` and `Square`. The single response was:

```json
{"id":0,"result":{"answers":{"color":{"answers":["Amber"]},"shape":{"answers":["violet-lantern"]}}}}
```

The first value was the exact offered label, the second synthetic free text. The server emitted resolution for the same thread and integer request ID, then the Turn completed and its final text reproduced `Color: Amber` and `Shape: violet-lantern`. This shows two independent answers in one request, not multiple selections to one question. A resolution notification alone is not proof of answer acceptance in a Stop/cleanup race; the [notification schema](../../artifacts/codex/protocol-0.167.0/schema/v2/ServerRequestResolvedNotification.json) carries thread and request IDs but no outcome. **Inferred:** a notification with no outcome cannot by itself establish which concurrent action closed the request.

**Inferred:** retain native RPC type and all thread/Turn/item/question identities separately from app IDs. A bounded implementation could map app option IDs to exact offered labels and an explicit Other string for a verified blocking, non-secret subset, submitting once; unsupported shapes need explicit handling. Preserve uncertainty after possible writes or racing cleanup. This is a recommendation, not an agreed product decision or proof for other models, versions or modes.

## Steering

**Read:** [TurnSteerParams](../../artifacts/codex/protocol-0.167.0/schema/v2/TurnSteerParams.json) requires `threadId`, `expectedTurnId` and input; the [response](../../artifacts/codex/protocol-0.167.0/schema/v2/TurnSteerResponse.json) carries `turnId`. These schemas do not prove model compliance or retry deduplication.

**Observed:** while a Turn was active, a prior interrupted Turn ID from a *different* thread was rejected with error `-32600`. A subsequent steer with the actual active ID returned that same ID. Only the original `turn/started` appeared for this Turn. Its final output incorporated `cerulean lantern` in item 35, but not in the final line requested. This demonstrates acceptance and partial incorporation in one example, not guaranteed compliance. Same-thread stale steering, lost acknowledgements, retries and idempotence were not tested.

**Inferred:** capture the active native thread and Turn, check the response ID, distinguish provider acceptance from model effect, and preserve the draft on rejection or uncertainty without blind retry or conversion to a new Turn. Queue/Stop ordering and owner-facing behavior remain provisional.

## Remaining boundaries

Optional or omitted answers, multiple selections within one question, duplicate labels, empty answers, null options, secret handling, async/nonblocking lifetime, Stop/answer races, lost acknowledgements and other versions/models are unverified. The probe did not exercise Sphyrna or deterministic scripted-peer integration. Those tests and the separately required real-app gates remain necessary; provider support and original peer/real capability statuses must not be advanced on this evidence alone.

The probe report records two startup configuration attempts before model work:
an empty MCP override merged inherited entries; a quoted-key override failed
parsing. Corrected process-local per-server overrides were checked before live
Turns. No global configuration changed. Owned processes were reaped and temporary
workspace/database files removed after process/handle checks. The initial passive
probe did not set a temporary log directory and there was no whole-home filesystem
monitor, so incidental provider metadata writes outside the temporary root remain
unverified. No application store or user workspace behavior is claimed.

## Installed Read only policy correction (2026-11-16)

During authorized GEN-19 native acceptance, the installed pinned Codex 0.167.0
rejected process configuration `approval_policy="untrusted"` before initialize,
with `approval_policy = "untrusted" is no longer supported; remove this setting`.
The schema/T3 reference alone did not establish executable compatibility. A
passive app-server initialize with `sandbox_mode="read-only"`,
`approval_policy="on-request"`, and `approvals_reviewer="user"` succeeded. No model
Turn was started by either startup probe. Sphyrna's fixed Read only mapping is
therefore read-only/on-request; there is no fallback after a rejected policy.
Assembled model-flow results belong in the GEN-19 mode extension record in
[the active plan](../archive/claude-engine-2026-11-20.md#provider-mode-extension-2026-11-16).
