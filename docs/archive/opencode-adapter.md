# OpenCode provider adapter

> Archived 2026-12-27 from `docs/plans/opencode-adapter.md`. [GEN-302](https://linear.app/gencberke/issue/GEN-302) closed as Done on 2026-12-26. Current behavior and provider differences live in the [OpenCode spec](../specs/opencode.md). Surviving limits preserved here: ACP updates carry no request id (an update from an earlier change arriving after a stale reply can still confirm it), and the post-reply wait relies on Tokio's cooperative budget under a flooding peer.

Status: active. The original slice order below records the build from its
starting revision. Check the linked issues and [M2 baseline](../status.md)
before resuming. Earlier review results cover only their named revisions.

Build plan for [GEN-302](https://linear.app/gencberke/issue/GEN-302). The
behavior is the agreed [OpenCode spec](../specs/opencode.md); the owner's
choices are [D-74](../decisions.md#d-74-opencode-is-in-m2-over-acp-asking-in-manual)
and [D-76](../decisions.md#d-76-opencode-offers-only-full-access-and-stop-closes-its-process).
Evidence is in the [protocol findings](../reference/opencode-protocol-findings.md)
and in [Probes run for this plan](#probes-run-for-this-plan). Written on
2026-12-06 from `main` `1374b036`. Slice 1, the ACP client additions, is on
`main` since 2026-12-07, and slice 2, the checks, followed the same day
(registered in acceptance builds only at first; see slice 2), then slice 3's
rows and slice 4, Turns, after which `main.rs` registers the provider, then
slice 5, learned effort, with Turn usage and the Stop fix, then slice 6, the
slash menu's list, and slice 7, the agent endpoint.

## Goal and user outcome

The user picks OpenCode beside Codex, Claude Code and Antigravity. A Session on
it streams replies and work, asks before edits and commands in Manual, takes
answers to questions, stops cleanly, and continues after a restart, using the
models and credentials already set up in OpenCode. Settings → Providers,
provider setup and the model picker list it like the other providers.

Done when (Linear):

- (a) The adapter passes scripted ACP cases and a few live cases: first
  message, follow-up, approval, question, Stop, restart and resume.
- (b) Provider setup, the model picker and Settings show OpenCode in the real
  app and match the approved design.
- (c) Each delivered M2 capability works on OpenCode or says it is unavailable.

**Scope:** one installed OpenCode CLI as one built-in provider instance (as
Antigravity), its checks, Turns over `opencode acp`, effort learned from
Sessions, the slash menu's command list, the agent endpoint hook once GEN-300
provides it, and the M2 capability answers below.
**Not in scope:** several OpenCode accounts or config folders (named
profiles), in-app install, sign-in or update, steering, fork, provider usage
limits and usage history, title generation. OpenCode subagents are in scope
(owner, 2026-12-06; slice 4b).

**Completion owner:** the implementer named on GEN-302. **Dependencies:**
GEN-68 and GEN-300 slice 1 are on `main`. Slices 2 and 3 come next and are
built on `main` after GEN-300 slice 2, which changes the same crates. GEN-68
supplies the subagent model slice 4b maps onto (see
[Subagents on OpenCode](#subagents-on-opencode)); GEN-300 slice 2 also precedes
slice 7. The owner's answers and the lead's decisions are under
[Owner answers and decisions](#owner-answers-and-decisions).

## Code map

### Where the ACP pieces live today

| Piece | Location |
| --- | --- |
| ACP client: JSON-RPC over newline-delimited stdio, `Connection::spawn`, `call`, idle fencing, cleanup | `crates/bytebite-code-acp/src/connection.rs` |
| `initialize`, `session/new`, `session/load`, `session/set_config_option`, `session/prompt`, `session/cancel`, `ConfigOption` | `crates/bytebite-code-acp/src/session.rs` |
| `session/update` parsing, `ToolCalls` | `crates/bytebite-code-acp/src/session_update.rs` |
| Permission request and answers; form elicitation and answers | `crates/bytebite-code-acp/src/permission.rs`, `elicitation.rs` |
| The process: owned job, launcher, environment, probes | `crates/bytebite-code-runtime/src/lib.rs` (`Job::spawn*`, `spawn_mode`), `probe.rs`, `executable_search.rs` |
| Antigravity provider, checks, attached runtime, settings application | `crates/bytebite-code-antigravity/src/lib.rs` |
| Antigravity Turn loop: prompt, Stop, answers, items, usage | `crates/bytebite-code-antigravity/src/turn.rs` |
| Request bookkeeping, question forms (`q1`/`_other`), approvals | `crates/bytebite-code-antigravity/src/request.rs` |
| Tool call → Item, edit diffs, prompt blocks, modes, version floor | `tool_item.rs`, `edit_patch.rs`, `attached_input.rs`, `permission_mode.rs`, `compatibility.rs` in the same crate |
| Slash menu read through a throwaway conversation | `crates/bytebite-code-antigravity/src/command_catalog.rs` |
| Scripted ACP peer (`--version`, `models`, `acp`) | `crates/bytebite-code-provider-test-support/src/bin/bytebite-code-scripted-antigravity.rs` |

So the provider-neutral client is the wire layer only. The Turn loop, Request
bookkeeping and question form mapping are inside the Antigravity crate, not in
the client the spec's Structure section describes (correction in the spec).

### What the client needs

The spec names one addition, `$/cancel_request`. Reading the client shows
three, all in `bytebite-code-acp` and `bytebite-code-runtime`:

1. **Withdrawn requests.** `decode` already accepts `$/cancel_request` as an
   ordinary notification, so nothing fails today; the missing part is its
   meaning. Add a parser `withdrawn_request(params) -> Result<Value, &str>`
   returning the withdrawn request id (exactly as the agent sent it), or an
   error for a malformed withdrawal, beside `permission_request` and
   `form_elicitation`; the caller matches the method. Files:
   `crates/bytebite-code-acp/src/cancel_request.rs` (new), `crates/bytebite-code-acp/src/lib.rs`.
2. **A setting acknowledged by the following update.** `set_config_option`
   requires the reply to report the requested value and `call` drops every
   notification meanwhile. OpenCode once reported a new effort only in the
   following `config_option_update` (findings). Accept the value from the reply
   or from a `config_option_update` for that session that arrives within a
   short bound (2 s) after it, started once at the reply; an update before the
   reply may be left over from an earlier change and confirms nothing;
   anything else is refused as today. Antigravity keeps
   its behavior because its reply already reports the value. File:
   `crates/bytebite-code-acp/src/session.rs`.
3. **A launch environment value.** `Connection::spawn` and `Job::spawn` take
   only `home_environment: Option<(&str, &Path)>`, a directory that must exist.
   `OPENCODE_CONFIG_CONTENT` is a JSON string. Add one entry point that also
   takes `&[(&str, &str)]` values set after the inherited environment, so
   existing callers (Codex, Claude Code, Antigravity) do not change. A name or
   value the launcher cannot set, or one replacing the checked home variable,
   is refused before launch. Files:
   `crates/bytebite-code-runtime/src/lib.rs` (`spawn_mode` and the non-macOS stub),
   `crates/bytebite-code-acp/src/connection.rs`.

All three are on `main` (slice 1).

Subagents add a fourth, `initialize` carrying client capability `_meta`
(slice 4b, [Subagents on OpenCode](#subagents-on-opencode)).

GEN-300 slice 2 adds the HTTP `mcpServers` form to `new_session` and
`load_session` in the same `session.rs`; see slice 7 under [Slices](#slices).

### How a provider is wired today

| Layer | Codex, Claude Code, Antigravity | OpenCode follows |
| --- | --- | --- |
| Instance and registry | `apps/desktop/src-tauri/src/main.rs` registers `default` (Codex), `claude` and `antigravity` in the `ProviderRegistry`; named profiles exist only for `ProviderDriver::{Codex, Claude}` (`named_provider.rs`, `bytebite-code-contracts` `ProviderDriver`) | Register `opencode` like `antigravity`; no driver, no profiles |
| Scripted launch | `apps/desktop/src-tauri/src/acceptance.rs` reads `BYTEBITE_CODE_ANTIGRAVITY_EXECUTABLE` | Add `BYTEBITE_CODE_OPENCODE_EXECUTABLE` |
| Checks | `Provider::inspect` runs `--version` and `models` through `bytebite_code_runtime::probe`; the engine runs and caches them in `crates/bytebite-code-engine/src/provider_checks.rs` | Same trait methods; engine unchanged |
| Model list and selection | `ProviderAvailability.models: Vec<ModelInfo {id, label, efforts, default_effort, is_default}>`; `crates/bytebite-code-engine/src/draft.rs::select` requires the chosen effort to be in `efforts`; `model_memory.rs` recalls the last choice | `select` must accept a model with no efforts (effort `None`); learned efforts merged in (slice 5) |
| Modes | `Provider::work_mode_catalog` and `runtime_reuse_key` in the adapter | Same, Manual / Accept edits / Full access, Plan as interaction mode |
| Name and capabilities | `ProviderDescriptor.name` ("Antigravity") is the provider string the UI keys on | "OpenCode" |
| UI provider unions and marks | `apps/desktop/src/app-source/provider-source.ts` (`ProviderDriver`), `real-source/provider-source.ts` (profiles, missing-check prefixes, fallback command), `screens/provider-mapping.ts` (mark id), `components/session-list/session-list-view.ts` (`ProviderMarkId`), `components/session-list/provider-mark.tsx` and `assets/provider-marks/*.svg`, `components/settings/provider-management-view.ts`, `screens/settings-mapping.ts` (`providerOrder`), `screens/onboarding-mapping.ts` and `components/onboarding/onboarding-wording.ts` | Add `OpenCode` to each |
| Usage source | `bytebite-code-contracts/src/turn_progress.rs` `TurnUsageSource::AntigravityPromptResult` | Add `OpenCodePromptResult` |
| Native tooling | `scripts/native-arguments.mjs`, `scripts/native-acceptance.mjs`, `scripts/process-staging.mjs`, `scripts/engine-integration.mjs`, `scripts/rust-boundaries.mjs`, `tests/tooling/native-arguments.test.mjs`, `tests/native/antigravity-*.mjs` | Add the OpenCode peer, suite flag and cases |

### Files the build adds or changes

New crate `crates/bytebite-code-opencode` (production deps `bytebite-code-acp`,
`bytebite-code-contracts`, `bytebite-code-provider`, `bytebite-code-runtime`; dev deps as
Antigravity's):

- `src/lib.rs`: `OpenCodeProvider`, executable search (`opencode` on `PATH` and
  `~/.opencode/bin`), checks, descriptor, work-mode catalog, attached runtime,
  settings application.
- `src/catalog.rs`: `opencode --standalone models` output → `ModelInfo`.
- `src/compatibility.rs`: floor 2.4.2; reads the version after `opencode v`.
- `src/permission_mode.rs`: app modes → native `build`/`plan`, which approvals
  the adapter answers itself, the launch rules.
- `src/launch_rules.rs`: the `OPENCODE_CONFIG_CONTENT` value. (Removed with
  D-76: OpenCode offers only Full access and launches without it.)
- `src/turn.rs`: the Turn loop (see slice 4 for shared or copied).
- `src/model_options.rs`: efforts and labels a Session reported.
- `src/command_catalog.rs`: the slash menu list.
- `tests/process.rs`, `tests/engine_sessions.rs`.

Changed elsewhere:

- `crates/bytebite-code-acp/src/{lib.rs, session.rs, connection.rs}`, new
  `cancel_request.rs` (slice 1, on `main`); if slice 4 extracts shared parts, new
  `crates/bytebite-code-acp/src/{request.rs, prompt_blocks.rs}` moved from
  `bytebite-code-antigravity` with the key prefix and own-words suffix as
  parameters, and `crates/bytebite-code-antigravity/src/lib.rs` re-exporting them.
- `crates/bytebite-code-runtime/src/lib.rs` (environment values; slice 1, on `main`).
- `crates/bytebite-code-provider/src/protocol.rs` (`ProviderEvent::ModelOptionsReported`).
- `crates/bytebite-code-engine/src/{draft.rs, provider_ingest.rs, provider_checks.rs, model_memory.rs}`
  and new `reported_model_options.rs` (settings key, no schema change).
- `crates/bytebite-code-contracts/src/turn_progress.rs`; regenerated
  `apps/desktop/src/generated/contracts.ts`.
- `crates/bytebite-code-provider-test-support/src/bin/bytebite-code-scripted-opencode.rs` (new).
- `apps/desktop/src-tauri/{Cargo.toml, src/main.rs, src/acceptance.rs}`, root `Cargo.lock`.
- The UI files in the table above, plus `assets/provider-marks/opencode.svg`
  once the owner approves a mark.
- Tooling in the table above; `tests/native/opencode-app.mjs` and
  `tests/native/opencode-sessions.mjs` (new); `tests/app/real-provider-source.test.mjs`.
- Docs: `docs/specs/opencode.md` (acceptance scenarios, capability answers),
  `docs/specs/slash-menu.md` (OpenCode row), `docs/specs/limit-recovery.md` and
  `docs/specs/provider-subagents.md` (OpenCode answers),
  `docs/architecture.md` (crate table), `docs/testing-native.md`, `docs/status.md`,
  `THIRD_PARTY_NOTICES.md` only if T3 Code code is adapted.

## Slices

Each slice ends with its checks passing and its evidence on GEN-302 (D-49).
Rust builds wait until the lead says the machine has room. Native cases open
windows: run only the named ones, after saying so.

1. **Client additions** (on `main` since 2026-12-07, with its review findings
   fixed). The three additions
   in [What the client needs](#what-the-client-needs). Tests: in
   `bytebite-code-acp`, a `$/cancel_request` id kept as sent (number and string)
   and a malformed one reported; `tests/setting_update.rs` driving
   `set_config_option_with_update` through a shell peer (reply applies, stale
   reply then update applies, an agent request refused meanwhile, an update
   before the reply and repeated replies do not apply, an error reply named);
   `tests/launch_environment.rs`, two values arriving as given, one replacing
   the inherited `HOME`; in `bytebite-code-runtime`, unusable values refused before
   launch. Checks: `pnpm test:engine --suite bytebite-code-acp`, `--suite
   bytebite-code-acp::setting_update`, `--suite bytebite-code-acp::launch_environment`,
   `--suite bytebite-code-runtime`, `--suite bytebite-code-antigravity::process`
   (Antigravity unchanged), `pnpm check:rust-boundaries`.
2. **Provider, checks and registration** (on `main` since 2026-12-07; the
   production registration waits for slice 3, see below). New crate with executable
   search, `opencode --version` parsing, compatibility, `opencode --standalone
   models` catalog, descriptor and work-mode catalog; `open_runtime` returns an
   error until slice 4. Scripted peer answers `--version` and `models`.
   `draft::select` accepts a model with no efforts. Registration in `main.rs`
   and `acceptance.rs`. Checks: `pnpm test:engine --suite
   bytebite-code-opencode::process` (checks read version and models without a
   conversation; missing executable names the folders; an older version
   warns), `pnpm test:engine --suite bytebite-code-engine::provider_checks` and
   `bytebite-code-engine::model_memory` for a model with no efforts.

   Built: `crates/bytebite-code-opencode` (`lib.rs`, `catalog.rs`,
   `compatibility.rs`; no `bytebite-code-acp` dependency until slice 4), the peer
   `bytebite-code-scripted-opencode` (it refuses plain `models`), `draft::select`
   and the agent endpoint's `start_session` choosing a model without efforts
   with no effort and refusing a named one, and the registration in
   `acceptance.rs` behind `BYTEBITE_CODE_OPENCODE_EXECUTABLE`. Not registered in
   `main.rs`: the UI drops a provider kind it has no row for
   (`real-source/provider-source.ts` `instance()` returns nothing for it), so
   OpenCode would be checked at every launch without being shown, while the
   agent endpoint's `capabilities` would offer it and `start_session` would
   commit a Session that can only fail until slice 4. Slice 3 adds the
   `main.rs` registration with its rows; doing it before slice 4 still lets
   an agent or the user start Sessions that fail with "OpenCode Turns are not
   available in this build yet". The check reads `opencode v<version>`, takes
   the first listed model as the default and labels models with their ids.
   `runtime_reuse_key` and `prepare_version_owned` are left to slice 4, which
   needs them for the launch.
   Output shapes confirmed on 2026-12-07 against the installed CLI, now
   2.4.5, from a folder in `/tmp`: `--version` printed `opencode v2.4.5`, and
   `--standalone models` printed 43 ids on stdout, nothing on stderr, exit 0.
3. **Visible provider rows** (mark as the owner chose), with the `main.rs`
   registration slice 2 left out. UI unions, provider
   order, onboarding wording (no install or sign-in command, as Antigravity),
   missing-check prefixes, `opencode` fallback command, mark. Checks: `tests/app/real-provider-source.test.mjs` through the repo's
   test runner, `pnpm
   --dir apps/desktop test:file tests/provider-guidance.test.tsx`, `pnpm
   check:ui`, then the [parity workflow](../workflows/ui-parity.md) against
   `settings/provider-management`, `new-session` (`providerPickerOpen`) and
   `onboarding` fixtures with an OpenCode row.

   Built on 2026-12-07 (`e8fe676b`, `90cbbc06`), except the `main.rs`
   registration: the UI accepts and shows OpenCode with the mark from T3
   Code's copy drawn in one color, and the three fixtures carry its row, plus
   pending `openCodeMissing`, `openCodeOldVersion` and
   `providerPickerOpenCode`; the rows wait for the owner (checkpoint). Left:
   register OpenCode in `main.rs` beside Antigravity.
4. **Turns.** Launch per mode: Manual, Accept edits and Plan with the app's
   asks, the user's own global and project rules repeated after them (decision
   A) and `agents.plan.permissions` repeating Plan's read-only policy, then the
   user's own Plan rules; Full access with no `OPENCODE_CONFIG_CONTENT` (owner,
   2026-12-06), the reuse key telling the two launches apart. `initialize`
   with the form capability, verify version 1 and `loadSession`, `session/new`
   or `session/load` (updates before the reply dropped; a missing conversation
   fails without a new one), apply model, effort (or `default` when the Turn
   has none and the model offers one), mode, each acknowledged; prompt; text,
   reasoning, edits (diff from the request or `rawInput`), commands, other
   tools, `usage_update`, prompt usage; approvals with Allow once and Deny only
   (never `allow_always`); Accept edits and Full access answering in the
   adapter; a denial settling Interrupted with its notice; questions with
   `q0`…/`_custom`, the `question` tool hidden; Stop sending `session/cancel`
   and writing no answer to requests OpenCode withdraws; a `$/cancel_request`
   without Stop closing its Request as withdrawn. Checks: `pnpm test:engine
   --suite bytebite-code-opencode::process` with the scripted peer cases below,
   `pnpm test:engine --suite bytebite-code-opencode::engine_sessions` (a Session
   keeps its runtime between Turns and reopens its conversation), and
   `bytebite-code-antigravity::process` again if shared code moved.

   Built (2026-12-07). Shared or copied: the lead chose the smallest change
   that leaves Antigravity's behaviour and tests untouched, sharing only what
   both adapters would otherwise carry twice. `bytebite-code-acp` gained, moved
   unchanged from `bytebite-code-antigravity`, `request.rs` (Request bookkeeping,
   choice questions and form mapping; `RequestWording` names the agent and
   the own-words suffix, `_other` or `_custom`), `tool_item.rs` and
   `edit_patch.rs`, `streams.rs` (streamed replies) and `prompt_blocks.rs`;
   their unit tests moved with them, and Antigravity's `request.rs` keeps its
   approval policy and permission-method questions. Each adapter keeps its
   own Turn loop: OpenCode's leaves out subagents, the steps tool and the
   command list, answers no open request on Stop, settles `$/cancel_request`
   as `RequestCancelled`, ends a denial Interrupted with its notice, keeps an
   edit's diff from its request (the completed update carries none) or builds
   it from `rawInput {path, content}`, and reports no Turn usage yet (see
   below). The OpenCode crate adds `turn.rs`, `request.rs`,
   `permission_mode.rs` and `launch_rules.rs`; no `model_options.rs` or
   `command_catalog.rs` until slices 5 and 6.

   Settled by the build: the user's rules are read from `opencode
   --standalone debug config` (each source's normalized `permissions`), not
   `debug agents`, which mixes in OpenCode's own built-in agent rules (spec,
   Runtime modes); a launch that cannot read them is refused. Every setting
   goes through `set_config_option_with_update`. A Turn with an effort for a
   model offering none is refused before the prompt. The agent endpoint's
   grant, if the engine passes one, is withdrawn until slice 7.

   Checks (2026-12-07): `pnpm test:engine --suite bytebite-code-opencode::process`
   (22 passed), `--suite bytebite-code-opencode::engine_sessions` (4 passed),
   `--suite bytebite-code-opencode::bytebite_code_opencode` (4), `--suite bytebite-code-acp`
   (23), Antigravity's `process` (28), `engine_sessions` (2),
   `agent_endpoint` (4) and unit tests (15), all passing; `pnpm
   check:rust-boundaries`. Each new behaviour's test was seen failing with
   its code removed. Live OL1–OL5 passed once each (OL1/OL2 after one retry
   for a test-harness fault), recorded in the spec's acceptance scenarios.
   Not done then: Turn usage needed `TurnUsageSource::OpenCodePromptResult`,
   a contract change, added with slice 5 (`7b2e515a`: input adds back the
   cached reads and writes `inputTokens` leaves out, read from the 2.4.5
   bundle and confirmed live); the `main.rs` registration followed slice 3's
   rows. OL4 found the stopped command left running because updates between
   Stop and the result were dropped; fixed for OpenCode and Antigravity in
   `c5d35b33` (spec, States and transitions).
4b. **Subagents** (after slice 4). See
   [Subagents on OpenCode](#subagents-on-opencode). Checks: scripted peer
   cases for a child created, running, completed, failed and interrupted by
   Stop; a child's tool call, text and approval attributed to the child; a
   child of a child; updates without the opt-in ignored; then
   `bytebite-code-opencode::engine_sessions` for the subagent list and a child's
   own work across a restart, and the GEN-68 UI test
   `pnpm --dir apps/desktop test:file tests/history-child-work.test.tsx`
   only if the UI changes (it should not). Native: a scripted OC5 subagent
   case on GEN-68's pattern, and live OL6.

   Built (2026-12-07), after the live probe (see
   [Subagents on OpenCode](#subagents-on-opencode)). The probe changed the
   shape: OpenCode 2.4.5 runs every child in the background, the prompt ends
   while it works and Stop does not end it. `bytebite-code-acp` gained, additively,
   `initialize_with_meta` (the opt-in; Antigravity's `initialize` unchanged)
   and `leave_idle_observing` / `wait_for_exit_observing`, which hand
   notifications to the caller. The OpenCode crate adds `subagent.rs`
   (`Children`, kept by the runtime across Turns): `child_update` statuses
   and updates become `ProviderEvent::Subagent` and `ProviderEvent::Child`;
   the `subagent` call is the child (role `agent`, brief `prompt`, model
   when named), linked by the call's `rawOutput.metadata.sessionID` and, at
   creation, to the only unlinked launch of its caller; a failed launch is
   its tool row; a child's request is attributed by its `_meta` or prefix; a
   plain update carrying a child's `_meta` is dropped. When a Turn ends, also
   by Stop, each child still working is marked background
   (`SubagentEvent.background`), and the runtime, given the engine's
   background channel, reads between Turns (`wait_for_activity`) and passes
   child reports through `BackgroundChannel::emit_subagent`; without a
   channel it drains unread as before. No engine, contract or UI change.
   Checks: `bytebite-code-opencode::process` (34; the three subagent cases and the
   opt-in assertion failed on the old adapter, and the subagent case also
   with only the plain-update guard removed), `bytebite-code-opencode::engine_sessions`
   (10; the three subagent cases failed on the old adapter, and the
   between-Turns case also with only the between-Turn reader removed),
   `bytebite-code-opencode::bytebite_code_opencode` (9), `bytebite-code-acp` (23),
   `bytebite-code-antigravity::process` (30), `pnpm check:rust-boundaries`; live
   OL6 once (spec, Acceptance scenarios). Not done: OC5 (native, not run
   here); `history-child-work.test.tsx` not needed (no UI change). Open
   points for the lead are under [Subagents on OpenCode](#subagents-on-opencode).
5. **Learned effort.** When a Session's `configOptions` report
   an `effort` option for the current model, the adapter sends
   `ModelOptionsReported {model, efforts, default_effort, labels}`; the engine
   saves it per instance under a settings key and merges it into that
   instance's model list on every check and immediately. Model labels from
   the same report replace the bare ids. Assumption: learned values survive a
   restart and are dropped for a model `opencode models` no longer lists.
   Checks: `pnpm test:engine --suite bytebite-code-engine::provider_checks`
   (learned effort appears without a recheck, survives restart, drops with
   the model), adapter process case for the event.

   Built (2026-12-07). `ProviderEvent::ModelOptionsReported {model, efforts,
   default_effort, labels}` is sent each time a Session sets its model (from
   `attach` and follow-up settings, also when a later setting fails), with
   OpenCode's own `default` as the default and every listed model's display
   name; a model without an effort option reports none. The engine handles it
   before Turn ingestion in `reported_model_options.rs` (setting
   `bytebite-code.reportedModelOptions`, no schema change), records only
   listed models, merges on every check from the unmerged listing it keeps
   per instance, and shows a report at once in the check, its last
   successful catalog and the draft (reselected through model memory). The
   catalog revision is not changed by a report, so a picker choice made just
   before stays valid. Labels are sent for any model, not only one with
   efforts. The live cases' `LearnedEffort` wrapper is gone: the first
   Session that would teach the engine the free model's efforts runs at
   `default`, which the owner's rule forbids, so the live store is seeded
   with those efforts through the engine's own setting and OpenCode's real
   report replaces them (seen live). Checks: `bytebite-code-engine::provider_checks`
   (11; the new case failed with the immediate merge removed and, separately,
   with the check-time merge removed), `bytebite-code-opencode::process` (the
   report case failed without the send), `bytebite-code-opencode::engine_sessions`
   (a follow-up runs at the learned `low`), unit tests; live OL1/OL2 and OL4
   rerun once each (spec, Acceptance scenarios).
6. **Slash menu commands.** `lists_commands` and `read_command_catalog` as
   Antigravity's: `session/new` in the folder, the
   `available_commands_update` that follows (observed today without a
   prompt), then `session/close` and `session/delete` so the read leaves no
   conversation in OpenCode's list (observed today); running Turns report the
   list as they change. Skills: none (slash menu spec); see the
   [risks](#risks-and-unknowns). Checks: process cases as Antigravity's three
   command-list cases; `pnpm test:engine --suite bytebite-code-opencode::process` for the read; `pnpm --dir apps/desktop test:file tests/slash-menu.test.tsx`
   only if the UI changes (it should not).

   Built (2026-12-07). The 2.4.5 bundle settled what the list holds: the
   catalog's commands (OpenCode's own, the user's and MCP prompts),
   `compact`, and every Skill OpenCode found, each by name only; a prompt
   whose text starts with `/name` runs the command, compaction or Skill it
   names. The list is sent when a conversation is attached (`session/new`
   and `session/load`) and again whenever the catalog changes (`command`,
   `skill` and other catalog events), at any time. So `command_catalog.rs`
   reads it as the plan says (initialize, `session/new` with no servers, the
   list after the reply, then `session/close` and `session/delete` on every
   path, 15 s limit, Stop honoured), lists every entry as a command (Skills
   included, since nothing marks them; no name hidden), and a runtime passes
   on every list its conversation reports: while settings are applied (the
   list after `session/new`), during a Turn and between Turns. No engine,
   contract or UI change. Checks: `bytebite-code-opencode::process` (the read
   removes its conversation and sends no prompt; nothing listed in time and
   a stopped read still remove it; a runtime reports the opening list and a
   Turn's change), `bytebite-code-opencode::engine_sessions`
   (`the_slash_menu_lists_opencodes_commands_and_follows_its_changes`: the
   draft's menu through the engine, then the list a runtime reports between
   Turns), and the unit test in `command_catalog.rs`. A no-prompt probe of
   the installed 2.4.5 (2026-12-07, a temp folder, the user's own
   configuration, a throwaway client outside the repo) saw the list 0.95 s
   after `session/new`, after its reply: `init`, `review`, `goal`,
   `automation`, `compact`, then the user's Skills by name, with
   descriptions; `session/close` and `session/delete` answered `{}`,
   `session/list` was then empty and the process exited 0. `goal` ("keep
   working until an objective is met") is listed like the rest; whether it
   makes OpenCode work on after its prompt, as children do, is not observed.
7. **Agent endpoint hook** (after GEN-300 slice 2). That slice adds
   `RuntimeLaunch::agent_endpoint: Option<AgentEndpointGrant {url,
   authorization}>` and the HTTP `McpServer` form to the ACP client; OpenCode
   tests that build a launch then fill the new field. When an attachment
   opens (`session/new` or `session/load`, never on a reused attachment), the
   adapter passes the grant as `mcpServers: [{type: "http", name, url,
   headers: [{name: "Authorization", value}]}]` through the same client call
   Antigravity uses. OpenCode advertises `mcpCapabilities {http: true, sse:
   false}` (observed 2026-12-06), and the GEN-300 findings saw it connect and
   send the header with no Turn. OpenCode names an MCP tool's permission
   action `<server>_<tool>`, and its base policy allows every action
   (permissions docs, read 2026-12-06). The launch rules ask only for `edit`
   and `shell`, so the app's own tools create no Request in any mode, as
   GEN-300 requires, unless the user's own rules ask for them. GEN-300's check
   that the header is not stored on disk rests on probe P3, which found no
   trace after `session/new` but did not cover a server that accepts the
   connection or `session/load`. Checks: GEN-300's per-adapter scripted cases
   repeated for the OpenCode peer.

   Built (2026-12-07) as planned, on Antigravity's path: `lib.rs` names the
   `opencode acp` process as the credential's origin (processes below it,
   OpenCode's server among them, are admitted by the endpoint's walk),
   passes the server in `session/new` and `session/load`, and on a refusal
   withdraws the credential and opens once more without it. Since D-76 the
   Full access policy already answers any request with Allow once and no
   Request, so no tool-name match was added; OpenCode's own base policy asks
   for none. Scrubbing needed nothing new (the shared ACP client and the
   stderr tail). Checks: `bytebite-code-opencode::agent_endpoint` (five cases: the
   conversation and a child, from a process below the root, answered as the
   Session with the ten tool requests each answered once and no Request; a
   cold resume's new credential and none on reuse; an echoed credential
   redacted; a refused entry; a Stop with a child working refusing the
   closing process and the next load getting a new credential), each failing
   on the previous adapter; `bytebite-code-engine`'s
   `a_target_offering_only_full_access_takes_only_a_full_access_caller`
   (coverage, passed on the existing ceiling); `process` and
   `engine_sessions` unchanged. Live once (spec, Acceptance scenarios): 0
   Requests, answered as the Session. Not covered: P3's question whether
   OpenCode stores the header on disk after a server accepted it or after
   `session/load` (no file search was run).
8. **M2 capability answers.** Write each answer in the specs and confirm it
   in the scripted or engine cases:

   | Capability | On OpenCode | Evidence |
   | --- | --- | --- |
   | Worktrees (GEN-74) | Works: provider-neutral; the worktree is the `cwd` | one `bytebite-code-opencode::engine_sessions` case in a worktree (engine suites use fake providers, adapter crates hold the engine-plus-peer cases) |
   | Notifications (GEN-41) | Works: driven by Requests and Turn ends | covered by engine notifications cases with any provider; one native check optional |
   | Usage-limit resume (GEN-72) | Unavailable for now: a failed prompt carries the provider's HTTP `status` and `retryAfterMs` (read from the 2.4.2 source), but no quota error was observed, so none is classified as a limit and no Resume is offered | spec line in `limit-recovery.md`; OL7 later if a quota error can be produced |
   | Slash menu (GEN-75) | Works (slice 6): commands, `compact` and Skills, all as command rows; no Skill pills | slice 6 |
   | Subagents (GEN-68) | Works (owner, 2026-12-06): child sessions as GEN-68 shows subagents | slice 4b; OpenCode row in `provider-subagents.md` |
   | Activity, archive, window close (GEN-77, GEN-45, GEN-76) | Work: provider-neutral | none beyond slice 4 |

   Usage-limit resume needs no words on screen (decision B): the specs
   record that Resume is not offered for OpenCode Sessions.

   Done on 2026-12-09. Each answer is now in its owning spec and in the
   [OpenCode spec](../specs/opencode.md#capabilities)'s capability table,
   checked against the source:
   - Worktrees: written into
     [session worktrees](../specs/session-worktrees.md#invariants)
     (invariant 9). New case
     `a_session_in_a_new_worktree_runs_opencode_in_the_worktree` in
     `bytebite-code-opencode::engine_sessions`: a Project in Git, a new worktree
     from `main`, one Turn on the scripted peer; `opencode acp` is started
     in the worktree (its folder recorded by the test's wrapper), and
     `session/new` names it as `cwd`, not the Project's folder. Passed
     through the engine runner, and failed with the engine's
     `launch.workspace = workspace` in `session_worktrees.rs` removed
     (the process then started in the Project's folder); restored.
   - Notifications: a line in [notifications](../specs/notifications.md#invariants)
     that the rules read no provider (the desktop rules name none), and
     that OpenCode, which reports no Turn limit (`limit: None` in
     `turn.rs`), notifies a quota error as a failure.
   - Usage-limit resume: already in
     [limit recovery](../specs/limit-recovery.md) (OpenCode paragraph);
     the adapter sets no Turn limit.
   - Slash menu and subagents: already in [slash menu](../specs/slash-menu.md)
     and [provider subagents](../specs/provider-subagents.md) (slices 6
     and 4b).
   - Activity, archive, window close: one line each in
     [activity view](../specs/activity-view.md#invariants),
     [archive](../specs/session-archive.md#invariants) and
     [window close](../specs/window-close-and-quit.md#invariants); their
     code names no provider except the card's mark, which maps OpenCode.
   Not run: a native notification check (optional in the table).
9. **Native and live acceptance.** Live OL1–OL5 ran with slice 4 through the
   engine on 2026-12-07 (spec, Acceptance scenarios); OL6 ran with slice 4b
   the same day.
   Scripted native cases (name, then run only
   these, after saying so): OC1 an edit approval answered Allow once; OC2 a
   question form answered on one card; OC3 Stop during an approval, with no
   answer written to the withdrawn request; OC4 a denial ending the Turn with
   its notice; OC5 a subagent shown and opened. Live cases OL1–OL6 against the
   installed CLI on `opencode/deepseek-v4.1-flash-free` at `low` (owner,
   2026-12-06): first message and follow-up; restart and resume
   (`session/load` and a follow-up after it); one approval each way; Stop
   during a command with process cleanup; one question; one delegation to a
   subagent, with Stop while it runs. They also settle the live unknowns in
   P4. None was run for this plan.

   State on 2026-12-09, read from `tests/native`: one scripted native case
   is built, `opencode` in `ui-parity.mjs` (`openCodeStates` in
   `opencode-app.mjs`, the peer's `subagent-stop` scenario). It chooses
   OpenCode, checks the model picker and that Full access is the one mode
   with no Plan, sends a Turn whose subagent is shown working, Stops it
   (the Turn ends Interrupted, the process is closed with no
   `session/cancel`, the subagent shows done), sends a follow-up that loads
   the conversation in a new process and completes, and shows the
   Providers row, with four design pairs. The lead ran `--ui-parity --case
   opencode` on 2026-12-09 at `364b0137`: passed. Against OC1–OC5:
   - OC5 is built in part: the subagent is shown and stopped, but no case
     opens its detail.
   - OC2 (a question answered on one card) is not built.
   - OC1 (an edit approval answered Allow once), OC3 (Stop during an
     approval) and OC4 (a denial ending the Turn) are not built, and since
     D-76 do not occur as written: in Full access, OpenCode's only mode,
     the adapter answers every request that offers Allow once itself, as
     every observed request does, so no approval card reaches the user
     (only a request without that option would be shown, which the peer
     does not script). Stop with a question pending is covered only by the engine
     case `stop_during_a_question_cancels_its_request_without_an_answer`.
   On December 14 the scripted `opencode` case switched to
   `subagent-stop-question`. It opens the working child's command (OC5)
   and answers a question on one card after the stopped Session loads in
   another process (OC2). It checks both the answer frame and saved receipt.
   At that point OC1, OC3 and OC4 assumed a mode excluded by D-76.
   GEN-306 restored Manual on December 16. On December 23 the scripted
   Windows app wrote the approved file, left it absent on Decline and
   stopped a pending approval without sending another decision.

### Scripted peer cases (`bytebite-code-scripted-opencode`)

As Antigravity's, plus OpenCode's own: fragmented lines; number request ids;
an approval allowed once and one denied (prompt ends `cancelled`, Turn
Interrupted with the notice); Accept edits answering an edit and showing a
command; Full access answering both; a form with `q0`/`q0_custom` answered
under native keys; Stop during an approval, a form and a command, each
followed by `$/cancel_request` and no answer written; a `$/cancel_request`
without Stop; effort acknowledged only by the following update; a
`session/load` that replays history before its reply and keeps the model; a
missing conversation answered with `-32602`; a process that exits without a
result; malformed frames; checks without a conversation; the launch
environment holding the rules and no other OpenCode configuration written.

## Risks and unknowns

Settled today by the [probes](#probes-run-for-this-plan):

- `opencode models` starts the detached background service; `opencode
  --standalone models` lists the same ids and leaves no process.
- `opencode --version` prints `opencode v2.4.2`.
- `session/new` emits `available_commands_update` without a prompt, and
  `session/close` plus `session/delete` remove the conversation from
  `session/list`.
- A missing conversation on `session/load` is `-32602` "Invalid params:
  session not found: <id>".
- `opencode acp` with the planned rules in `OPENCODE_CONFIG_CONTENT` starts,
  opens a session and exits 0 when its input closes, starting no background
  service. (That the rules take effect was observed in the GEN-288 probes.)

Settled by P1–P3 on 2026-12-06 (commands in
[Probes run for this plan](#probes-run-for-this-plan), all with temp OpenCode
folders):

- **P1, rule ranking: the risk is real.** `debug config` lists the sources
  global, then project, then `OPENCODE_CONFIG_CONTENT` last, and `debug agents`
  shows `build`'s resolved rules in that order: base policy, the user's `shell
  rm *` deny, the project's `edit secret/*` deny, then the app's `edit *` and
  `shell *` asks. With the last match winning (docs), the app's asks override
  the user's denies, and Full access would allow what the user denied. P1 also
  found a second effect: `plan`'s own `edit *` deny comes *before* config
  rules, so the app's `edit * ask` turns Plan from read-only into asking. An
  inline value that repeats the user's denies after the asks and adds
  `agents.plan.permissions` resolves with the denies last and Plan read-only
  again (agent rules are appended after the inline global rules). The
  resolved order was read; a live request under it was not.
- **P2, no provider set up:** `opencode --standalone models` with empty
  folders lists ten free `opencode/…` ids and exits 0, and `session/new`
  succeeds without `authenticate`. So `models` does not prove a sign-in, and a
  fresh install always has models; the "signed out" state cannot come from
  the model check. A fresh setup also sent a `config_option_update` right
  after `session/new` with no change asked.
- **P3, MCP headers on disk:** `session/new` with an HTTP `mcpServers` entry
  carrying a fake `Authorization` header made OpenCode call the local
  listener (`server/discover`, header matching) before replying. A byte search
  of the temp home, config, data (including `opencode.db` and its WAL and the
  log), state and cache folders found no trace of the fake value. Not covered:
  a server that accepts the connection (the listener answered 401) and
  `session/load`.

Still open (needs prompts):

| # | Unknown | Why it matters | Probe |
| --- | --- | --- | --- |
| P4 | Live only (the owner allows `opencode/deepseek-v4.1-flash-free` at `low`; each run still needs the lead's word): answering a question form; a follow-up after `session/load`; editing an existing file (old text in the diff); how a denial cancels other pending requests (the docs say a reject rejects every pending request of the session); a quota error's shape; the subagent points listed under [Subagents on OpenCode](#subagents-on-opencode) | Slices 4 and 4b, GEN-72 | OL1–OL6 |

Other risks:

- **The spec presumed more shared code.** Slice 4 either extracts Request and
  form handling into `bytebite-code-acp` or copies it; both are workable, the copy
  leaves debt.
- **A user's own `OPENCODE_CONFIG_CONTENT`** in the app's environment would
  be replaced by the app's value. Rare; the adapter could merge the user's
  `permissions` before its own, decided with P1.
- **Saved approvals** ("Allow always" chosen earlier in OpenCode's own UI) are
  project `allow` rules and can make Manual not ask for those actions. The
  app never saves one itself.
- **Many models.** A user with several providers in OpenCode may list
  hundreds of ids; the model picker has search and one group per harness, so
  no new surface, but check performance in slice 3 with a long scripted list.
- **Skills.** The slash menu spec lists no OpenCode Skills, while T3 Code
  reads `.opencode/skills` and `~/.config/opencode/skills` among its generic
  roots. Under D-50 that spec row may need the T3 behavior; that is the slash
  menu spec's owner's change, not this plan's. (Slice 6, 2026-12-07:
  OpenCode 2.4.5 lists its Skills by name among its commands and runs one
  named by `/name`, so they are offered as command rows; marking them as
  Skill pills would need folder discovery as for Antigravity.)

## Design

Covered by approved composites, with OpenCode as one more provider row and no
new layout:

- Settings → Providers rows (`settings/provider-management` fixture): mark,
  command, version or missing hint, Check again. Antigravity was added the
  same way.
- Provider setup and first run (`onboarding` fixture) and the New session
  harness strip (`new-session` `providerPickerOpen`).
- The model picker (`composer/model-options-picker`): search, one group per
  harness, a model with no effort levels (the Haiku sample) and with levels.
- Approval cards with Allow once and Deny, question cards, Stop and notices,
  as for Antigravity.

Missing:

- **The OpenCode mark.** The owner chose OpenCode's own icon, drawn
  monochrome like the other marks (2026-12-06). Slice 3 adds it as
  `assets/provider-marks/opencode.svg` (a single-color shape the mask paints),
  records its source in `THIRD_PARTY_NOTICES.md`, and checks it beside the
  other marks in the provider fixtures.
- **Effort appearing after a first Session.** No new surface: the effort
  control is absent, then present. No notice is planned.
- **Subagents** reuse GEN-68's approved rows and panel with OpenCode's mark;
  no new surface.

## Owner answers and decisions

Answered by the owner on 2026-12-06 (relayed by the coordinator), and recorded
in the spec's Owner decisions 4–7:

1. **Mark:** OpenCode's own icon, drawn monochrome like the other marks.
2. **Live model:** `opencode/deepseek-v4.1-flash-free` at `low`.
3. **Subagents:** "unavailable on OpenCode" rejected. OpenCode delegates to
   child sessions, so subagents must work as GEN-68 shows them for the other
   providers (slice 4b).
4. **Full access:** plain full access, launched without the app's ask rules;
   the owner accepts that it does not preserve the user's own deny rules.
   Manual still passes the ask rules. (Without the app's rules OpenCode itself
   still enforces the user's denies; the adapter answers what asks.)

Decided by the lead session on 2026-12-07 under the owner's standing
instruction for that run (the lead decides questions that follow from
existing rules and informs the owner), and recorded in the spec's Owner
decisions 8 and 9:

- **A. The user's rules in Manual.** P1 showed the app's asks come after the
  user's own rules, so a denied action would ask instead. In Manual and
  Accept edits the launch value repeats each of the user's global and project
  rule lists in full and in order after the app's asks (read at launch), with
  one change: an allow covering `edit` or `shell` asks instead, so Manual
  still asks. Plan shares that launch and repeats the user's own
  `agents.plan` rules after its read-only policy. Every other agent's rules
  the user configured are repeated the same way as that agent's rules
  (decided by the lead on 2026-12-07, built with slice 4b): agent rules rank
  after the app's asks, so a user's `agents.build` allow made Manual run
  commands without asking (observed with 2.4.5 in temp configuration).
  Agents defined in Markdown files are not listed by `debug config` and are
  not covered (spec, Runtime modes). (The slice 4 build reads
  them from `opencode --standalone debug config` instead of `debug agents`;
  see slice 4.) Decided by the lead on 2026-12-07 after the third outside
  review: the first build repeated only the denials, which made a denial win
  over an allow the user wrote after it and let the app's Plan policy win
  over a user's own Plan denial (observed with 2.4.5 in temp configuration).
  Decided by the lead on 2026-12-07 after the fourth outside review: Plan's
  inline rules also repeat, after its policy and before the user's own
  `agents.plan` rules, every global and project denial covering `edit`,
  narrowed to `edit`, so a global `edit *` or `* *` deny is not overridden
  by the policy's allow of Plan's folder; allows and asks are not repeated
  there (spec, Runtime modes).
- **B. Usage-limit resume on OpenCode.** Resume after a usage limit is not
  offered for OpenCode Sessions. The specs record it; no new screen copy.

Decided by the owner on 2026-12-07 (D-76; spec decision 10), which replaces
answer 4's Manual part and decision A:

- **C. Full access only.** OpenCode offers one mode, Full access, and no
  Plan. The launch rules, the `debug config` read and the per-mode reuse keys
  are removed with their tests and scripted-peer parts; a stored Session or
  draft in a mode its provider no longer offers continues in the provider's
  default modes (engine, `default_runtime_mode::offered`).
- **D. Stop reaches children.** A Stop while children are open closes the
  process; the children settle Interrupted, and the next Turn resumes with
  `session/load`. Stopping a child's background task does the same.
- **E. A working background child keeps its runtime** through an `agent`
  background task per child, so neither the 30-minute quiet limit nor the
  quiet cap closes it.
- **F. The mark is dimmed** (one colour, lower fill opacity).

## Subagents on OpenCode

Read on 2026-12-06 from the JavaScript embedded in the installed 2.4.2 binary
(`strings` over `~/.opencode/bin/opencode`, searched for
`child-session-updates`, `opencode/session/child_update` and
`opencode/child-session`). Observed with 2.4.5 on 2026-12-07 (GEN-302 slice
4b; [findings](../reference/opencode-protocol-findings.md#child-sessions-observed-245)):
the shapes below held, with the corrections under "Observed" at the end of
this section.

**What OpenCode sends.**

- A child is a session whose `parentID` is the client's session or a known
  child; `depth` is 1 for a direct child, its title is the child session's.
  The child is tracked from its `session.created` event.
- **With the opt-in** (`clientCapabilities._meta["opencode/child-session-updates"]:
  true`), every child reports through the extension notification
  `opencode/session/child_update` with params `{rootSessionId,
  childSessionId, parentSessionId, depth, title?, type, …}`:
  `type: "status"` with `status` `created`, `running`, `completed`,
  `interrupted` or `failed` (plus `error`); and `type: "update"` with
  `update`, the child's own session update (message and thought chunks, tool
  calls). In each update `_meta["opencode/child-session"]` is `{id, parentID,
  depth, title?}`; tool call ids are `<childSessionId>:<toolCallId>` and
  titles are `<child title>: <title>`.
- **Without the opt-in**, only children started in the current Turn send
  their updates, as ordinary `session/update`s of the parent with the same
  `_meta` and prefixes, and no status changes arrive.
- A child's `permission.asked` and question form are asked of the client
  while the child is open, through the same `session/request_permission` and
  `elicitation/create` as the parent's.
- The Turn's state counts open children (`openChildren`), so a prompt may not
  finish while a child runs; not confirmed.

**What the build needs** (slice 4b, on GEN-68's `ProviderEvent::Subagent` and
`ProviderEvent::Child`, both on `main`):

1. A fourth client addition in `crates/bytebite-code-acp/src/session.rs`: let
   `initialize` carry extra client capability `_meta` (an additive method or
   parameter; Antigravity unchanged). The adapter opts in.
2. In `crates/bytebite-code-opencode/src/subagent.rs` (new), parsing of
   `opencode/session/child_update` in the Turn loop: `created` → a
   `SubagentEvent` with `reference = childSessionId`, `parent =
   parentSessionId` when it is not the root, `title`; later statuses → its
   state (`completed`, `interrupted`, `failed` with the error as `failure`);
   `update` → the ordinary item mapping wrapped in `ProviderEvent::Child`.
   Facts OpenCode does not report go into `unreported`.
3. The child's brief, role and result from the parent's delegating tool call
   (OpenCode's `subagent` permission action names the target agent; the
   tool's name and fields are not yet seen).
4. Requests whose tool call id carries a child prefix are attributed to that
   child, as GEN-68 does for Antigravity, and Stop cancels children with the
   Turn.
5. A scripted peer that emits these notifications, and OC5 and OL6.

**Needs a live probe** (OL6, on the owner's model at `low`): the
delegating tool's name and fields; the exact params of each status and
update; whether a child's request carries the prefix and the root
`sessionId`; whether the prompt waits for open children; what Stop does to a
running child; whether a child's work replays on `session/load`.

**Observed** (2026-12-07, OpenCode 2.4.5, three probe runs once each and
live OL6): the tool is `subagent` (kind `think`) with input `{agent,
description, prompt}` and returns at once naming the child in
`rawOutput.metadata.sessionID`; `created` arrives while it runs, `running`
after it; a child's request has the root `sessionId`, the prefixed id and
the child's `_meta`; **the prompt does not wait for its children**, and
**Stop ends the prompt but not a child**, which runs to its own end; after a
child ends OpenCode wakes the conversation, whose reply arrives with no
prompt and no end signal; `session/load` replays none of a child's work. So
"Stop cancels children with the Turn" (step 4 above) does not hold: the
build marks a child still working as background work, as GEN-68 does for a
child that outlives its Turn.

**Open points for the lead** (from the build; each changes product
behaviour). Points 1 and 3 are closed by D-76 as noted, and point 4 no longer
arises:

1. *A child's approval between Turns is refused.* A child usually asks
   after its Turn ended (observed: the first request 1.2 s after the prompt
   result), and GEN-68 refuses a background child's Request between Turns,
   so in Manual and Accept edits a child cannot run a command or edit that
   asks. Options: keep the parent's Turn open while its children run (a
   departure from T3 Code, which shows them as background work with a later
   run), or let the engine answer a background child's Request between
   Turns (a GEN-68 change). (2026-12-07, D-76: with Full access the only
   mode, OpenCode asks only where the user's own rules ask; such a request
   between Turns is still refused.)
2. *The conversation's reply after a child ends is not shown.* T3 Code shows
   it as a provider-started run; over ACP it has no prompt and no end signal,
   so a provider-origin Turn could not be settled. It stays in OpenCode's own
   history.
3. *A background child does not hold the runtime.* It is not carried by a
   background task of kind `agent`, so the idle runtime can still be closed
   after 30 minutes or by a change of launch (Full access), which ends the
   child unseen (its entry then shows lost). Emitting an `agent` background
   task per child would hold it; no `Stop` reaches an OpenCode child, so
   "Stop tasks and send" could not end one. The fourth outside review adds
   that OpenCode caps quiet runtimes (five, `caps_quiet_runtimes`), so
   finishing Turns in five other Sessions can close an idle OpenCode
   runtime while its child still works, not only after 30 minutes.
   (Closed 2026-12-07, D-76: each child still working after its Turn is an
   `agent` background task, which holds the runtime; stopping it closes the
   process, since OpenCode's cancel cannot end a child.)
4. *Agents defined in Markdown files* are not listed by `debug config`, so
   their own rules are not repeated in Manual (see decision A). (Moot since
   D-76: no rules are passed.)

## Probes run for this plan

All on 2026-12-06 with `~/.opencode/bin/opencode` 2.4.2, in `/tmp`. No prompt
was sent and no model was called.

1. `opencode --version` → `opencode v2.4.2`. `opencode --help`, `opencode acp
   --help`, `opencode models --help`, `opencode debug --help`, `opencode
   session --help`, `opencode mcp --help`: read the flags (root and `models`
   accept `--standalone` and `--server`; `acp` only `--login`; `debug config`
   lists configuration sources). No background service ran afterwards
   (`ps`).
2. `opencode models` → twelve `opencode/…` ids, 0.7 s. Afterwards `ps` showed
   `opencode serve --service` with parent 1. Stopped with `opencode service
   stop`; `ps` confirmed it gone.
3. `opencode --standalone models` and `opencode models --standalone` → the
   same ids; no process left (`ps`).
4. A throwaway Python client (`python3 -I`, script kept outside the
   workspace, not committed) ran `opencode acp` in the empty folder
   `/tmp/gen302-probe-ws` with `OPENCODE_CONFIG_CONTENT` set to
   `{"permissions":[{"action":"edit","resource":"*","effect":"ask"},{"action":"shell","resource":"*","effect":"ask"}]}`
   and sent, in order: `initialize` (version 1, no fs or terminal, form
   elicitation, `clientInfo` `bytebite-code`); `session/new {cwd,
   mcpServers: []}`; `session/set_config_option` model
   `opencode/deepseek-v4.1-flash-free`, then effort `low`, then mode `plan`;
   `session/load` for the made-up id `ses_doesnotexist000`; `session/list`;
   `session/close`; `session/delete`; `session/list`; then closed its input.
   Results: the `initialize` reply matched the findings (`loadSession`,
   `close`, `delete`, `fork`, `list`, `resume`, `mcpCapabilities {http:
   true, sse: false}`, steering in `_meta`); `session/new` returned model and
   mode options with display names (for example `opencode/DeepSeek V4.1 Flash
   Free`) and, after its reply, an `available_commands_update` (`init`,
   `review`, `goal`, `automation`, `compact`); setting the model added
   `effort` (`low`, `high`, `max`, `default`, current `default`); the effort
   reply itself reported `low`; mode `plan` was acknowledged; the bogus load
   failed `-32602` "Invalid params: session not found: ses_doesnotexist000"
   with `data.sessionId`; the first list showed the probe session, close and
   delete answered `{}`, the second list was empty; the process exited 0
   with empty stderr; no background service ran afterwards and the folder
   stayed empty. The probe session was deleted by the probe itself.

Not run: `session list`, `service status` and anything that sends a prompt.

P1–P3, approved by the lead and run the same day. Each ran under `env -i`
with only `PATH=/usr/bin:/bin` and `HOME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`,
`XDG_STATE_HOME` and `XDG_CACHE_HOME` pointed at a fresh `mktemp -d` folder
under `/tmp`, so OpenCode read none of the user's configuration. No system
configuration (`/Library/Application Support/opencode`) or managed preference
exists on this machine (checked by name only). The folders were removed
afterwards, and `ps` showed no OpenCode process left.

5. P1: a fake global `opencode.json` with `{"action":"shell","resource":"rm
   *","effect":"deny"}`, a fake project `opencode.json` in the workspace with
   `{"action":"edit","resource":"secret/*","effect":"deny"}`, and
   `OPENCODE_CONFIG_CONTENT` with the app's `edit *` and `shell *` asks. Ran
   `opencode --standalone debug config` and `opencode --standalone debug
   agents` (only the `build` and `plan` permission lists were printed). Then
   `debug agents` again with a candidate value that repeats both denies after
   the asks and adds `agents.plan.permissions` (`edit *` deny, `edit
   ~/.opencode/plan/*` allow).
6. P2: `opencode --standalone models`, then the no-prompt client sending
   `initialize` and `session/new {cwd, mcpServers: []}` with empty folders.
7. P3: a local Python listener on `127.0.0.1:47391` answering every POST with
   401 and logging only the JSON-RPC method and whether the header matched;
   the no-prompt client sent `initialize` and `session/new` with
   `mcpServers: [{type: "http", name: "bytebite", url:
   "http://127.0.0.1:47391/mcp", headers: [{name: "Authorization", value:
   "Bearer <fake>"}]}]`; then `grep -rla` over the whole temp folder for the
   fake value.

## Next step

GEN-68 and GEN-300 slice 1 are on `main` (2026-12-06), and slice 1 here
followed on 2026-12-07 (fast-forward ending at `97613415`); `pnpm check
--quick` passed on the merged tree (`artifacts/check/2026-12-06T23-19-19.439Z`).
Slice 2 followed on 2026-12-07 (see its entry under [Slices](#slices)), and
slice 4, Turns, the same day, beside slice 3's rows. With Turns working and
the rows built, OpenCode was registered in `main.rs` beside Antigravity,
and slice 5 followed with Turn usage and the Stop fix, and slice 4b with
OpenCode's subagents. The owner's D-76 (Full access only, Stop ending
children, background children holding the runtime, a dimmer mark) followed
the same day. Slice 6, the slash menu's list, and slice 7, the agent
endpoint, followed. Slice 8's capability answers were completed on
2026-12-09. See slice 9 for the December 14 scripted coverage and the
remaining live and visual review.
Questions A and B are decided (see
[Owner answers and decisions](#owner-answers-and-decisions)).

## Implementation review

- **`Job::drop` audit (2026-12-09):** every place an uncleaned `Job` is
  dropped was checked for a panic, a held async worker or a provider
  process left running. No defect found; nothing changed but a test
  (`an_uncleaned_job_cleans_up_wherever_it_is_dropped`, which fails if the
  flavor check is removed). Verified:
  - *Panic:* `block_in_place` panics only when the current runtime is
    single-threaded (or a `LocalSet`, which nothing here uses). `Job::drop`
    and `Cleaning::drop` call it only when the current handle is
    multi-threaded; on that runtime's workers, its blocking threads and in
    its `block_on` it runs the cleanup inline without panicking. The one
    production `current_thread` runtime, the provider admission thread
    (`begin_admission`), takes the inline arm.
  - *Ordinary cancelled read:* a slash menu or model list read is a spawned
    task, so its future is dropped at an await point on a worker of the
    app's multi-threaded runtime, with no engine lock held (a `std` guard
    cannot cross an await in a spawned task). The cleanup runs there while
    `block_in_place` hands the worker's other tasks to a new thread, so
    nothing else waits; the registry write takes the engine lock without
    deadlock. A read cut during `cleanup_async` waits for its blocking
    cleanup the same way.
  - *Quit:* reads still running at `CATALOG_READ_GRACE` (2 s) are aborted
    and their handles awaited; a handle resolves only after the dropped
    future, and so the cleanup, has finished, so Quit waits for the process
    to end (cleanup's own deadline is 2 s, plus a Claude exit grace).
    Only if the host's 10 s `SHUTDOWN_LIMIT` passes first is the shutdown
    future dropped: `AbortOnDrop` then only asks the reads to stop, and
    `app.exit` can cut a cleanup short. Its runtime record is removed only
    by a successful cleanup, so startup recovery reaps the process at the
    next launch; that bounded case is accepted, not fixed.
  - *Admission at Quit:* a version check cancelled mid-probe drops its
    `Job` on the admission thread, which cleans up inline before
    `finished` is signalled, so Quit's wait covers it. Cut during
    `cleanup_async`, the cleanup finishes on its blocking thread after
    `shutdown_background`, which Quit does not wait for; the probe's
    processes are already stopped and killed by then in practice, and
    any runtime record left is reaped at the next launch.
- **Sixth outside review (2026-12-08,
  `artifacts/night-shift/gemini-review-6.md`, local), process, transport and
  adapter part:** fixed with a test that failed before each behaviour fix:
  a request dropped mid-write spends its JSON-RPC id, so the next request
  never shares it; the ACP and Claude idle waits send what a dropped write
  left before waiting, keep one process-check timer across waits, and
  Claude's input frames stay whole as ACP's do; a write the agent never
  takes keeps its stderr detail; a stale task Stop no longer marks a reused
  OpenCode runtime stopped for good; a failed or closing Turn carries no
  child; a child created after Stop's cancel ends with that Stop; a Stop
  before the prompt marks its runtime closing before the Turn settles, so
  it never evicts a quiet runtime; a forgotten child working again gets a
  task of its own; a stopped list read opens no conversation and ends
  inside Quit's 2 s wait (2.74 s before with a slow removal). The Quit and
  Claude process findings (GEN-298) are in the
  [Claude spec](../specs/claude-code.md#ending-a-claude-process). A written
  line no longer keeps its buffer (4 MiB to at most 64 KiB). Refuted: the
  per-call idle timer's cost (a timer is microseconds; the real fault was
  the check put off, fixed). Left: the blanket `CLAUDE_CODE_*` filter,
  which makes a terminal start match a Dock start; narrowing it to the
  agent session's own variables is the owner's choice. The delegated-task,
  desktop, `task_answer` and agent endpoint findings belong to GEN-69 and
  GEN-300.
- **Fifth outside review (2026-12-07,
  `artifacts/night-shift/gemini-review-5.md`, local), OpenCode part:**
  fixed with a test that failed before each behaviour fix: every line the
  ACP client writes reaches the agent whole even when its caller is dropped,
  so a refusal between Turns is never torn or lost
  (`bytebite-code-acp::dropped_write`); the wait between Turns reads one frame at a
  time and keeps one exit timer for the runtime's life; a Stop after a reused
  runtime applied the next Turn's settings and before its prompt reaches the
  runtime, which ends open children and closes; every task carrying a child
  that a Stop ended ends Stopped, also the other child's and an earlier
  Turn's child's when a later Turn is stopped (events a closing Turn buffered
  are now ingested before its attachment closes, so they are no longer lost);
  a child first seen or working again between Turns is carried by its own
  task; the runtime forgets all but the 256 children that ended last. OL6
  live now stops the child's task between Turns and passed once (spec,
  Acceptance scenarios). Left: `Job::drop` on a `current_thread` runtime
  still cleans up inline, since offloading would let a drop return before
  its cleanup (the provider admission thread runs such a runtime too; see
  the `Job::drop` audit below); the remaining model-option
  clones, since a learned change is rare and an unchanged report stays near
  2 ms (review 4). The delegated-task, archive and `queue_delivery` findings
  belong to GEN-69.
- **Fourth outside review (2026-12-07,
  `artifacts/night-shift/gemini-review-4.md`, local), OpenCode part:**
  fixed with a test that failed before each behaviour fix: a probe dropped
  by Stop or Quit cleans up without holding an async worker
  (`block_in_place` in `Job::drop`, Quit still awaits it); model reports
  and the catalog are read in linear time (3003 models, debug build:
  catalog 33.1 to 6.2 ms, an unchanged report 40.4 to 1.9 ms, prune 19.4
  to 1.8 ms); a report that drops the draft's effort keeps its model at
  the default effort or none; a user's global edit denial holds in Plan
  (lead decision, spec Runtime modes); a child's reports while a later
  Turn's settings are applied are kept (also slice 4b's known gap); a
  launch cut short by its Turn no longer blocks the next launch's brief;
  a no-op `subagent` update no longer splits the reply; per-child state
  (diffs, denials, questions, open launches) is released when the child
  ends, and child updates are read without copying them. The background
  child that does not hold the runtime, with the quiet-runtime cap, stays
  with the owner (open point 3). The `send_message` findings belong to
  GEN-69.
- **Slice 4b state:** `review required`. Built and checked on 2026-12-07
  (see slice 4b); no independent review yet. Points for the reviewer: the
  runtime keeping frames between Turns when it has a background channel
  (no unobserved drain), the launch-to-child linking, children marked
  background at every Turn end, and the four open points.
- **Slice 5 state:** `review required`. Built and checked on 2026-12-07
  (see slice 5), with Turn usage (`7b2e515a`) and the fix that settles tool
  calls a stopped Turn leaves open (`c5d35b33`); no independent review yet.
  Points for the reviewer: the report merged without a catalog revision
  change, `default` offered as an effort, the seeded live store, and both
  ACP Turn loops now reading updates after Stop.
- **Slice 4 state:** `review required`. Built and checked on 2026-12-07 (see
  slice 4); no independent review yet. Points for the reviewer: the code
  moved into `bytebite-code-acp` (Antigravity's suites passed unchanged), Stop
  writing nothing to open requests and answering only requests still open at
  the prompt's end, and the launch value per mode.
- **Slice 1 state:** `review required` for the fixes made after the review of
  `2685ae90`. All six findings are fixed, slice 1 is on `main` since
  2026-12-07, and `pnpm check --quick` passed on the merged tree
  (`artifacts/check/2026-12-06T23-19-19.439Z`).
- **Last review:** Gemini 4 Neon High, 2026-12-06, on `2685ae90`; report in
  `artifacts/m2-night/gemini/gemini-gen302-slice1.md` (local). Antigravity's
  path was found unchanged.
- **Fixed (2026-12-07):**
  - High, an update before the reply overriding a disagreeing reply:
    `set_config_option_with_update` now waits for the reply through `call`,
    like `set_config_option`, and only after a stale reply reads updates;
    earlier ones confirm nothing. The `SettingWait` state machine is gone.
  - Medium, the post-reply bound reset by a repeated reply and outrun by
    buffered frames: the wait after the reply is one `timeout` around its
    whole loop, started once; repeated replies are ignored. Not the suggested
    `replied.is_none()` guard and pinned sleep: removing the state machine
    makes both unnecessary.
  - Medium, no end-to-end test: `tests/setting_update.rs` (five cases). The
    update-before-reply and repeated-reply cases failed on `2685ae90`.
  - Medium, the launch test: it now replaces the inherited `HOME` with two
    values at once; keeping inherited values (`or_insert`) makes it fail. The
    test that exercised only the unchanged `spawn` is removed.
  - Low, a malformed `$/cancel_request`: `withdrawn_request` takes the params
    after the caller matches the method and returns an error, like the other
    parsers.
  - Low, launch values: an empty name, `=` or NUL in a name, NUL in a value,
    or a name equal to the home variable is refused before launch.
- **Declined:** none. Left as known limits: ACP updates carry no request id,
  so an update from an earlier change that arrives after this change's stale
  reply still confirms it; the post-reply wait is bounded the same way as
  `call` (a timeout around the loop), which relies on Tokio's cooperative
  budget for a peer that floods frames.
