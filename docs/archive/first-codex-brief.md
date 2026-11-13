> Historical record, archived 2026-11-13. Original location: `docs/first-codex-brief.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](README.md), [current status](../status.md), [open work](../backlog.md).

# First Codex implementation brief

Status: implemented and accepted after R1–R4 and the concurrent-discovery follow-up (2026-11-12), checkpointed in `27b69fa`. Step 4 is complete. The final "Coordination acceptance" section records evidence and limits; assignment/delivery sections below are historical.

## Goal and authority

Deliver `specs/first-codex-turn.md`: one real Codex coding Turn in the native app,
including file writing, provider approvals, streaming, Stop, failure and cleanup.
D-21 to D-23 are accepted. In particular, ordinary allowed workspace writes must
not acquire a second Sphyrna approval. The owner authorized this package in the
existing implementation chat on 2026-11-12, retaining its GPT-6.1 Sol / max settings.

Implement and verify the agreed scope without reopening the
provider-order or permission decision. A new user-visible capability or a material
dependency/scope change goes back to coordination with evidence and a recommendation.
Do not stop at an adapter demo: delivery requires the connected native app and
both deterministic and real-provider acceptance in the spec.

## Read first

Follow `AGENTS.md`, then read:

- `specs/first-codex-turn.md`, D-21 to D-23 in `decisions.md`, and `testing.md`.
- `architecture.md`, `workflows/engine-slice.md` and
  `reference/codex-first-provider-findings.md`.
- `design/STYLEGUIDE.md`, `design/engine-needs.md` and the relevant existing
  session/Request/tool composites. Keep fixture rendering intact.
- The coordination acceptance section in `walking-skeleton-brief.md`; the closed
  Stop/terminal regression is an invariant to preserve, not work to redo.

## Starting state and implementation seams

At assignment the skeleton was accepted. Its normal app used a scripted fake provider and a
fixed development workspace/model. The following are starting points, not a
requirement to preserve the fake's limitations:

| Path | What changes here |
| --- | --- |
| `crates/sphyrna-contracts/src/lib.rs` | Add bounded setup/model/Item/Request/response contracts and regenerate TypeScript. Preserve app-owned identities and command receipts. |
| `crates/sphyrna-provider/src/lib.rs`, `protocol.rs` | Evolve the small provider-neutral boundary for real work and approval responses. Do not make the fake's wire protocol the Codex protocol. |
| New driver crate under `crates/` | Own Codex stdio handshake, correlated requests/responses, native event normalization, policy and process ownership. Adapter depends on contracts/provider, never engine/Tauri. |
| `crates/sphyrna-engine/src/lib.rs` | Own selected launch state, stable work Items, Request lifecycle, duplicate-answer handling and snapshot/event consistency. No Codex-name branching. |
| `apps/desktop/src-tauri/` | Resolve installed executable/environment, compose the driver and expose thin commands/events; keep automation confined to acceptance builds. |
| `apps/desktop/src/screens/` | Real setup selection, generated-contract mappings and native screen wiring. |
| Existing `session-requests/`, `session-timeline/`, `composer/`, `session-list/` composites | Reuse approval cards/receipts/tool views and honest active/attention state. Change view props only when required; no redesign. |
| `tests/native/`, existing check scripts and engine integration tests | Extend real-boundary acceptance, retain the closed skeleton regressions and produce reviewable evidence. |

The existing Request card accepts option references and a submitting option;
its receipts already distinguish resolved/cancelled/expired. That is UI readiness,
not evidence that response routing exists. At assignment the provider boundary only
started text and accepted Interrupt/Shutdown. The delivery below adds live Request routing.

## Ownership and collaboration

The assigned implementation chat owns the
connected paths above, the necessary root Cargo/package/lock/check configuration,
generated files, and directly related docs: this brief, its spec, `testing.md`,
`status.md`, `roadmap.md`, `AGENTS.md`, spec/reference indexes, provider protocol
notes and `THIRD_PARTY_NOTICES.md`. Update architecture, glossary and UI
engine-needs/backlog only for facts this package actually changes.

You are not alone in the checkout. Preserve others' changes; never reset, stash,
switch branches or reformat unrelated files. No commits exist, so capture a fresh
source baseline and separate before/after manifest/patch before editing. Preserve
the skeleton and correction evidence. Coordination has finished the preparation
docs and stays read-only during implementation.

Do not start agents or another chat. Use this brief and repo sources, not a vault,
other chats or session logs. Do not commit, push, tag or open a PR. Report an actual
ownership collision rather than overwriting another writer.

## Execution order

1. **Establish the real protocol and environment.** Confirm the executable/version
   in the GUI launch environment, inspect status without model work, and capture
   that installed version's stable app-server schema. Confirm handshake, model
   discovery, user-directed approval mode and required event/response shapes.
   Coordination saw CLI 0.167.0; revalidate on the implementation host. Resolve
   bounded compatibility issues before building UI around assumed payloads.
2. **Build the external scripted peer and the real adapter together.** Speak the
   versioned Codex protocol across real child pipes, including interleaved server
   requests, final Item content and terminal events. Use this path in conformance
   and native tests; do not simulate Codex by bypassing its production adapter.
3. **Extend contracts and engine ownership.** Add only the setup, work Items and
   live approval concepts the spec needs. Keep answer submission separate from
   provider resolution and operation outcome. Preserve ordered snapshot handoff,
   terminal-once and closed-input completion behavior.
4. **Wire the existing native UI.** Make workspace/model selection truthful, render
   real work, and expose provider approvals/receipts with their actual scope.
   Preserve Stop while waiting and restore pending/submitted state after reload.
5. **Verify early with real Codex, then finish the matrix.** Use disposable fixtures
   and the existing account. A working text response alone does not close the
   file-write or approval criteria. Finish deterministic C scenarios and live L
   scenarios, run combined checks, inspect affected native states and report.

Keep the implementation small. Choose a focused versioned wire representation
from the authoritative schema; do not pull the full Codex workspace or an
unverified third-party SDK merely to obtain types. Record generated/adapted
material with its source/version/license when applicable. Do not add a network
server, storage abstraction, general replay system or cross-provider policy layer.

## Technical checks that must not be guessed

- Current official docs and the installed schema can differ. The observed 0.167.0
  stable command-approval params do not include `availableDecisions`, though the
  current web docs mention it. Use versioned protocol variants, not display text,
  and do not wait for a field this installed version never sends.
- Codex approval ids/RPC ids/native Item ids have different roles. Preserve types
  and correlation, including string/numeric ids; do not treat all events as
  assistant text or all acknowledgements as Turn completion.
- `workspace-write` has protected paths and temporary-root rules. Verify the
  effective configuration. Never broaden it because a test operation is denied.
  User approvals must not be delegated to automatic review by inherited defaults.
- A genuine pending approval and legitimate long-running work can be silent.
  Reusing the fake adapter's output-idle watchdog would be a regression.
- Codex may keep its app-server process alive after a Turn. Own and release the
  runtime and launched work deliberately; verify cleanup using owned process
  identities. Do not kill unrelated Codex sessions.
- Bound and classify output/protocol failures without assuming the fake's 64 KiB
  frame cap is sufficient for real file/tool payloads. Keep local diagnostics
  useful without recording credentials or wholesale private configuration.
- A normal build cannot expose test scenario controls, a fake-Codex executable
  picker, IPC mocking or the embedded automation listener.

## Checks and delivery

Extend the existing commands rather than building a second test system. The spec
owns C1–C6 and L1–L4; `testing.md` owns execution policy. Add the focused commands
planned there using the shared runner, and record them in `AGENTS.md` only once
they exist. Deterministic `pnpm check`
must not consume model usage, and green deterministic checks must not be reported
as successful live acceptance. Do not silently skip unmet prerequisites.

The assigned implementation may run the small live acceptance suite using the
existing account and disposable fixtures. Do not change billing/account settings,
user configuration or real projects to make it pass. Bound calls/retries; if auth,
quota, networking or permission enforcement blocks the suite, report exact failed
and unverified scenarios and preserve the useful completed work.

Run focused tests during development, then one final `pnpm check` on the combined
result and the explicit live suite on the delivery build. Retest after subsequent
code changes only as relevant. Static checks, fixtures, scripted native acceptance
and live native acceptance are separate evidence; no unit-test quota is required.

Deliver in Turkish, with English code/docs:

- Reviewable changed-file manifest/patch and tested source/build hashes; versions
  of Codex, selected model, schema and app build; no secrets in artifacts.
- Commands and results, with separate C and L tables linking visible outcomes,
  protocol/response evidence, actual file assertions and owned-process cleanup.
- Why each narrow integration test adds confidence beyond native acceptance;
  red/green proof for any reproduced regression fixed during this package.
- Limits, blockers, unverified scenarios and any new owner decision required.
- Updated status/spec/roadmap/brief facts. Keep the package in review until
  coordination accepts it; do not start persistence, Claude or another slice.

Stop at delivery. If any mandatory live criterion is unverified, report a partial
delivery and its blocker rather than marking this spec implemented or step 4 done.

## Implementation delivery — 2026-11-12

Delivered for coordination review. The agreed first-Turn scope is implemented;
step 4 stays in review until coordination accepts this delivery. No next slice,
agent/chat, commit, account/configuration edit or reference-checkout change was made.

The normal host now resolves installed Codex and exposes workspace/model/effort
setup. `sphyrna-codex` owns stable 0.167.0 stdio, policy verification, native
Items/approvals and process cleanup. The provider-neutral engine owns app ids,
selected/submitted/resolved response state, duplicate protection and reconnects.
Screens map generated contracts into the existing work/approval/receipt composites.
The folder dialog uses the standard Tauri dialog plugin. Production dependency
boundaries are unchanged; the driver's engine dependency is test-only.

### Reproducible checks and identity

- `pnpm check` — passed: format, Rust/UI lint, normal-host compile, generated
  contracts, four fake + four Codex integration scenarios and one wire test,
  UI typecheck/build, native A1–A6 and C1–C6. No live/model calls.
  [Aggregate results](../artifacts/check/2026-11-11T22-12-20.725Z/results.json).
- `pnpm test:codex:live --built` — passed L1–L4 on the same acceptance binary.
  [Live results](../artifacts/native/2026-11-11T22-19-46.385Z/live/results.json).
  The final L4 refinement adds a 31s active-work observation; focused Prettier and
  ESLint passed afterward. No production/bundled-UI code changed after the aggregate.
- Installed `codex-cli 0.167.0`, existing ChatGPT sign-in; live selection
  `gpt-6.1-sol`, effort `low`, from the actual catalog. Six real model Turns total:
  two bounded early probes and the four final scenarios, with no live retries.
- [Delivery identity](../artifacts/review/first-codex/delivery.json) records the
  tested source files/hashes, CLI hash, model and matching C/L build hashes.
  Binary SHA-256: `f1cb2a7d6c4e661c2ddbd8da06e2ba344293aa5494c6cf98fa8a2128805f041f`.
  [Protocol manifest](../artifacts/codex/protocol-0.167.0/manifest.json) contains all
  322 generated schema hashes; schema-set SHA-256:
  `0d1cb4543914f199cac123b0b778f951597bb699a9461f57f80e0d4b06a91335`.
- A one-time validation of all nine C peer journals checked 214 actual wire
  messages against the installed stable schema, with no errors:
  [validation](../artifacts/codex/protocol-0.167.0/peer-schema-validation.json).
  The adapter/peer are independently written; provenance is in
  `reference/codex-first-provider-findings.md` and `../THIRD_PARTY_NOTICES.md`.

### Deterministic native acceptance

All rows use the real Tauri UI/IPC/engine and production Codex adapter. Only the
external executable is replaced. Each linked result records visible outcomes,
actual disk effects, protocol records/screenshots and verified owned-process cleanup.

| Id | Result and observed behavior | Evidence |
| --- | --- | --- |
| C1 | Passed: missing CLI, incompatible version and missing auth recover through retry; canonical-path recheck works. Partial work/text is visible, ordinary write has no approval, final text reconciles, command failure does not fail a recovered Turn. | [result](../artifacts/native/2026-11-11T22-13-02.940Z/codex/C1/result.json) |
| C2 | Passed for command/file/permission: absent effect before response, stable ids/runtime after pending and submitted reloads, exact one-time response, one file effect and Resolved receipt. | [command](../artifacts/native/2026-11-11T22-13-02.940Z/codex/C2-command/result.json), [file](../artifacts/native/2026-11-11T22-13-02.940Z/codex/C2-file/result.json), [permission](../artifacts/native/2026-11-11T22-13-02.940Z/codex/C2-permission/result.json) |
| C3 | Passed: string RPC id retained; denial grants an empty permission profile, leaves the file absent and permits provider continuation. | [result](../artifacts/native/2026-11-11T22-13-02.940Z/codex/C3/result.json) |
| C4 | Passed: pending approval becomes cancelled, Stopping is visible, no granting reply is sent; actual interruption retains accepted text/work. | [result](../artifacts/native/2026-11-11T22-13-02.940Z/codex/C4/result.json) |
| C5 | Passed for process exit and an unsupported blocking native question: visible useful failure, expired/unanswerable Request, retained text and unconfirmed unfinished work, no live orphan. | [exit](../artifacts/native/2026-11-11T22-13-02.940Z/codex/C5-exit/result.json), [capability](../artifacts/native/2026-11-11T22-13-02.940Z/codex/C5-capability/result.json) |
| C6 | Passed: explicit Quit releases the runtime and its separate work process group; relaunch is empty while the prior disk write remains. | [result](../artifacts/native/2026-11-11T22-13-02.940Z/codex/C6/result.json) |

The earlier skeleton A1–A6 also passed in this run:
[results](../artifacts/native/2026-11-11T22-13-02.940Z/skeleton/results.json).

### Real-provider native acceptance

All four scenarios used the installed CLI through the native app in disposable
non-Git workspaces, with workspace-write/on-request/user and restricted command
network access. The thread's verified sandbox is reused for Turn start, including
temporary-root restrictions. File contents/native RPCs, rather than model prose,
are the permission/effect oracle. Every scenario's owned processes were gone at teardown. Disposable workspace paths
are retained in results for review of the actual disk effects.

| Id | Result and actual effect | Evidence |
| --- | --- | --- |
| L1 | Passed: streamed real work, exact `result.txt` line `SPHYRNA L1: SPHYRNA fixture 42` plus newline, no approval, Completed. | [result](../artifacts/native/2026-11-11T22-19-46.385Z/live/L1/result.json) |
| L2 | Passed: genuine file approval for `.codex/sphyrna-allow.txt`, native id `0`, `grantRoot: null`; absent before response, `accept` sent, native resolution, exact `approval proof` line on disk, Completed. | [result](../artifacts/native/2026-11-11T22-19-46.385Z/live/L2/result.json) |
| L3 | Passed: genuine protected-path approval, native `decline` response, `.codex/sphyrna-deny.txt` absent, Resolved receipt and Completed without a hang or broader grant. | [result](../artifacts/native/2026-11-11T22-19-46.385Z/live/L3/result.json) |
| L4 | Passed: real work remains active for 31,000ms beyond the fake watchdog threshold; native interrupt produces Interrupted, `started.txt` remains and accepted content is retained. | [result](../artifacts/native/2026-11-11T22-19-46.385Z/live/L4/result.json) |

### Ordering, regression and visual evidence

The four new headless scenarios add controls UI cannot schedule reliably:
independent numeric/string ids and competing answers; accepted-but-unsent answer
revocation; closed-input completion racing Stop; and shutdown during silent passive
setup. The first also checks an exact parameterized execution-rule response and
late resolution without reopening another closed Request. They complement the
native flows; no source-text assertions or component-unit quota were introduced.

The passive-setup shutdown test reproduced a real defect: aborting the setup job
without awaiting it let shutdown return before its runtime was released. It failed
before the await fix and passed afterward. The
[red log](../artifacts/review/first-codex/regressions/setup-shutdown-red.log),
[green log](../artifacts/review/first-codex/regressions/setup-shutdown-green.log),
[focused patch](../artifacts/review/first-codex/regressions/setup-shutdown-fix.patch)
and [source/hash note](../artifacts/review/first-codex/regressions/setup-shutdown-proof.json)
are preserved. Native C1 also caught the canonical-path retry lockout; its
[failing result](../artifacts/review/first-codex/regressions/workspace-recheck-red.json)
and final C1 result provide the before/after flow evidence.

Setup fixtures and affected native approval/receipt/tool states were inspected
in light/dark and full/reduced motion. C2 contains four approval and four receipt
screenshots; C5 contains the equivalent unfinished-work/error states. File-change
expansion shows the real body with correct line counts. Broader U1/U2 hover/focus,
layout and appearance work remain open.

Codex Computer Use additionally verified real native keyboard focus: Tab moved
from the approval card to Details, then Allow once; Return sent `accept`, the
operation completed and the receipt became Resolved. It also operated the native
folder dialog and reached ready setup with the selected canonical directory,
without starting a Turn. [Keyboard result/focus history](../artifacts/codex/keyboard-focus/K2/result.json),
[folder result](../artifacts/codex/keyboard-focus/K3/result.json).
The embedded driver's synthetic keys do not implement default Tab navigation.
The first unbundled CUA lookup was unavailable; the successful manual checks used
an ignored `.app` wrapper around the exact same binary hash, with no production
change or global keyboard-setting edit. These are manual native checks, separate
from automated C/L acceptance.

### Review artifacts and remaining limits

The fresh [before manifest](../artifacts/review/first-codex/before/manifest.json)
captured 253 source files. The separate
[changed-file manifest](../artifacts/review/first-codex/changes.json),
[patch](../artifacts/review/first-codex/changes.patch) and
[after manifest](../artifacts/review/first-codex/after/manifest.json)
make this package reviewable without commits. Earlier skeleton/correction
manifests and patches retain their original hashes.

No mandatory C/L criterion is failed or unverified. Compatibility is limited to
installed 0.167.0 on macOS arm64; other CLI versions/OSes and real managed-policy
conflicts are unverified. Command/permission/session/rule-amendment payloads have
scripted evidence; the live grant/deny evidence uses genuine file approvals.
History stays in memory and only the first Turn is supported. Completed file
changes are provider reports, without checkpoints, revert or restart recovery.
There is no outstanding owner decision for this bounded delivery. Coordination
review is next.

## Review correction assignment — 2026-11-12

The owner authorized the same implementation chat to correct the four findings
below and verify them. Keep its GPT-6.1 Sol / max settings. This section is the
current assignment; the original delivery above remains historical evidence.
Do not start the next slice. The owner will notify coordination when this turn
is complete; coordination will then re-review and discuss what comes next.

The independent [review report](../artifacts/review/first-codex-coordination/review.md)
records the exact triggers and evidence. All 272 delivered source hashes matched,
and coordination independently passed `pnpm check` with native A1–A6/C1–C6.
Recorded L1–L4 responses and retained disk effects were audited without new model
calls. Those successes do not close the additional cases below.

### Scope, ownership and baseline

Keep the original connected ownership only where these corrections require it:
Codex runtime/process ownership, provider/engine Request lifecycle, native host
executable discovery, file-change mapping, the existing external peers and
acceptance/integration runner, and directly related docs. Preserve all other
changes. Coordination has finished these assignment docs and remains read-only
during implementation. The original no-agent/no-new-chat/no-commit rules apply.

Capture a fresh source baseline before code edits and save a separate correction
manifest/patch and tested source/build identity, for example under
`artifacts/review/first-codex-correction/`. Never overwrite the original delivery,
coordination reproductions, or earlier skeleton evidence. Their hash/provenance
must remain checkable. Use the review's saved probes as starting evidence, adapting
temporary paths to disposable fixtures rather than depending on old temp files.

### R1 — P1: detached work survives cleanup

`crates/sphyrna-codex/src/runtime.rs` discovers descendants from periodic current
ancestry and kills recorded identities plus the root process group. A child that
creates its own session and reparents between observations escapes both sets.
The review drove the production adapter through real child pipes: in 3/3 runs
it returned Completed/`Ok(())` while detached work remained and wrote a file
after cleanup. The reviewer removed only the probe-owned processes afterward.

Evidence: [results](../artifacts/review/first-codex-coordination/detached-work-results.json),
[probe](../artifacts/review/first-codex-coordination/detached-work-probe/), and
[source hashes](../artifacts/review/first-codex-coordination/detached-work-source.json).

Fix ownership/containment across process-group changes and reparenting. Increasing
poll frequency alone is not a correctness fix. Preserve bounded shutdown,
final-output draining and unrelated-process isolation. Do not hide the defect by
weakening the cleanup spec, forbidding agreed normal work, broad process-name
killing, or requiring global configuration/privilege changes. If the supported
platform cannot meet the contract without a material capability/dependency change,
report that concrete blocker and recommendation before expanding scope.

Acceptance: a permanent real-process regression must fail on the delivered
adapter and pass after the correction, with no owned process or delayed disk
effect left after cleanup and an unrelated sentinel still alive. Exercise the
affected terminal/Stop/Quit cleanup paths using the existing integration and
native C6 infrastructure; do not count only the original still-parented child.
Record identities, deadlines and actual disk observations, including failure
teardown of the test itself.

### R2 — P2: an unsent selection becomes Resolved

`crates/sphyrna-engine/src/provider_ingest.rs` resolves a Request based on
`selected_option`. A native response path can close and queue `RequestResolved`,
then UI dispatch can accept an answer before the engine ingests that event.
The adapter discards the answer because its path is gone, but the engine reports
Resolved with `responseSubmitted=false` and `uncertain=false`.

The [controlled reproduction](../artifacts/review/first-codex-coordination/request-resolution-race.json)
uses the actual engine/adapter and an external protocol child, with a scheduling
wrapper at the public Provider boundary to force that legal interleaving.
[Probe sources](../artifacts/review/first-codex-coordination/request-resolution-probe/)
and [log](../artifacts/review/first-codex-coordination/request-resolution-race.log)
are saved. It is headless race evidence, not native acceptance.

Acceptance: when no response was submitted, provider closure expires the Request
and the UI shows "No longer answerable", never a resolved selection. Preserve
correct resolution after confirmed submission and honest uncertainty where a
write may have occurred. No resend or late grant is allowed. Extend the existing
ordering/correlation integration coverage with this exact race and red/green
proof; retain duplicate-answer, Stop and reload behavior. Use existing native
receipt flows to verify the affected presentation rather than adding a unit suite.

### R3 — P2: update hunks lose real lines

`apps/desktop/src/screens/timeline-mapping.ts` treats every `+++ ` / `--- ` line
as a file header, even inside a hunk. An added source line `++ count` or removed
line `-- count` disappears, and a one-line patch reports zero changes.
[Production mapping reproduction](../artifacts/review/first-codex-coordination/diff-mapping-repro.json).

Acceptance: distinguish file headers from hunk content; preserve added/removed
text, counts and line numbers, including these prefixes, ordinary headers and
multiple hunks. Extend the existing native file-change case with a real update
payload and inspect the expanded diff/counts. Keep add/delete body semantics.
Show that the affected native assertions fail before the fix and pass afterward;
no source-text assertion or duplicated parser test suite is needed.

### R4 — P2: setup retry retains stale executable discovery

`apps/desktop/src-tauri/src/main.rs` resolves Codex only once at app launch.
If initially absent, the provider retains bare `codex`. Installing it later into
a supported fallback location outside the GUI PATH still fails Check Codex until
restart. This finding is established by the code path; coordination did not move
or install the user's CLI to reproduce it. Current C1 copies a peer into the
already selected exact override path and does not test rediscovery.

Acceptance: explicit setup retry repeats normal executable discovery and uses
the newly discovered executable for setup and subsequent work. In the same
running native app, initial missing-CLI setup must recover after a CLI appears
in a supported discovery location absent from its PATH. Exercise the normal
resolver logic with isolated fixture search inputs; do not satisfy this by
copying into a fixed executable override, changing the user's CLI/global settings,
or adding product-visible test controls. Extend C1 with before/after evidence.
Keep missing-auth/unsupported-version errors and passive no-Turn setup intact.

### Verification and return

Run focused regressions while implementing, then one combined `pnpm check` on
the corrected source. Since runtime ownership and launch discovery change,
revalidate L1–L4 on the corrected native build with the existing account and
disposable fixtures, retaining the original bounded-call/no-global-change policy.
Save exact native response/file/cleanup evidence and source/build hashes. Reuse
the existing suite; do not add redundant tests or weaken an assertion to pass.

Report each R1–R4 as fixed/failed/unverified, with its red/green or before/after
evidence, changed-file manifest, combined/native/live results and remaining
limits. Update the owned delivery/status docs without overwriting historical
claims. Keep step 4 in review until coordination accepts the corrections; a
mandatory unresolved case stays open. Stop at delivery and let the owner notify
coordination. Persistence, Claude, broader UI work and next-slice planning are
not part of this implementation turn.

## Review correction delivery — 2026-11-12

R1–R4 are corrected and delivered for coordination re-review. The later owner
instruction authorizes direct delivery/revision messages between the existing
chats; the overnight plan is owned by `overnight-2026-11-12.md`. This report does
not accept its own review or start the next package.

### Corrections and focused evidence

All correction evidence below is under
`artifacts/review/first-codex-correction/`; initial delivery/review evidence above
is unchanged.

| Finding | Result | Evidence |
| --- | --- | --- |
| R1: detached work | Fixed on the tested macOS host. A transient per-user launchd job gives the runtime an inherited resource coalition; cleanup uses kernel process identities across fork/exec/setsid/reparenting. Terminal publication follows successful cleanup. | `r1/red.log` fails terminal/Stop/Quit on the delivered runtime; `r1/green-socket.log` passes the same regression, with cleanup 30/18/15ms against an 8s test deadline, no delayed write and the unrelated sentinel alive. Native C6 adds an actual PPID-1 child, kernel PID version/coalition, no post-Quit effect and sentinel/failure-teardown observations. |
| R2: unsent selection | Fixed. Provider closure resolves only a submitted response; an accepted but unsent selection expires and its queued response permit is revoked. No native reply or late grant is sent. | `r2/red.log` records the incorrect Resolved state; `r2/green-final.log` records Expired, `responseSubmitted=false`, `uncertain=false`, zero native replies and rejected late answer. Existing correlation, competing/duplicate answer, Stop, closed-input and setup-Quit checks also pass. Native C5 retains the visible “No longer answerable” receipt; C2 retains submitted/resolved reload behavior. |
| R3: update hunks | Fixed. Hunk ranges distinguish source content from file headers, preserve `++ count`/`-- count`, counts and line numbers, including omitted single-line counts and multiple hunks. Add/delete payloads remain file bodies. | `r3/red-native.json` points to the native pre-fix failure (`+1/−1` instead of `+2/−2`). Corrected C2-file records all five rows at lines 1/2/8, actual before/after update contents, deleted-file absence and the expanded add/delete bodies. |
| R4: retry discovery | Fixed. Every explicit passive inspection searches supported locations again; successful setup selects the executable subsequently used for work. | `r4/red-native.json` preserves the stale-discovery native failure. Corrected C1 starts missing, copies the peer into isolated `home/.local/bin` outside its search PATH, then shows unsupported-version, missing-sign-in and ready states without restart. All runtime spawns use the discovered path. Passive setup starts no Thread/Turn and accepts 131,242-byte config / 188,732-byte catalog responses. |

The runtime mechanism and bounds have one implementation home in
`../crates/sphyrna-codex/README.md`; Apple ABI reference provenance is in
`../THIRD_PARTY_NOTICES.md` and retained `r1/ownership-references/`. It uses the
existing Rust dependencies, a locally built adjacent launcher and temporary
per-user jobs/private sockets, without an installed LaunchAgent, administrator
privileges or global/account configuration changes. Other OSes explicitly reject
this Codex runtime launch; older macOS versions and standalone distribution
packaging remain unverified.

During implementation a private FIFO attempt stalled real `config/read`.
A separate local 50,315-byte write reproduced 8,192 queued bytes with no kqueue
read event. Separate Unix sockets replaced that transport, retaining independent
stdin closure/stdout draining. Both real passive workspaces and large deterministic
setup frames now pass; RPC timeouts were not extended. Partial final diagnostic
JSONL records are read only once newline-terminated.

### Combined native and live gate

- `pnpm check`: passed — `artifacts/check/2026-11-11T23-46-24.802Z/`.
  Format/lint, normal-host compile, generated contracts, engine/serialization,
  UI type/build and actual native A1–A6/C1–C6 passed. No model work runs in this command.
- Native deterministic evidence: `artifacts/native/2026-11-11T23-47-09.374Z/`.
  C6's reparented child was PPID 1, coalition 21753, PID version 1099589; Quit
  cleanup took 35ms, delayed effect was absent, and sentinel 6538 remained alive
  before its own verified teardown.
- Real L1–L4: passed — `artifacts/native/2026-11-11T23-51-15.961Z/`.
  All actual Thread/Turn starts use the owner's selected `gpt-6-luna` / `medium`
  from the current catalog. L1's exact ordinary file is present without approval;
  L2 sends native `{decision:"accept"}` and creates the protected fixture; L3 sends
  `{decision:"decline"}` and leaves it absent. L4 remains active for 31,009ms,
  interrupts truthfully and retains its prior disk write. Owned process cleanup
  passed for every case. The preceding setup-only live attempt selected no model
  and submitted no Turn; the driver menu interaction was corrected before this gate.
- Same host build for deterministic and real gates:
  `9cbe7f2c8998655e20abb46d2545090fc5c3ac5ee6b8149b6ea50147c673f1a5`.
  `build-identity.json` also hashes the required launcher, scripted peer and
  unchanged installed Codex. CLI remains 0.167.0 with its original schema pin.
  Final live-harness format/lint checks passed after its menu-action correction.

Native expanded diff, expired receipt and real approval/result screenshots were
also inspected as saved artifacts. An **additional Codex Computer Use repeat is
unverified**: its initial setup AX read succeeded, then the tool returned server
-10005 / ScreenCaptureKit -3811 (“Failed to start stream due to audio/video capture
failure”) before a manual approval action. Its ordinary test-driver Quit reaped
owned work; no manual success or new keyboard-focus proof is claimed.

That extra probe used
`/Users/gencberke/Documents/github/sphyrna-v2/artifacts/review/first-codex-correction/computer-use/Sphyrna Correction.app`
(bundle id `dev.sphyrna.correction`), created about 02:53 TRT from hard links to
the already-tested host/launcher with a local Info.plist. The Mach-O retains its
linker's ad-hoc signature: no Developer ID, notarization, bound Info.plist or
sealed resources. No separate signing/installation or OS permission change was
performed. `computer-use/signing.txt`, `xattrs.txt`, `computer-use-result.json`
and `M1-file/result.json` retain the facts. The implementation did not observe
or approve a macOS developer-verification dialog; coordination is investigating
the owner's reported prompt separately. No new app identity or live run follows
that report.

### Source handoff and remaining status

`before/manifest.json` and `before/files/` preserve the fresh 272-file correction
baseline. `after/manifest.json`, `after/files/`, `changes.json` and `changes.patch`
identify the corrected sources. The coordination-owned overnight document is
excluded from the implementation patch and identified separately. `preservation.json`
confirms all 1,340 previously recorded evidence files are byte-for-byte unchanged.
`verification-summary.json` consolidates gate, disk and process observations.

Step 4 remains **in review**. Required automated correction/native/live cases
passed; the extra manual CUA repeat remains unverified. Coordination must inspect
and explicitly accept or return revisions. No next slice, subagent/new chat,
provider/configuration install, commit, push or PR was performed by this chat.

## Discovery overlap revision — 2026-11-12

Coordination requested a bounded R4 follow-up before commit. Direct concurrent
production `Provider::inspect` calls exposed an older successful inspection
replacing the executable selected by a newer inspection, or reviving it after
a newer discovery failure. This is a real shared-state race; the native engine's
setup-abort interleaving was not separately forced.

`ExecutableSelection` now keeps the generation and path under the same mutex.
Each inspection advances it before discovery, including missing-CLI failure;
only the matching generation may publish its path after successful cleanup.
RPCs remain concurrent and no mutex guard crosses an await. The real-process
`discovery_lifecycle` regression holds the older peer's catalog response, verifies
the newer retry finishes independently, then observes subsequent work and disk:
newer-success runs the new peer and writes the ordinary file; newer-failure
starts no runtime and leaves the file absent.

Evidence is separate at `artifacts/review/first-codex-discovery-revision/`:

- `red-staged-suite.log` / `.json`: the pre-generation `lib.rs` with the same
  permanent regression and staged process layout fails both branches; the source was restored
  before the positive check. `green-staged.log` is the initial safe-location proof.
- Final `pnpm check` passed: `artifacts/check/2026-11-12T00-51-01.640Z/`.
  Its engine-integration log contains the final green regression, existing
  ordering/cleanup tests and serialization checks; Rust/UI format/lint,
  normal-host compile and contracts also passed.
- Full staged native A1–A6/C1–C6 passed:
  `artifacts/native/2026-11-12T00-51-12.864Z/`. This includes sequential normal
  rediscovery in C1. The shared-runner changes justified the full deterministic
  gate; no additional real model Turn was run. Prior L1–L4 remains historical
  evidence on its recorded build, not a claim of live execution on this build.
- `before/`, `after/`, `changes.json`, `changes.patch`, `build-identity.json` and
  `verification.json` preserve source/build identity and previous-evidence hashes.
  Coordination-owned status/overnight edits are excluded from this patch.

The initial positive attempts could not reach the protocol peer. A sampled
launcher was blocked before Rust main in `dyld4::prepare` / `__open`, with no
sockets open. The retained TCC log
`artifacts/overnight-2026-11-12/launcher-documents-permission.log` identifies a
Documents-folder code-requirement mismatch and prompting after rebuilding.
`startup-wait-observation.json`, the host/launcher samples and
`launcher-location-probe.json` retain the diagnostic separation: the same helper
bytes reached Rust main from an unprotected temporary location in 197ms.
Timeouts and production launch/ownership/policy code were not changed.

The test prerequisite is now handled by `scripts/process-staging.mjs`, used by
the existing engine and native runners. It copies generated binaries into a short
private temporary directory, verifies SHA-256 equality, stages disposable
workspaces/control/output through child-only TMPDIR, and copies evidence back. Each caller then removes only its owned staging root
in `finally`, on success or failure; logs and fixture snapshots remain in the
artifact directory. Cleanup errors cannot replace an existing primary failure.
Final native/engine roots were observed absent after the run. A prior failed
run also cleaned its root while retaining its original error. That run exposed
a fixture-only PID publication race: the existing ownership test now waits for
a readable valid PID within its unchanged deadline, rather than file existence.
The Codex integration fixtures and native C1 use peers beside the staged binary;
the generic engine tests use their existing fake-provider fixture input. Existing
unit/integration and doc-test execution remains present. No checkout move, new
.app identity, signing/quarantine/TCC/global permission change or provider install
was performed. Normal developer launches from protected folders remain subject
to macOS permissions; this staging verifies the test flows.

R1–R3 production sources are unchanged. The additional paths beyond `lib.rs` and
the new regression are the two existing Codex test fixture path selections,
`process-staging.mjs`, `engine-integration.mjs`, `native-acceptance.mjs` and the
native Codex fixture paths in `codex-app.mjs` / `codex-deterministic.mjs`.
Coordination owns status, acceptance and commit; this revision stops at delivery.

## Coordination acceptance — 2026-11-12

Step 4 is accepted. Coordination inspected R1–R4 production changes, real
regressions, native screenshots, protocol/disk/process evidence and source identity.
The late concurrent-discovery finding reopened only R4; its generation fix and
shared staging changes subsequently passed separate source/evidence review.
Review records: `artifacts/review/first-codex-correction-coordination/review.md`
and `artifacts/review/first-codex-discovery-coordination/review.md`. All 277 final
delivered hashes matched. Final deterministic check is
`artifacts/check/2026-11-12T00-51-01.640Z/`; L1–L4 remains valid evidence on its
earlier recorded build, not a claim of live execution on the final revision.
No repeat live Turn was needed for generation/staging-only changes.

The extra manual CUA capture remains unverified. Current macOS arm64 behavior is
verified; other platforms/protocol versions and abrupt-host-loss containment are
not newly guaranteed. The next assignment is the owner-approved durable-history
subset; no provider resume or second message is included.
