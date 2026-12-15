# Engine reuse findings

Owner-requested investigation, 2026-11-13. Keep ByteBite Code's accepted application engine and use existing code primarily to build the missing Claude adapter. Harness Bridge supplies useful native setup and continuation logic; `claude-codes` supplies wire types; AionCore supplies parser, interaction and fixture references. Arky is unsuitable as the replacement previously suggested in the initial web survey.

These are reuse recommendations, not accepted architecture or dependency decisions. The current contracts and domain specs remain authoritative. A percentage of the whole engine would be misleading: provider transport, application history, process ownership and future Git operations have different boundaries.

## Sources and versions

| Source | Inspected version |
| --- | --- |
| ByteBite Code | `eb2881137f8ddc165c1435f952f896451b7ca773`, clean before this documentation change |
| Harness Bridge | Sibling working tree based on `37f9c59059703ce5a0eb49a127d248a99c0c916d`, with existing uncommitted changes; the tested snapshot includes those changes |
| [rust-code-agent-sdks](https://github.com/meawoppl/rust-code-agent-sdks/tree/e4223edcf8daf8ca28ba0b8d85473425ee72618a) | `e4223edcf8daf8ca28ba0b8d85473425ee72618a` |
| [AionCore](https://github.com/iOfficeAI/AionCore/tree/503a87199eb978790ca77675b39c84b241535bf3) | `503a87199eb978790ca77675b39c84b241535bf3` |
| [Arky](https://github.com/compozy/arky/tree/663faa3b4176ccf130f287c2f74906da13144b8a) | `663faa3b4176ccf130f287c2f74906da13144b8a` |
| [Vibe Kanban](https://github.com/BloopAI/vibe-kanban/tree/5f06193ef687556461589a0df89e76b111437768) | `5f06193ef687556461589a0df89e76b111437768` |
| T3 Code | Existing read-only checkout at the agreed pin `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41` |
| [Official ACP Rust SDK](https://github.com/agentclientprotocol/rust-sdk/tree/91d368ad8b6761f314da9095c4a030d365c079a9) | `91d368ad8b6761f314da9095c4a030d365c079a9`, 5.2.0 |
| [Claude ACP adapter](https://github.com/agentclientprotocol/claude-agent-acp/tree/4804917a6fa7050490d1d62c6689e78c231c752a) | `4804917a6fa7050490d1d62c6689e78c231c752a`, 0.106.0 |

Installed CLI observations: Claude `2.1.311`, Codex `0.167.0`. Version reading and Codex schema generation made no inference calls. External sources were cloned into disposable `/tmp/sphyrna-reuse-20261113-*` directories; user source checkouts were not modified.

Harness Bridge's inspected `drivers/claude.rs`, `drivers/codex.rs`, `drivers/acp.rs` and `worker.rs` matched the test snapshot at the end. Their SHA-256 hashes respectively were `da5eb5ecec70c95a4fadfefe0b928b1a7e4ed3b4ce2ef759b4ab2e19e31978b1`, `8b6028845d56532576c1d56b2cbe759e9080397263ae04ed79170b82aa53721f`, `7fab3b29c33a4355d4b2b72e5ca2f736f787f125d6c86c4262590c9829d7b18f`, and `3c6f3bf805870ca8857bfff85a9baee8ee5a0e21024b764c5027e064fad6f7ff`.

## Reuse by responsibility

| Responsibility | Useful source | Amount and integration boundary |
| --- | --- | --- |
| Native Claude setup, model verification, explicit continuation and prompt checkpoint | Harness Bridge native Claude driver and lifecycle | Adapt its setup and protocol state transitions into a ByteBite Code provider; replace the worker permission policy and event output. Not a complete Claude UI adapter. |
| Claude wire messages, approvals, question answers and interrupts | `claude-codes`, types-only | Candidate dependency for serialization and deserialization. ByteBite Code still owns request correlation, answer lifetime, native identity and terminal semantics. |
| Claude partial messages, reasoning, tools and control examples | AionCore Claude adapter/control code and tests | Adapt selected parsing/control behavior and fixture cases. The parser is private; this is source adaptation, not an independently exported library. |
| Existing Codex adapter | ByteBite Code | Retain the accepted runtime, approval mapping and recovery. `codex-codes` DTOs are optional after 0.167.0 compatibility checks; adopting its full client adds no established benefit. |
| Future delegated work | Harness Bridge job/continuation/delivery machinery | Substantial job-level implementation and tests are available. ByteBite Code must own child Session identity, parent linkage, UI projection and delivery admission. The current bridge is not already a Session-tree backend. |
| Future worktree operations | Vibe Kanban | Reference or adapt selected path, creation and metadata handling after a spec. Its worktree crate pulls unrelated infrastructure and has destructive repair behavior. |
| Future checkpoints, diff attribution and revert | T3 Code | Port behavior and acceptance cases: hidden refs, settlement after capture, workspace isolation and coordinated provider rollback. No TypeScript backend dependency. |
| Future generic ACP providers | Official ACP Rust SDK | Use for the explicitly agreed ACP track. It can supply protocol connections and dispatch, not ByteBite Code's application state or provider parity. |

## Harness Bridge

The source paths in this section are relative to the inspected Harness Bridge checkout.

The useful boundary is explicit: `NativeProtocol` (`crates/hb-adapters/src/drivers/mod.rs`) is a pure state machine; the runner owns I/O and processes. `begin`, `feed`, `accept_checkpoint`, `interrupt` and `steer` return native outbound messages and worker events. This permits adapting protocol logic while retaining ByteBite Code's existing runtime owner.

The Claude driver (`crates/hb-adapters/src/drivers/claude.rs`) validates UUIDs, uses `--resume` for an explicit stored native identity, verifies emitted Session and user-message identities, checks model selection, and gates prompt submission on a durably accepted checkpoint. `Lifecycle` (`crates/hb-adapters/src/workers.rs`) supplies the passive `auth status --json` command and interpretation; `resolve_binary` (`crates/hb-adapters/src/resolve.rs`) resolves installed executables without a shell. These are the strongest immediate reuse candidates. Its verified Claude worker version is the installed `2.1.311`.

Worker policy and event shape prevent direct use as ByteBite Code's interactive adapter:

- Claude `control_request` immediately denies `can_use_tool`; no user answer command exists.
- Codex server requests automatically decline command/file approvals, grant no permissions and supply empty user answers.
- `WorkerEvent` has progress/final report events but no rich Item/Request vocabulary. Claude progress retains only the final 2,048 characters of assistant text; stream events update activity tracking instead of providing UI deltas. Tool IDs are tracked for liveness, not projected as timeline Items.
- The worker command disables MCP and delegation-related tools and imposes role-specific restrictions. These are delegated-worker choices, not the settled policy of a general ByteBite Code Session.

Consequently a wrapper translating existing worker events cannot recover the missing timeline or interactive requests. The useful work is adapting the native protocol and adding the ByteBite Code event/answer seam. Keep the bridge's current public worker contract unchanged unless its own product needs that extension.

For M2, `hb-core::Store` (`crates/hb-core/src/store/mod.rs`), job/session/delivery records, explicit followups and request replay provide substantial existing delegation behavior. They do not replace ByteBite Code's Project/Session/Turn/Item store. Reusing the standalone bridge through MCP would expose jobs/results; displaying those as first-class child Sessions needs an app-owned mapping. The bridge's host hooks, delivery wakeups, retention and worker permission defaults must not be inherited without that design. Its documented configuration-race and parent-scope limits also remain limits; see `docs/mimari.md`, section 13.

## Rust wire SDKs

Both crates support `default-features = false, features = ["types"]`. This excludes their process clients. Normal dependencies are serde, serde_json and thiserror; Claude additionally uses chrono and uuid. The inspected repository is Apache-2.0.

For Claude, useful surfaces include `ClaudeInput`, `ClaudeOutput`, content blocks, `ResultMessage`, `ControlRequest`, `ControlCancelRequest`, `ToolPermissionRequest`, `ControlResponse`, `PermissionResult` and `tool_inputs::AskUserQuestionInput`. The [control module](https://github.com/meawoppl/rust-code-agent-sdks/blob/e4223edcf8daf8ca28ba0b8d85473425ee72618a/claude-codes/src/io/control.rs#L219) preserves native request identifiers; question answers preserve original input and use the question text as the answer key. Interrupt encoding is also provided.

Do not inherit the convenience clients' continuation or lifecycle guarantees. The [Claude async client](https://github.com/meawoppl/rust-code-agent-sdks/blob/e4223edcf8daf8ca28ba0b8d85473425ee72618a/claude-codes/src/client_async.rs#L243) records assistant/result message UUIDs as its Session UUID, prepopulates a requested resume ID without verifying emitted identity, and ends convenience queries at the first Result. Its borrowed response stream also prevents calling other mutable client methods while that stream is active. ByteBite Code needs its own read/write loop and correlation.

The [Codex message types](https://github.com/meawoppl/rust-code-agent-sdks/blob/e4223edcf8daf8ca28ba0b8d85473425ee72618a/codex-codes/src/messages.rs#L377) cover native approvals, user questions, MCP elicitation and unknown raw methods. Its full client buffers notifications/server requests while a sequential RPC waits; it does not supply application Turn settlement or exact native-resume validation. Both clients own only the immediate child lifetime.

The SDK's claimed test baselines are Claude `2.1.322` and Codex `0.167.2`, different from the installed versions. Types are an adoption candidate, not a verified replacement for current wire handling. Validate selected DTOs against installed-version captures and ByteBite Code's external peers before adopting them. Prefer adapting HB's small passive auth command over enabling an SDK auth feature that also pulls PTY/login machinery.

## AionCore

The native implementation is used in production composition: [application services](https://github.com/iOfficeAI/AionCore/blob/503a87199eb978790ca77675b39c84b241535bf3/crates/aionui-app/src/services.rs#L348) install `RealSpawner`, and the [factory](https://github.com/iOfficeAI/AionCore/blob/503a87199eb978790ca77675b39c84b241535bf3/crates/aionui-ai-agent/src/factory/acp.rs#L106) routes Claude/Codex to `build_session_instance`. Comments claiming no production caller are stale.

The useful source is [`adapter/claude.rs`](https://github.com/iOfficeAI/AionCore/blob/503a87199eb978790ca77675b39c84b241535bf3/crates/aionui-session/src/adapter/claude.rs#L207): incremental framing, partial text/reasoning deduplication, tool lifecycle and malformed/truncated frame handling. [`claude_conn.rs`](https://github.com/iOfficeAI/AionCore/blob/503a87199eb978790ca77675b39c84b241535bf3/crates/aionui-session/src/backend/claude_conn.rs#L1490) supplies control-response builders, native pending-request correlation, question answers, withdrawals and interrupts. Native permission requests and AskUserQuestion are distinct. These examples fill gaps HB intentionally omits.

The parser is not publicly exported. Its production code is roughly 1,515 lines, while selected control slices are roughly 200–300 lines; these are source sizes, not proposed copy counts or implementation estimates. The full connection is much larger and brings persistent-session wake, title, catalog and subagent behavior. Its crate dependencies extend to Axum/crypto and managed runtime downloads. Do not add the entire crate merely to obtain a parser.

Avoid two answer behaviors when adapting: selecting the first option when no answer is provided, and removing a pending request before the native write succeeds. Preserve ByteBite Code's distinction between local answer acceptance, native submission and Request resolution.

Full Session/recovery adoption conflicts with accepted semantics. [Resume without a native anchor becomes Fresh](https://github.com/iOfficeAI/AionCore/blob/503a87199eb978790ca77675b39c84b241535bf3/crates/aionui-session/src/backend/claude_conn.rs#L43); [production dead-anchor handling](https://github.com/iOfficeAI/AionCore/blob/503a87199eb978790ca77675b39c84b241535bf3/crates/aionui-ai-agent/src/session_agent.rs#L1383) can clear the identity and automatically replay into a fresh Session. Cold session rehydration is Idle; application startup additionally repairs stale messages/tools rather than reconstructing ByteBite Code's interrupted Turn. Its process containment is explicitly best effort, not coalition ownership. The documented CLI baselines, Claude `2.1.287` and Codex `0.151.0`, also precede the installed versions.

The root LICENSE is Apache-2.0 while Cargo workspace metadata says MIT. Reconcile provenance before source adaptation and record any actual adaptation in [THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md).

## Arky

Arky's current providers, core and storage are unsuitable for direct adoption:

- The [Claude stream](https://github.com/compozy/arky/blob/663faa3b4176ccf130f287c2f74906da13144b8a/crates/arky-claude-code/src/provider.rs#L342) drops or closes stdin and passes an I/O sink as the transport writer. Its parser has no approval/question event and rejects control requests.
- The [core checkpoint path](https://github.com/compozy/arky/blob/663faa3b4176ccf130f287c2f74906da13144b8a/crates/arky-core/src/turn.rs#L370) does not put the native provider Session ID into the completed checkpoint, then overwrites its remembered ID from that empty checkpoint. A restored missing ID is accepted and can start a fresh conversation with transcript text. Low-level explicit Codex resume support does not establish durable core continuation.
- [Codex terminal normalization](https://github.com/compozy/arky/blob/663faa3b4176ccf130f287c2f74906da13144b8a/crates/arky-codex/src/dispatcher.rs#L146) treats `turn/completed` as success regardless of its actual status. Two adversarial probes reproduced this for `failed` and `interrupted`.
- [Approval encoding](https://github.com/compozy/arky/blob/663faa3b4176ccf130f287c2f74906da13144b8a/crates/arky-codex/src/approval.rs#L161) has material mismatches against the installed 0.167.0 schema, including session decisions and permission grants. The privately constructed manual handler has no exposed provider-host resolution path.
- Cancellation drops streams; it does not implement the required Codex interrupt/cleanup path. Process management owns immediate children only. SQLite offers separate transcript/event/checkpoint writes rather than ByteBite Code's atomic entity-and-command-receipt transition.

Claude parser/tool-tracker fixtures remain useful secondary references. They offer no established advantage over the selected HB, SDK and AionCore sources. Adapter crates can compile without core but still pull provider/session/hooks/tools/MCP infrastructure. Metadata declares Apache-2.0; no tracked LICENSE/NOTICE file was found at this pin.

## Git and ACP work

Vibe Kanban's [`worktree-manager`](https://github.com/BloopAI/vibe-kanban/blob/5f06193ef687556461589a0df89e76b111437768/crates/worktree-manager/src/worktree_manager.rs#L60) provides creation locks, path normalization, metadata inspection and cleanup. It depends on internal `git` and `utils`; the latter pulls Axum, Sentry and other unrelated facilities. Repair can force-remove registration and recursively delete an existing directory. Use this as a behavior/reference source after ByteBite Code settles ownership and dirty-workspace policy, not as an unchanged dependency. Upstream announces sunsetting.

At the agreed T3 Code pin, `CheckpointStore.ts`, `CheckpointCaptureService.ts`, `CheckpointRestoreSafety.ts`, `CheckpointRollbackService.ts` and their tests are the useful future references. They coordinate hidden Git refs, capture/finalization and provider rollback, and explicitly guard shared workspaces. Port the relevant behavior after the owner settles baseline/dirty-workspace/revert semantics; do not import the Effect server or copy policies as if they were accepted ByteBite Code decisions.

The official ACP Rust SDK can replace handwritten ACP transport/session infrastructure when that track is authorized. The Claude adapter adds a separate protocol/runtime release boundary; npm requires Node 22+, while a compiled Bun distribution can bundle that runtime. Its user-question support requires negotiated form elicitation. ACP support alone therefore does not establish provider parity or replace native adapters now.

Emdash/HAPI/Omnigent remain alternatives for adopting a different backend platform. They are not selected for incremental reuse under the current Rust engine decision. The initial survey of those products did not establish compatibility with ByteBite Code's accepted contracts.

## Verification and adoption boundary

All following suites were quota-free. No real inference, sign-in, native-history deletion or global host-configuration changes were performed.

| Source | Executed checks | Result and limit |
| --- | --- | --- |
| Harness Bridge working-tree snapshot | `cargo +stable test --locked -p hb-adapters --test claude --test codex --test acp --test claude_profile --test lifecycle` | 41 passed. Pure protocol/lifecycle contract suites; no new live integration proof. Cargo target/build paths were kept under the temporary snapshot. |
| Rust SDKs | `cargo test -p claude-codes --locked --no-default-features --features types --lib io::control::tests`; equivalent Codex types `messages::tests`; Codex `--features async-client --lib client_async::tests` | 34, 18 and 9 passed. Existing source/manifests unchanged; no installed-version compatibility proof. |
| AionCore | `cargo test -p aionui-session --lib backend::claude_conn::tests`; `adapter::claude::tests`; `--test terminate_delegation`; `backend::rehydrate::tests`; `cargo test -p aionui-process --test reap_escaped_descendants` | 92, 57, 4, 2 and 3 passed. Byte-identical common/runtime/process/session crates in an isolated workspace; membership reduced to avoid an unrelated uncached git dependency. Existing stable toolchain used. |
| Arky | `cargo test -p arky-claude-code --test fixture_streams -p arky-codex --test thread_routing -p arky-session --features sqlite --test sqlite_integration` | 21 passed with installed Rust 1.99.1. No committed Cargo.lock; temporary resolution generated. Existing tests do not prove core restart continuation. |
| Arky adversarial terminal probes | `cargo +stable test -p arky-codex --test bytebite_code_terminal_probe` in the disposable clone | Both required-behavior assertions failed: `failed` and `interrupted` each produced successful `TurnCompleted { usage: None }`. This is a reproduced candidate mismatch, not a ByteBite Code failure. |
| Installed tools | `claude --version`, `codex --version`, `codex app-server generate-json-schema` | Claude 2.1.311; Codex 0.167.0. Actual schema used to compare terminal/approval contracts. |
| T3 Code / Vibe Kanban / ACP | Pinned source and dependency inspection | Not built or exercised here. Existing T3 checkout remained read-only. |

Before implementation, the Claude path needs its own agreed provider spec and a small external scripted peer exercising streaming, tool lifecycle, an approval, a question, cancellation and explicit native resume failure. Selected SDK DTOs need installed-version wire validation. Only then should a bounded live check establish native CLI compatibility. These checks concern the provider seam; the accepted ByteBite Code store and runtime recovery need not be replaced to obtain the reusable pieces above.

## M1 mock planning follow-up

Bounded source investigation and disposable Git probe, 2026-11-13. ByteBite Code's
existing dirty tree was inspected; T3 Code still matched the agreed
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41` pin. No reference checkout was edited,
built or run, and no provider/model was invoked. The conclusions inform the
[mock plan](../archive/mock-first-m1-run.md), not an implementation claim.

### Checkpoint cost and exact Revert

T3's `docs/internals/overview.md` (Turn completion and checkpoints) separates
workspace restore from provider rollback. Inspection of
`apps/server/src/vcs/GitVcsDriver.ts` confirms a temporary `GIT_INDEX_FILE`,
`write-tree`, `commit-tree` and a hidden ref; it does not advance the user's branch.
`orchestration-v2/CheckpointRollbackService.ts` coordinates native rollback,
workspace restoration and application history. That ordering is evidence of the
coordination problem, not a failure-atomic algorithm selected for ByteBite Code.

A synthetic probe in a disposable directory used Git 2.55.0 and Python's seeded
random generator (`20261113`). It generated 256 source-like text files of 1,024
lines each (16,642,560 bytes total). After capturing and packing the baseline,
20 checkpoints each appended one comment to the same ten files. Captures used
`git add -A`, `write-tree`, `commit-tree` and `update-ref` with a separate index.
It then captured five independent random 4 MiB versions of one binary. All refs
were retained; `git gc --quiet --prune=never` measured the repacked cases.

| Observation | Compressed Git object/pack file bytes |
| --- | --- |
| Packed text baseline | 6,217,531 |
| After 20 text checkpoints, before repacking | 11,457,108 |
| Same retained checkpoints after repacking | 6,242,675 |
| After five binary versions and repacking | 27,222,354 |

Median text capture was 39.3 ms in this small synthetic run. No ordinary index
or main-branch commit was created. The temporary repository was removed after
measurement. These are mechanism observations, not a ByteBite Code performance budget:
real repository size, changed-file size, binaries, Git filters, filesystem cases,
backup representation and retention can change the result. Loose objects can
retain a compressed full changed file until repacking; do not promise changed-line
storage or automatic maintenance from this probe.

Inference: text-oriented checkpoint storage need not be a full workspace copy per
Turn. The greater engineering risk is coherent provider/workspace/store rollback
and partial-failure recovery. ByteBite Code's `bytebite-code-provider/src/lib.rs` currently
offers run/inspect/interrupt/answer, not checkpoint or rollback operations.
An agent undo instruction is another Turn, not proof of exact restoration or a
conversation rewind. C3's retention/cost gate remains open.

### Moving a Session into a Project

ByteBite Code's `bytebite-code-engine/src/organization.rs` promotes only projectless Sessions
whose workspace already equals the Project root. `continuation.rs` uses the stored
workspace; the Codex adapter validates returned cwd and conversation identity.
T3's `project/ScratchThreadPromotion.ts` similarly creates a Project around the
existing scratch folder. Neither inspected path implements the owner's requested
merge into a different, existing Project root. Native resume after relocation,
path/checkpoint handling, conflict choices and recoverable file/membership changes
therefore remain required investigation/spec work.

### One global title model

T3's `orchestration-v2/ThreadTitleRegenerationService.ts` passes the settings'
`textGenerationModelSelection` to the separate `textGeneration/TextGeneration.ts`
service. That service selects a provider instance independently of the Session's
conversation. This supports the architectural conclusion that a global title
model does not require switching the Session's provider. Do not adopt T3's other
generation operations or automatic provider fallback as ByteBite Code scope.

ByteBite Code has no title-generation operation yet. Add its separate, bounded operation
when assigned; it must not run a title prompt inside the coding conversation.
Installed-provider text-only enforcement and instance lifecycle still need real
verification. No current-runtime support is claimed by this source investigation.
