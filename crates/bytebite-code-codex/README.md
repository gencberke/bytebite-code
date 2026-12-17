# Codex app-server adapter

`CodexProvider` implements the provider-neutral boundary over a real stdio child.
The compatibility floor is **codex-cli 0.167.0**. Older versions show a warning.
Only an explicitly known-broken release blocks a send. Wire fields and
response variants follow the installed CLI's app-server schema. See the
[version policy](../../docs/specs/provider-checks.md#version-compatibility).

Setup checks the version, initializes a passive app-server, reads sign-in and
effective policy, and lists models/efforts. It never calls `thread/start`; model
work begins only after a submission. A resume can start configured MCP servers
before its new Turn; reading stored ByteBite Code history starts no provider.
Each explicit setup retry searches PATH and ordinary macOS install locations
again. Work uses the executable selected by the successful inspection. It does not install,
update, log in, or edit user configuration.

A first Turn starts a durable provider conversation and reports its confirmed ID.
A later explicit message starts a fresh runtime and resumes that ID; earlier Items
are never replayed, and a missing conversation never becomes a new one. Every
runtime is shut down after its Turn. First-turn-only legacy Sessions have no ID.

Launch fixes workspace-write/on-request/user approvals and restricted command
network access. Thread setup must confirm the chosen workspace, model and policy,
with no extra writable roots. Turn start reuses that verified sandbox, preserving
its temporary-root restrictions. An enforcement conflict fails visibly.

`approval.rs` retains typed native RPC ids and exact response payloads separately
from app Request/option ids. It covers command, file-change and requested-permission
decisions, including session scope and provider-proposed rule amendments.
Supported MCP connector forms use the same card. The session option requests
session retention from the MCP server. Unsupported or uncorrelated elicitations
are declined with a notice and the Turn can continue. A local
accepted selection, successful pipe submission, native response-path resolution
and operation outcome are distinct. Stop revokes queued answers and interrupts;
it never grants access as cleanup. Command and file grants remembered by the
owned app-server are labelled for the Turn. Other unknown blocking requests
fail explicitly; unmodelled non-blocking Items are notices. Command output retains
the most recent 8 MiB with a byte-count marker when earlier output is dropped.

`runtime.rs` owns framing and RPC waits; `bytebite-code-runtime` (aliased as `runtime_job` in `lib.rs`) owns process lifetime.
Individual JSONL frames are limited to 8 MiB and an oversized frame is a protocol
error; cumulative command output may exceed that limit via bounded deltas. At most 1,024 early messages may precede an RPC response. Version checks allow 10s,
RPCs 15s, pipe writes 1s, Stop 5s and post-exit buffered output 1s. There is no
output-idle watchdog for reasoning, commands or human approval waits. Interrupt
write errors retain context while buffered final content/terminal evidence drains.

On macOS a transient per-user launchd job starts the adjacent application
`bytebite-code-launcher`. Before executing Codex, the launcher connects two private
Unix sockets; the host verifies the peer PID/UID and a resource coalition distinct
from its own. The kernel inherits this ownership across fork/exec, new sessions
and reparenting. Current ancestry and periodic observations are diagnostics,
not the ownership boundary. Before registering the unique job, the store records
its label and boot session; it records the isolated coalition before allowing the
launcher to execute Codex. A later application run reaps only its store’s recorded
jobs before allowing work. Boot-session UUID prevents a stale coalition ID from
selecting a process after reboot; XNU describes coalition IDs as monotonically
increasing within a boot ([Apple XNU source](https://github.com/apple-oss-distributions/xnu/blob/main/osfmk/kern/coalition.c)).
Launch data, including the inherited environment,
travels over the sockets and is not written to disk. Separate stdin/stdout
sockets preserve closed-input/final-output ordering and support large frames.

Cleanup enumerates that coalition, stops/kills matching process identities and
rechecks for newly forked members for up to 2s. Signals include the kernel PID
version, so a reused PID is not a signal target. It then unregisters only its
unique job with a 2s launchctl bound and removes its private temporary directory.
Terminal evidence is published after cleanup succeeds; a failed cleanup keeps
the owned-runtime record and blocks further work until recovery succeeds. Cancellation during passive setup also drops/unregisters the job. No
LaunchAgents configuration, privileged daemon or process-name killing is used.

The ABI bindings use Apple process-info flavors 17/20 and audit-token signalling;
references are recorded in `THIRD_PARTY_NOTICES.md` at the repository root.
Native evidence covers macOS arm64 27.2. On Windows, `bytebite-code-runtime`
uses Job Objects via `bytebite-code-owned-process` (no macOS launcher); other
OSes explicitly reject Codex runtime launch rather than offering weaker
ownership. On macOS, `pnpm dev`, `pnpm package` and the native/engine scripts
build and stage `bytebite-code-launcher` beside the host binary.

The host enables wire/process artifacts only in acceptance builds. Account,
configuration, initialization and thread responses are reduced to needed fields;
unrelated notifications retain only method and correlation IDs when present; their payloads are omitted. Resume telemetry for older Turns is ignored, while state-changing events and blocking requests keep strict correlation. Protocol stdout is separate from
stderr. Normal builds expose neither executable overrides nor scenario controls.

`bytebite-code-scripted-codex` is an external deterministic peer, not a second adapter.
Its approval/terminal gates operate files and child pipes; they cannot mutate
engine state. Native C scenarios drive it through the production adapter. The
headless tests add concurrent Request/id correlation, queued-answer revocation,
unsent-selection expiry, closed-input final-output and silent-setup shutdown
ordering, plus double-fork/setsid cleanup for terminal, Stop and Quit. Real L
scenarios use the actual CLI through the same native UI.

Plan usage limits are read in their own owned app-server: `account/read`, then
`account/rateLimits/read` (three seconds), mapped from the `codex` bucket. A
running Turn forwards the account-wide `account/rateLimits/updated`
notification as a partial update without thread correlation. The
[usage limits spec](../../docs/specs/usage-limits.md) owns the mapping.

Usage history reads rollouts under `<CODEX_HOME>/sessions` without starting
Codex: the model comes from `turn_context`, each `token_count` request is
validated against the cumulative counters, and a fork's copied burst is not
billed again. The [usage history spec](../../docs/specs/usage-history.md) owns
the mapping.
