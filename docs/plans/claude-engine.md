# Claude Code engine integration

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
  instance. New-session selection is connected; Claude uses Manual mode.
  Accept edits and Plan constructors exist; their agreed first-slice UI
  connection remains GEN-15 work. GEN-19 owns shared Full access.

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

- **State:** reviewed.
- **Last review:** independent strict review verified `ffc4ea5` on 2026-11-16.
- **Open findings:** none in the reviewed engine, selection and acceptance scope.
  Stream/snapshot identity, mixed answers, canonical provider naming, proxy EOF
  and redaction, and genuine allow/interrupt evidence gaps were corrected.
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
instance-specific. Saved Sessions keep their original instance. A mode is fixed by `ClaudeProvider::with_mode`; this
slice adds no mid-session mode command. The acceptance host can select an isolated
Claude primary with `SPHYRNA_TEST_DRIVER=claude` and an explicit scripted
`SPHYRNA_CLAUDE_EXECUTABLE`; an explicit Claude executable alongside the default Codex enables dual-provider
native acceptance through the ordinary picker.

`Turn.resolvedModel` and `HistoryTurn.resolvedModel` are optional metadata. Retain
`modelSelection.model` as the requested alias; do not replace it in UI drafts.
No history migration is needed for the optional normalized JSON header field.
No live calls were made in the engine child. Installed-Claude acceptance now
has explicit owner authorization for Haiku 5.5 / medium, including live Stop
and descendant-cleanup cases. The feature retains visual baseline and owner acceptance obligations. Accept edits/Plan UI
connection is still required for the complete first slice; this run verifies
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
