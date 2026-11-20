# Claude Code engine integration

> Archived 2026-11-20. Historical record, not a current plan or authority. The Claude engine work is merged and connected; current facts are in [Claude Code](../specs/claude-code.md) and the result in [GEN-15](https://linear.app/gencberke/issue/GEN-15).

Status: active

## Goal and authority

The owner authorized engine development and parallel delegation on 2026-11-15;
design proceeds separately in Claude. [GEN-87](https://linear.app/gencberke/issue/GEN-87)
is the engine child of [GEN-15](https://linear.app/gencberke/issue/GEN-15).
The outcome is the agreed [Claude protocol](../specs/claude-code.md) through the
real engine, store and owned external process. On 2026-11-16 the owner also
authorized checkpoint commits, integration into main, connected provider selection,
a combined strict review and unlimited live Claude Haiku 5.5 / medium acceptance
calls. Pushes and provider-account management are outside this scope.

## Boundaries and integration

- GEN-59 moves concrete test providers and peers out of `sphyrna-provider` into
  `sphyrna-provider-test-support`; production retains only contracts and traits.
- `sphyrna-runtime` owns the existing macOS launchd/coalition mechanism. Both
  adapters depend on it, never on each other or on the engine. Recovery token
  format and legacy Codex instance identity remain unchanged. The launcher is
  renamed and all build/staging callers move together.
- `sphyrna-claude` owns discovery, safe checks, stream-JSON translation, request
  correlation and terminal decisions. The process owner confirms cleanup before
  the adapter publishes a terminal result. Runtime records survive failed cleanup.
- Requested model aliases remain intact. An optional resolved-model fact on a
  Turn records the verified provider model without changing the requested choice.
- Host composition preserves `default` as Codex and gives Claude its own stable
  instance. New-session selection and provider-native mode catalogs are
  connected; Claude defaults to Manual. The mode extension connects Accept edits,
  Plan and shared Full access through the same next-message command.

## Path ownership

The parent Codex session (thread 01a1e0ec-c80b-70c1-811c-19bc1cce22cc) is completion
owner and writes shared runtime, contracts, engine, host, docs and combined runners.
The provider-boundary worker owns the test-support move and affected imports;
the adapter worker owns `crates/sphyrna-claude`; the peer worker owns scripted
Claude and its peer tests. Worktree locations and live ownership are in Linear.
The parent integrates the engine checkpoints and coordinates bounded provider UI
and adapter fixes, then checks the assembled result. Individual worker passes
are partial evidence.

## Acceptance and selected checks

1. Normal host dependencies exclude test support; acceptance dependencies include
   it. Codex runtime ownership/admission and provider-registry regression checks
   preserve existing cleanup, cancellation and instance fencing.
2. The production Claude adapter is driven through a deterministic external peer:
   safe setup; initialization and model/workspace/session gates; text deduplication;
   approval/question responses, withdrawal and Stop; resume; malformed/oversized
   frames; process exit and descendant cleanup. Real SQLite checks preserve
   continuation and verified metadata across restart.
3. Compile, formatting, generated-contract and docs checks cover affected files.
   Native scripted acceptance is selected where the existing host seam allows it.
4. Installed Claude and provider selection acceptance are recorded below.
   Visual baseline/owner acceptance remains distinct; this engine child does not
   close the shared feature by itself.

## Implementation review

- **State:** independently source-reviewed for the mode extension; installed and
  visual evidence is separate below.
- **Last review:** GPT-6.1 Sol strict reviewer rechecked dirty main at base
  `3cbb8db` on 2026-11-16; tracked diff SHA-256
  `70384f61fba9268b28c352d4de7e3b7b10d02886567b650230836f30da051e32`.
  The earlier `ffc4ea5` review remains evidence for its original scope.
- **Open findings:** none in the reviewed engine, selection and acceptance scope.
  Stream/snapshot identity, mixed answers, canonical provider naming, proxy EOF
  and redaction, and genuine allow/interrupt evidence gaps were corrected.
  Mode-extension findings corrected missing settings confirmation, folded Plan
  visibility, stale cross-provider/ABA draft selection and interrupted Plan
  recovery. Installed unchanged-mode behavior led to explicit matching resume
  confirmation, rechecked independently with regression sources.
  Independent review is source evidence, separate from the native runs below.

## Engine integration handoff

The engine implementation is in the issue-linked integration worktree, based on
`564e81c`; package extraction is `2499ff7` and lifecycle integration is `e20c26e`, merged
into main at `a4c9c43`. The design checkout advanced to
`05cc86c` during this work. Integration must preserve its appearance changes in
host `main.rs` and Rust contracts, then regenerate TypeScript (do not choose one
whole generated file over the other). No new appearance is approved here.

The production host registers immutable `default` (Codex) and `claude` (Claude
Code). Existing continuation and runtime recovery resolve the saved instance.
New-session setup and the existing picker select either installed instance
through `SelectProvider`; checks, model selection and acknowledgements remain
instance-specific. Saved Sessions keep their original instance. `ClaudeProvider::with_mode` sets only the
default; the mode extension below adds per-Turn WorkModes and `ConfigureWorkModes`. The acceptance host can select an isolated
Claude primary with `SPHYRNA_TEST_DRIVER=claude` and an explicit scripted
`SPHYRNA_CLAUDE_EXECUTABLE`; an explicit Claude executable alongside the default Codex enables dual-provider
native acceptance through the ordinary picker.

`Turn.resolvedModel` and `HistoryTurn.resolvedModel` are optional metadata. Retain
`modelSelection.model` as the requested alias; do not replace it in UI drafts.
No history migration is needed for the optional normalized JSON header field.
No live calls were made in the engine child. Installed-Claude acceptance now
has explicit owner authorization for Haiku 5.5 / medium, including live Stop
and descendant-cleanup cases. The feature retains visual baseline and owner acceptance obligations. Accept edits/Plan UI
connection came later with the mode extension below; this run verified
the installed Manual-mode flow.

## Observed checks

- Shared runtime and registry: 21 existing tests passed (7 registry, 2 runtime
  ownership, 2 discovery lifecycle, 10 admission checks), with staged processes.
- Assembled Claude: 22 production-adapter process tests, 3 real-engine/SQLite
  session tests and 14 peer tests passed. This includes interleaved parent/child
  stream identity, out-of-order tool results, signed-out setup, exact-version
  acknowledgement, approval/question handling, Stop and descendant cleanup.
- The focused engine resolved-model persistence/legacy-header test passed.
- Native WebKit C2-command (approval flow) and C6 (Quit and reparented descendants)
  passed on the shared-runtime build. Those checks used Codex and do not establish
  native Claude or the newer appearance branch. The final Claude-only stream
  changes were checked with the affected assembled process suite.
- Normal and acceptance host checks, native build, desktop typecheck, generated
  contracts, scoped JS lint, Rust formatting and new-boundary strict clippy pass.
  Ordinary host dependencies exclude test support; acceptance includes it.
- Workspace clippy is blocked by existing checkpoint and scripted-Codex warnings,
  recorded in GEN-88. No warning suppression or unrelated fix was added.

Evidence: `artifacts/gen-87/` in this worktree, including
`source-manifest.json`, `claude-final-results.json`, `runtime-regression.json`,
`resolved-model.log` and lint/build logs. Native run folders are
`artifacts/native/2026-11-15T20-52-49.103Z` and
`artifacts/native/2026-11-15T20-54-03.020Z`. The engine runner now stages Claude
and the shared launcher; the aggregate suite was not rerun because the selected
checks cover the changed boundaries. The combined strict review is in progress; its findings supersede earlier self-checks.


## Assembled main acceptance — 2026-11-16

The requested commits and integration are on main, preserving the Appearance
work. `3568552` and `9c96a35` fix strict-review findings; `fbdd2fd` connects draft
provider selection; `ffc4ea5` adds native acceptance and instance-specific model
labels. Full evidence is in [the journey record](../journeys.md#gen-15-installed-claude-and-provider-selection).

The final installed run `artifacts/native/2026-11-15T22-52-59.261Z` passes CL1–CL6
on Claude Code 2.1.311, requested `haiku`, verified `claude-haiku-5-5`, medium.
It verifies actual file bytes and Changes, restart/resume without a history-read
Turn, native allow/deny/question routing, and Stop during work or pending approval.
Interrupt success receipts and provider result frames precede cleanup; the shell,
sleep, CLI and proxy processes are gone. The final suite sends seven model
messages; the authorized development ledger totals sixteen, including retries.

Twenty-six Claude process tests, three engine/SQLite cases and eighteen selected
registry/check cases pass on the assembled source. New-boundary strict clippy,
normal host check, native build, generated contracts, desktop typecheck, scoped
lint and UI rules pass. GEN-88 remains the earlier workspace-wide lint issue.
The six focused app/proxy tests pass. No whole-suite or full-M1 pass is claimed.

At the owner's request, acceptance can run with hidden windows and without
activating over other apps. This is acceptance-only; ordinary startup is unchanged.
Hidden screenshots finish finite transitions for settled comparison and do not
verify physical focus, native material or animation timing. The fixture baseline
remains provisional; owner visual acceptance is still required.

## Provider mode extension (2026-11-16)

The owner authorized connecting all M1 work modes, including Full access and
Plan, for both providers. This extends the first Claude slice and the mode
portion of [GEN-19](https://linear.app/gencberke/issue/GEN-19); it does not add
steering, queue editing/reordering, or new model-selection behavior. The parent
Codex session owns completion and assembled verification. Engine contracts,
Codex adapter, and Claude adapter are separate owned slices; current writers
and temporary worktrees are recorded in Linear.

The shared seam is a provider-supplied mode catalog plus typed WorkModes on
draft, next Session selection, accepted Turn, and queued message. Selection
changes affect messages accepted afterward, never an active Turn or already
accepted queue entry. Legacy records without modes use their original provider
default. Invalid or unavailable choices fail rather than broaden permissions.

Codex offers Read only, Accept edits, and Full access; its native collaboration
Plan/default setting is independent of sandbox permissions. Plan does not promise
a read-only filesystem. Claude offers Manual, Accept edits, and Full access;
when Plan is selected its native effective permission is Plan and its execution
permission is retained for leaving Plan. The catalog exposes this difference so
the UI can label the effective permission truthfully. Auto, Don't ask, and
persistent permission rules remain excluded.

Plan results are durable history items displayed with the existing PlanCard.
Leaving Plan and asking to implement starts an explicit later Turn on the same
provider conversation. Model-requested Claude EnterPlanMode/ExitPlanMode must
not silently replace the accepted Turn's mode; a proposed exit plan is displayed
and the transition is declined until the user selects the next Turn's mode.

Selected evidence: engine/store tests for first/resumed/queued mode capture and
restart; adapter process tests for native flags, effective-policy mismatch, Plan
items and transition handling; hidden native UI journeys on the assembled build
for both providers. Installed model checks use authorized gpt-6-luna / medium
and Haiku 5.5 / medium. Full access checks must observe actual effective policy,
managed refusal and relevant provider restrictions, not infer bypass from a
successful ordinary write. Strict combined source review and independent
fixture/native comparison remain required. No new owner visual acceptance is
claimed. Native tests use SPHYRNA_ACCEPTANCE_BACKGROUND=1; test jobs run serially
with a 2 GiB Node heap limit and CARGO_BUILD_JOBS=2 after the owner's memory report.


The mode extension's installed flows and final scripted UI journeys pass within
[the recorded scope](../journeys.md#gen-15-and-gen-19-provider-work-modes).
Final strict rechecks found no remaining actionable findings, including explicit
resume confirmation. The Claude permission-status guard was flattened only to
satisfy clippy; independent recheck confirmed equivalent behavior (source SHA-256
`699aacafc97360ce3fe4db8547ea64ed0e3521dc1a0829379a72606bb705cdea`).
Independent visual review closed the misleading retained-permission presentation
by making the Plan explanation visible in the menu. The Plan shortcut also routes
through the same guarded configuration command. Fixture owner approval, physical
focus/motion/material and broader GEN-19 steering/model/queue-editing work are not
claimed by this mode slice.

The final shortcut source recheck also found no issues (session-screen SHA-256
`1cc02c4fa347499a7e258ffadb66ab46d96609d0c5e248bae3d12f7e677298da`).
The final assembled scripted native run verifies the shortcut for both providers;
27 selected app tests, generated contracts, scoped strict clippy, UI rules,
desktop typecheck/build, Rust formatting and documentation checks pass.

## Combined mode, queue and tooling checkpoint — 2026-11-16

The owner authorized the GEN-19 mode implementation and GEN-60/64/61 changes to
be committed together. The integrated source retains the reviewed mode behavior:
commands target the correct provider/draft revision, accepted queue entries keep
their captured modes, and Plan history remains readable after restart. No
product source changed during final verification. Both providers' scripted
native mode journeys pass on a freshly built main binary; the full engine runner
passes 230 tests and doc tests. The
[combined journey record](../journeys.md#combined-gen-19-gen-60-gen-64-and-gen-61-checkpoint)
owns source/build identities and limits. Earlier installed-provider and visual
evidence retains its original scope; no new live call or visual acceptance is
inferred. GEN-90 remains open despite not reproducing in this default run.
