# First Codex provider findings

Read on 2026-11-11 during coordination. These are preparation findings, not a
claim that a real Codex Turn has run through ByteBite Code. Decisions live in D-21 to
D-23; the original boundary is in the [archived first-Codex spec](../archive/specs/first-codex-turn.md), and current behavior lives in [Codex](../specs/codex.md).

## Primary sources and local evidence

- [Codex app-server](https://developers.openai.com/codex/app-server), fetched on
  2026-11-11 (redirected to `https://learn.chatgpt.com/docs/app-server`). Describes
  the application-facing stdio protocol, initialization, Turn/Item events and
  server-initiated approvals.
- [Agent approvals and security](https://developers.openai.com/codex/agent-approvals-security),
  fetched on the same date (redirected to
  `https://learn.chatgpt.com/docs/agent-approvals-security`). Describes sandbox,
  on-request approval behavior, user/automatic reviewers and protected paths.
- Local `~/.local/bin/codex --version`: `codex-cli 0.167.0`.
  `codex app-server generate-json-schema --out <temporary-directory>` succeeded
  without model work and produced 322 schema files. This is a preparation
  baseline, not a supported-version range or a permanent machine-specific path.
- T3 Code checkout matched `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`.
  Read `docs/orchestration-v2/feature-lifecycles.md` (Approvals, Stop) and
  `docs/internals/providers.md` (Protocol traps), alongside ByteBite Code's existing
  [t3code-inventory.md](t3code-inventory.md). No upstream source was copied or modified.

## Observed protocol seam

The documented local transport is newline-delimited JSON on stdio. Its RPC
envelope omits the usual `jsonrpc` header. Initialize each connection with an
`initialize` request and an `initialized` notification before other operations;
keep protocol stdout separate from diagnostic stderr. Correlate client responses
and server-initiated requests independently, preserving their native id types.

The local stable schema includes `v2/ThreadStartParams`, `TurnStartParams`,
`TurnInterruptParams`, `AgentMessageDeltaNotification`, `TurnCompletedNotification`
and `ServerRequestResolvedNotification`, plus command/file/permission approval
parameter and response definitions. Thread setup exposes workspace, model,
approval policy, reviewer and sandbox selection. Turn start carries a native
thread reference; stream events carry native thread/turn/item references.

The generated command-approval response supports accept, session accept,
decline, cancel and parameterized execution/network rule decisions. Their scope
and payload are materially different; labels cannot be sent as native decisions.
The generated request params include command, reason, environment, network context
and proposed amendments, but **not `availableDecisions`**. The current web page
mentions that field. This is concrete version drift: implement against a verified
schema and runtime, not a mixture of current examples and older types.

Requested-permission responses carry a granted permission profile and an optional
scope whose local-schema default is Turn. The native workspace-write policy has
writable-root, network and temporary-root controls. Merely placing an approval
test in a sibling temporary folder does not establish that the operation falls
outside the provider's normal access.

The official docs distinguish responding to an approval from completion of the
related operation. The native request-resolution signal closes the response path;
Item/Turn events report work outcomes. A control acknowledgement does not replace
terminal evidence. The local schema and runtime must be checked together before
claiming compatibility.

## T3 Code behavior to retain

The pinned lifecycle docs allocate application approval identities separately
from provider references and reject an answer when its live response path is
gone. The protocol notes preserve native option identity rather than deriving a
reply from the button label. They also distinguish live RPC questions from async
questions answered by a later message. The first slice only adds live approvals;
it must not present async questions as an approval callback or claim to preserve
their answerability across restart.

These are behavioral observations, not adoption of T3 Code's services or
execution-node structure. Existing ByteBite Code Request cards already expose a subject,
reason, scope, details, options and submitting state; receipt views cover
resolved/cancelled/expired. Engine and Codex response wiring still need implementation.

## Preparation checklist (historical)

At preparation, GUI executable/environment resolution, status/auth checks, live
schema/runtime compatibility, effective permission enforcement, genuine approval
delivery and owned process-tree cleanup had not been demonstrated through ByteBite Code. No real
provider call or account/configuration mutation was performed in preparation.
The spec's L scenarios are the required evidence; static schema inspection is
not a substitute.

## Implementation observations (2026-11-12)

The installed executable was rechecked as `codex-cli 0.167.0`; its 322 stable
schema files were regenerated without a Turn. The version/executable/schema-set
hashes and passive result are in
`../../artifacts/codex/protocol-0.167.0/manifest.json`. The adapter deliberately
supports that exact version. Official app-server/security docs were fetched again;
the versioned schema remains authoritative for field/decision encodings.

Passive initialization, account/read, config/read and model/list succeeded with
existing ChatGPT sign-in. No thread/start, hooks or model work ran during that
probe. The actual catalog default was `gpt-6.1-sol`, effort `low`; the app records
and sends the selected catalog values. The initial live gate used those defaults;
the correction gate uses the owner's subsequently selected `gpt-6-luna` / `medium`,
verified against the current catalog and chosen through the native UI. This does
not change the implementation chat's model/effort settings.

The native early L1 probe completed an ordinary workspace read/write with exact
file contents and no approval. The early L2 probe produced a genuine
file-change approval for an existing workspace `.codex` directory, `grantRoot:
null`, native numeric request id `0`. The target was absent before an `accept`
response and contained the requested line after native resolution/completion.
These were bounded development probes, not substitutes for the final L1–L4 gate;
full results and build identity belong to [first-codex-brief.md](../archive/first-codex-brief.md).

Live file-add Items carried the complete file body in `diff`, without leading
`+` markers. The mapping handles add/delete bodies separately from update patch
lines, and it labels only provider-reported completed edits as Created/Edited.
A terminal Turn with unfinished work shows an unconfirmed operation outcome;
command failure can remain an Item outcome while the provider recovers its Turn.

The implemented seam is in [README.md](../../crates/bytebite-code-codex/README.md): passive setup,
fixed policy verification, framing/control bounds, native-id correlation and
owned process cleanup. Explicit retry repeats PATH/common macOS install-location
discovery; work uses the successful inspection's resolved executable. The macOS
runtime now owns an inherited kernel resource coalition via a transient per-user
launchd job, rather than ancestry polling. Its launcher and private transport
preserve existing CLI arguments/environment and independent stdio closure.
Overrides and diagnostic wire recording are acceptance-only.
Schema snapshots and protocol artifacts are ignored review evidence, not a
vendored SDK. No user account/global configuration or reference checkout was
changed. Compatibility with other CLI versions/OSes and a real managed-policy
conflict remain unverified; no fallback broadens the selected policy.
