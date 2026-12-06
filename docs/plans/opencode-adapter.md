# OpenCode provider adapter

Status: draft

Build plan for [GEN-302](https://linear.app/gencberke/issue/GEN-302). The
behavior is the agreed [OpenCode spec](../specs/opencode.md); the owner's
choices are [D-74](../decisions.md#d-74-opencode-is-in-m2-over-acp-asking-in-manual).
Evidence is in the [protocol findings](../reference/opencode-protocol-findings.md)
and in [Probes run for this plan](#probes-run-for-this-plan). Written on
2026-12-06 on branch `gen-302-opencode` from `main` `1374b036`; no code exists
yet.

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
limits and usage history, title generation, OpenCode subagents as child work.

**Completion owner:** the implementer named on GEN-302. **Dependencies:**
GEN-68 for slices 4 and 5 (see [Overlap](#overlap-with-gen-68-and-gen-300)),
GEN-300 slice 2 for slice 7, the owner's answers to
[Owner questions](#owner-questions) for slices 3, 8 and 9.

## Code map

### Where the ACP pieces live today

| Piece | Location |
| --- | --- |
| ACP client: JSON-RPC over newline-delimited stdio, `Connection::spawn`, `call`, idle fencing, cleanup | `crates/sphyrna-acp/src/connection.rs` |
| `initialize`, `session/new`, `session/load`, `session/set_config_option`, `session/prompt`, `session/cancel`, `ConfigOption` | `crates/sphyrna-acp/src/session.rs` |
| `session/update` parsing, `ToolCalls` | `crates/sphyrna-acp/src/session_update.rs` |
| Permission request and answers; form elicitation and answers | `crates/sphyrna-acp/src/permission.rs`, `elicitation.rs` |
| The process: owned job, launcher, environment, probes | `crates/sphyrna-runtime/src/lib.rs` (`Job::spawn*`, `spawn_mode`), `probe.rs`, `executable_search.rs` |
| Antigravity provider, checks, attached runtime, settings application | `crates/sphyrna-antigravity/src/lib.rs` |
| Antigravity Turn loop: prompt, Stop, answers, items, usage | `crates/sphyrna-antigravity/src/turn.rs` |
| Request bookkeeping, question forms (`q1`/`_other`), approvals | `crates/sphyrna-antigravity/src/request.rs` |
| Tool call → Item, edit diffs, prompt blocks, modes, version floor | `tool_item.rs`, `edit_patch.rs`, `attached_input.rs`, `permission_mode.rs`, `compatibility.rs` in the same crate |
| Slash menu read through a throwaway conversation | `crates/sphyrna-antigravity/src/command_catalog.rs` |
| Scripted ACP peer (`--version`, `models`, `acp`) | `crates/sphyrna-provider-test-support/src/bin/sphyrna-scripted-antigravity.rs` |

So the provider-neutral client is the wire layer only. The Turn loop, Request
bookkeeping and question form mapping are inside the Antigravity crate, not in
the client the spec's Structure section describes (correction in the spec).

### What the client needs

The spec names one addition, `$/cancel_request`. Reading the client shows
three, all in `sphyrna-acp` and `sphyrna-runtime`:

1. **Withdrawn requests.** `decode` already accepts `$/cancel_request` as an
   ordinary notification, so nothing fails today; the missing part is its
   meaning. Add a parser `cancel_request(params) -> Option<Value>` returning
   the withdrawn request id (exactly as the agent sent it) beside
   `permission_request` and `form_elicitation`. Files:
   `crates/sphyrna-acp/src/cancel_request.rs` (new), `crates/sphyrna-acp/src/lib.rs`.
2. **A setting acknowledged by the following update.** `set_config_option`
   requires the reply to report the requested value and `call` drops every
   notification meanwhile. OpenCode once reported a new effort only in the
   following `config_option_update` (findings). Accept the value from the reply
   or from a `config_option_update` for that session that arrives within a
   short bound after it; anything else is refused as today. Antigravity keeps
   its behavior because its reply already reports the value. File:
   `crates/sphyrna-acp/src/session.rs`.
3. **A launch environment value.** `Connection::spawn` and `Job::spawn` take
   only `home_environment: Option<(&str, &Path)>`, a directory that must exist.
   `OPENCODE_CONFIG_CONTENT` is a JSON string. Add one entry point that also
   takes `&[(&str, &str)]` values set after the inherited environment, so
   existing callers (Codex, Claude Code, Antigravity) do not change. Files:
   `crates/sphyrna-runtime/src/lib.rs` (`spawn_mode` and the non-macOS stub),
   `crates/sphyrna-acp/src/connection.rs`.

GEN-300 slice 2 adds the HTTP `mcpServers` form to `new_session` and
`load_session` in the same `session.rs`; see [Overlap](#overlap-with-gen-68-and-gen-300).

### How a provider is wired today

| Layer | Codex, Claude Code, Antigravity | OpenCode follows |
| --- | --- | --- |
| Instance and registry | `apps/desktop/src-tauri/src/main.rs` registers `default` (Codex), `claude` and `antigravity` in the `ProviderRegistry`; named profiles exist only for `ProviderDriver::{Codex, Claude}` (`named_provider.rs`, `sphyrna-contracts` `ProviderDriver`) | Register `opencode` like `antigravity`; no driver, no profiles |
| Scripted launch | `apps/desktop/src-tauri/src/acceptance.rs` reads `SPHYRNA_ANTIGRAVITY_EXECUTABLE` | Add `SPHYRNA_OPENCODE_EXECUTABLE` |
| Checks | `Provider::inspect` runs `--version` and `models` through `sphyrna_runtime::probe`; the engine runs and caches them in `crates/sphyrna-engine/src/provider_checks.rs` | Same trait methods; engine unchanged |
| Model list and selection | `ProviderAvailability.models: Vec<ModelInfo {id, label, efforts, default_effort, is_default}>`; `crates/sphyrna-engine/src/draft.rs::select` requires the chosen effort to be in `efforts`; `model_memory.rs` recalls the last choice | `select` must accept a model with no efforts (effort `None`); learned efforts merged in (slice 5) |
| Modes | `Provider::work_mode_catalog` and `runtime_reuse_key` in the adapter | Same, Manual / Accept edits / Full access, Plan as interaction mode |
| Name and capabilities | `ProviderDescriptor.name` ("Antigravity") is the provider string the UI keys on | "OpenCode" |
| UI provider unions and marks | `apps/desktop/src/app-source/provider-source.ts` (`ProviderDriver`), `real-source/provider-source.ts` (profiles, missing-check prefixes, fallback command), `screens/provider-mapping.ts` (mark id), `components/session-list/session-list-view.ts` (`ProviderMarkId`), `components/session-list/provider-mark.tsx` and `assets/provider-marks/*.svg`, `components/settings/provider-management-view.ts`, `screens/settings-mapping.ts` (`providerOrder`), `screens/onboarding-mapping.ts` and `components/onboarding/onboarding-wording.ts` | Add `OpenCode` to each |
| Usage source | `sphyrna-contracts/src/turn_progress.rs` `TurnUsageSource::AntigravityPromptResult` | Add `OpenCodePromptResult` |
| Native tooling | `scripts/native-arguments.mjs`, `scripts/native-acceptance.mjs`, `scripts/process-staging.mjs`, `scripts/engine-integration.mjs`, `scripts/rust-boundaries.mjs`, `tests/tooling/native-arguments.test.mjs`, `tests/native/antigravity-*.mjs` | Add the OpenCode peer, suite flag and cases |

### Files the build adds or changes

New crate `crates/sphyrna-opencode` (production deps `sphyrna-acp`,
`sphyrna-contracts`, `sphyrna-provider`, `sphyrna-runtime`; dev deps as
Antigravity's):

- `src/lib.rs`: `OpenCodeProvider`, executable search (`opencode` on `PATH` and
  `~/.opencode/bin`), checks, descriptor, work-mode catalog, attached runtime,
  settings application.
- `src/catalog.rs`: `opencode --standalone models` output → `ModelInfo`.
- `src/compatibility.rs`: floor 2.4.2; reads the version after `opencode v`.
- `src/permission_mode.rs`: app modes → native `build`/`plan`, which approvals
  the adapter answers itself, the launch rules.
- `src/launch_rules.rs`: the `OPENCODE_CONFIG_CONTENT` value.
- `src/turn.rs`: the Turn loop (see slice 4 for shared or copied).
- `src/model_options.rs`: efforts and labels a Session reported.
- `src/command_catalog.rs`: the slash menu list.
- `tests/process.rs`, `tests/engine_sessions.rs`.

Changed elsewhere:

- `crates/sphyrna-acp/src/{lib.rs, session.rs, connection.rs}`, new
  `cancel_request.rs`; if slice 4 extracts shared parts, new
  `crates/sphyrna-acp/src/{request.rs, prompt_blocks.rs}` moved from
  `sphyrna-antigravity` with the key prefix and own-words suffix as
  parameters, and `crates/sphyrna-antigravity/src/lib.rs` re-exporting them.
- `crates/sphyrna-runtime/src/lib.rs` (environment values).
- `crates/sphyrna-provider/src/protocol.rs` (`ProviderEvent::ModelOptionsReported`).
- `crates/sphyrna-engine/src/{draft.rs, provider_ingest.rs, provider_checks.rs, model_memory.rs}`
  and new `reported_model_options.rs` (settings key, no schema change).
- `crates/sphyrna-contracts/src/turn_progress.rs`; regenerated
  `apps/desktop/src/generated/contracts.ts`.
- `crates/sphyrna-provider-test-support/src/bin/sphyrna-scripted-opencode.rs` (new).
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

## Overlap with GEN-68 and GEN-300

### GEN-68 (provider subagents, `../sphyrna-gen-68`)

Read on 2026-12-06: 30 commits plus one dirty test file; `git diff
main...HEAD --stat` lists 103 files. It does **not** touch `crates/sphyrna-acp`
or `crates/sphyrna-runtime`. Files both branches would touch:

| File | GEN-68 | OpenCode | Conflict |
| --- | --- | --- | --- |
| `crates/sphyrna-antigravity/src/turn.rs` | subagent routing, open requests cancelled at prompt end (+74/−) | only if slice 4 extracts shared parts (import lines) | real if extracted before GEN-68 merges |
| `crates/sphyrna-antigravity/src/lib.rs` | `mod subagent;` | re-exports if extracted | trivial |
| `crates/sphyrna-provider/src/protocol.rs` | `Subagent`, `Child` variants and `SubagentEvent` at the enum's end | `ModelOptionsReported` | textual; place it beside `ModelResolved` |
| `crates/sphyrna-engine/src/provider_ingest.rs` | +107 lines of child routing | one new match arm | real, small |
| `apps/desktop/src/generated/contracts.ts` | regenerated | regenerated | regenerate after rebase |
| `apps/desktop/src/components/session-list/provider-mark.tsx` | `iconClassName` prop | one import and one map entry | adjacent hunks |
| `apps/desktop/src-tauri/src/main.rs` | two history commands | one registration and `use` lines | separate hunks |
| `docs/testing-native.md`, `tests/domain-manifest.mjs` | native and domain entries | OpenCode entries | trivial |
| `crates/sphyrna-provider-test-support/src/bin/sphyrna-scripted-antigravity.rs` | subagent scenarios | none: OpenCode gets its own peer | none |

**Recommendation: start now on the separate seam, and land slices 4 and 5
after GEN-68 merges.** Slices 1–3 touch the ACP client, the runtime
environment, a new crate, the draft selection, registration and the UI unions,
none of which GEN-68 changes beyond trivial hunks. Slice 4 (the Turn) wants
the Request and form code that GEN-68's `turn.rs` uses; extracting it while
GEN-68 is open would make that branch rebase over moved code. Slice 5 adds a
`ProviderEvent` and an engine arm in the two files GEN-68 rewrites. If GEN-68
has not merged when slice 3 is done, slice 4 may instead copy and adapt the
Antigravity modules into `sphyrna-opencode` with a follow-up issue to merge
them later; that choice belongs to the lead.

### GEN-300 (agent endpoint, `../sphyrna-gen-300`)

Read on 2026-12-06: two docs commits (spec and plan) and dirty slice 0/1 work
in `sphyrna-provider` and `sphyrna-contracts`. Its plan leaves "OpenCode
injection (GEN-302, which reuses the Antigravity path)" out of scope. Slice 2
there adds `RuntimeLaunch::agent_endpoint: Option<AgentEndpointGrant {url,
authorization}>` and the HTTP `McpServer` form to the ACP client.

The OpenCode hook is slice 7 here: when an attachment opens (`session/new` or
`session/load`, never on a reused attachment), pass the grant as
`mcpServers: [{type: "http", name, url, headers: [{name: "Authorization",
value}]}]` through the same client call Antigravity uses. OpenCode advertises
`mcpCapabilities {http: true, sse: false}` (observed again today), and the
GEN-300 findings saw it connect and send the header with no Turn. Two
OpenCode-specific points:

- OpenCode names an MCP tool's permission action `<server>_<tool>`, and its
  base policy allows every action (permissions docs, read today). The launch
  rules here only ask for `edit` and `shell`, so the app's own tools create no
  Request in any mode, as GEN-300 requires, unless the user's own rules ask
  for them.
- Whether OpenCode stores the header in its session data on disk is not
  known (Antigravity does). GEN-300's file check needs probe P3.

`RuntimeLaunch` gains a field in GEN-300, so OpenCode tests that build a
launch need it after that merge; trivial.

## Slices

Each slice ends with its checks passing and its evidence on GEN-302 (D-49).
Rust builds wait until the lead says the machine has room. Native cases open
windows: run only the named ones, after saying so.

1. **Client additions** (now). The three additions in
   [What the client needs](#what-the-client-needs), with unit tests in
   `sphyrna-acp` (a `$/cancel_request` id kept as sent, number and string; a
   setting acknowledged by a following update; a mismatch still refused) and a
   runtime test that a value reaches the child's environment. Checks:
   `pnpm test:engine --suite sphyrna-acp`, `pnpm test:engine --suite
   sphyrna-runtime`, `pnpm test:engine --suite sphyrna-antigravity::process`
   (Antigravity unchanged), `pnpm check:rust-boundaries`.
2. **Provider, checks and registration** (now). New crate with executable
   search, `opencode --version` parsing, compatibility, `opencode --standalone
   models` catalog, descriptor and work-mode catalog; `open_runtime` returns an
   error until slice 4. Scripted peer answers `--version` and `models`.
   `draft::select` accepts a model with no efforts. Registration in `main.rs`
   and `acceptance.rs`. Checks: `pnpm test:engine --suite
   sphyrna-opencode::process` (checks read version and models without a
   conversation; missing executable names the folders; an older version
   warns), `pnpm test:engine --suite sphyrna-engine::provider_checks` and
   `sphyrna-engine::model_memory` for a model with no efforts.
3. **Visible provider rows** (now; mark waits for Q1). UI unions, provider
   order, onboarding wording (no install or sign-in command, as Antigravity),
   missing-check prefixes, `opencode` fallback command, mark. Checks: `tests/app/real-provider-source.test.mjs` through the repo's
   test runner, `pnpm
   --dir apps/desktop test:file tests/provider-guidance.test.tsx`, `pnpm
   check:ui`, then the [parity workflow](../workflows/ui-parity.md) against
   `settings/provider-management`, `new-session` (`providerPickerOpen`) and
   `onboarding` fixtures with an OpenCode row.
4. **Turns** (after GEN-68). Launch with the rules for the mode, `initialize`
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
   --suite sphyrna-opencode::process` with the scripted peer cases below,
   `pnpm test:engine --suite sphyrna-opencode::engine_sessions` (a Session
   keeps its runtime between Turns and reopens its conversation), and
   `sphyrna-antigravity::process` again if shared code moved.
5. **Learned effort** (after GEN-68). When a Session's `configOptions` report
   an `effort` option for the current model, the adapter sends
   `ModelOptionsReported {model, efforts, default_effort, labels}`; the engine
   saves it per instance under a settings key and merges it into that
   instance's model list on every check and immediately. Model labels from
   the same report replace the bare ids. Assumption: learned values survive a
   restart and are dropped for a model `opencode models` no longer lists.
   Checks: `pnpm test:engine --suite sphyrna-engine::provider_checks`
   (learned effort appears without a recheck, survives restart, drops with
   the model), adapter process case for the event.
6. **Slash menu commands.** `lists_commands` and `read_command_catalog` as
   Antigravity's: `session/new` in the folder, the
   `available_commands_update` that follows (observed today without a
   prompt), then `session/close` and `session/delete` so the read leaves no
   conversation in OpenCode's list (observed today); running Turns report the
   list as they change. Skills: none (slash menu spec); see the
   [risks](#risks-and-unknowns). Checks: process cases as Antigravity's three
   command-list cases; `pnpm test:engine --suite sphyrna-opencode::process` for the read; `pnpm --dir apps/desktop test:file tests/slash-menu.test.tsx`
   only if the UI changes (it should not).
7. **Agent endpoint hook** (after GEN-300 slice 2). As above; checks are
   GEN-300's per-adapter scripted cases repeated for the OpenCode peer.
8. **M2 capability answers.** Write each answer in the specs and confirm it
   in the scripted or engine cases:

   | Capability | On OpenCode | Evidence |
   | --- | --- | --- |
   | Worktrees (GEN-74) | Works: provider-neutral; the worktree is the `cwd` | one `sphyrna-opencode::engine_sessions` case in a worktree (engine suites use fake providers, adapter crates hold the engine-plus-peer cases) |
   | Notifications (GEN-41) | Works: driven by Requests and Turn ends | covered by engine notifications cases with any provider; one native check optional |
   | Usage-limit resume (GEN-72) | Unavailable: no limit signal observed over ACP; a quota error is an ordinary failure and offers no Resume | spec line in `limit-recovery.md`; probe P4 later |
   | Slash menu (GEN-75) | Commands work (slice 6); Skills not listed | slice 6 |
   | Subagents (GEN-68) | Unavailable: OpenCode's `subagent` tool shows as ordinary tool work; `opencode/child-session-updates` not examined | spec line in `provider-subagents.md`; probe P4 later |
   | Activity, archive, window close (GEN-77, GEN-45, GEN-76) | Work: provider-neutral | none beyond slice 4 |

   Whether "unavailable" also needs words on screen is Q4.
9. **Native and live acceptance.** Scripted native cases (name, then run only
   these, after saying so): OC1 an edit approval answered Allow once; OC2 a
   question form answered on one card; OC3 Stop during an approval, with no
   answer written to the withdrawn request; OC4 a denial ending the Turn with
   its notice. Live cases OL1–OL5 against the installed CLI, on the model the
   owner allows (Q2): first message and follow-up; restart and resume
   (`session/load` and a follow-up after it); one approval each way; Stop
   during a command with process cleanup; one question. They also settle the
   live unknowns in P4.

### Scripted peer cases (`sphyrna-scripted-opencode`)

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

Still open, with the probe that would settle each (none sends a prompt):

| # | Unknown | Why it matters | Probe |
| --- | --- | --- | --- |
| P1 | Where `OPENCODE_CONFIG_CONTENT` ranks against the user's global and project files | The docs say rules from all sources are appended in precedence order and the last match wins. If the inline value ranks above the user's files, the app's `ask` for every edit and command overrides the user's own `deny` rules, and in Full access the adapter would then allow what the user denied | `OPENCODE_CONFIG_CONTENT='<rules>' opencode --standalone debug config` in a temp folder with a throwaway project `opencode.json` holding one `deny` rule; read the source order |
| P2 | What a machine with no provider set up lists; whether `models` proves a sign-in | The check's failure text and the "signed out" state | `opencode --standalone models` with `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_STATE_HOME` pointed at empty temp folders |
| P3 | Whether OpenCode saves an MCP server's headers in its session data | GEN-300's credential must not land on disk | `session/new` with a dummy HTTP `mcpServers` entry to a local listener, then search OpenCode's data folder (from `opencode debug paths`) for the dummy value; delete the session |
| P4 | Live only (needs the lead's and owner's word): answering a question form; a follow-up after `session/load`; editing an existing file (old text in the diff); how a denial cancels other pending requests (the docs say a reject rejects every pending request of the session); a quota error's shape; `opencode/child-session-updates` | Slice 4 details, GEN-72 and GEN-68 answers | Covered by OL1–OL5 and one subagent prompt |

Other risks:

- **The spec presumed more shared code.** Slice 4 either extracts Request and
  form handling into `sphyrna-acp` (after GEN-68) or copies it; both are
  workable, the copy leaves debt.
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
  menu spec's owner's change, not this plan's.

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

- **The OpenCode mark.** `provider-mark.tsx` uses model makers' marks, not
  harnesses' (Orca answer 20), and OpenCode runs many makers' models. An
  asset needs the owner's choice (Q1). Until then the mark id is absent and
  `ProviderMark` shows the name to screen readers only, which is not parity.
- **Effort appearing after a first Session.** No new surface: the effort
  control is absent, then present. No notice is planned.
- **"Unavailable" words** for M2 capabilities, if Q4 wants any, would be new
  copy on existing surfaces and need a fixture first.

## Owner questions

1. **Mark.** Which image marks OpenCode: OpenCode's own logo, a neutral
   glyph, or none?
2. **Live model.** May the live cases use `opencode/deepseek-v4.1-flash-free`
   at `low`? It was allowed for the GEN-288 probes on 2026-11-30; that
   permission does not renew.
3. **If P1 shows the app's rules override the user's `deny` rules:** accept
   that Manual and Accept edits ask where the user's config denies, while Full
   access launches without the rules (so switching between Full access and
   another mode starts a new runtime)? The alternative is merging the rules
   so a user `deny` stays last, which needs reading the user's configuration.
4. **Unavailable capabilities.** Is a line in the specs enough for
   usage-limit resume and subagents on OpenCode, or should the app say so on
   screen?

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

Not run: `opencode debug config`, `session list`, `service status` and
anything that sends a prompt; they are P1–P4 above.

## Next step

The lead assigns slice 1 and 2, and asks the owner Q1, Q2 and (after P1) Q3.
Running P1–P3 needs the lead's word; they spend no quota.

## Implementation review

- **State:** not applicable: no implementation yet.
- **Last review:** none.
- **Open findings:** not assessed.
