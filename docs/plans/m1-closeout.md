# M1 closeout

Status: active

Bring M1 from "the engine can do it" to "the owner uses it daily": connect the
finished engine features to the real app, fix the engine gaps that would
disturb daily use, match the real app to the approved design, package it and
accept it. The owner agreed this order on 2026-11-20; each track starts when
the owner assigns a session to it. State and ownership are in the linked
issues, not here.

## Starting assessment and assembled source

The starting assessment was a source read at `5ae29b7` on 2026-11-20.
`pnpm check --quick` passed 15 of 15 on that tree
(`artifacts/check/2026-11-20T10-04-31.408Z`). It included no app launch or
native cases. The core Codex and Claude workflows were connected. Most of the
remaining gaps were at the real Session source: the mock supplied the relevant
ports, while the real source did not yet supply settings, diagnostics,
attachments, workspaces or restart continuation.

The assembled source connects those flows along with next-message model
selection, Codex steering, reported progress, provider profiles and update
actions. The tables below retain the baseline gaps and agreed sequence. See
the issue results for evidence on the assembled build. The design checkpoint,
packaging and owner review have their own criteria.

## Tracks, order and ownership

The owner assigned the tracks on 2026-11-20: tracks 1 and 2 to one Codex
session, track 3 to a separate Claude Code session, and the review in track 5
to the lead session that wrote this plan. Each session finishes, checks and
commits its own issues ([tracking](../workflows/tracking.md#working-an-issue)).
The lead session is the completion owner of the round: it reviews the
assembled result before [GEN-29](https://linear.app/gencberke/issue/GEN-29)
goes to the owner.

Tracks 1 and 2 touch different files (`apps/desktop/src` against `crates/` and
`src-tauri`) and can run together. Inside track 1 one writer at a time touches
`session-source.ts`, `session-controller.ts`, `session-screen.tsx` and
`engine-connection.ts`.

### 1. Connection

In this order. Sizes: small is up to half a day, medium about a day, large more.

| # | Result | Issue | Gap at the starting assessment | Size |
| --- | --- | --- | --- | --- |
| 1 | Start a Session without a Project | [GEN-18](https://linear.app/gencberke/issue/GEN-18) | Starting gap before GEN-18: no `workspaces` part, so launch never offered the managed target. The engine's [draft target check](../../crates/sphyrna-engine/src/draft.rs) requires a Project for a chosen folder in the ordinary build. Projectless launch uses a managed workspace. The `SPHYRNA_WORKSPACE` override in native cases bypasses that ordinary-build refusal | Small to medium |
| 2 | Change model and effort for the next message in a saved Session | [GEN-19](https://linear.app/gencberke/issue/GEN-19) | `real-source/work-control-source.ts` reports `canConfigureSelection: false` and refuses a selection; nothing sends `configureSessionModel` | Small |
| 3 | Steer a working Turn or a queued message, where the provider can | GEN-19 | The same file reports `canSteer: false` and has no `steer` or `steerQueued`; nothing sends `steerTurn` or `steerQueuedMessage`. Claude and Codex Plan do not steer | Small to medium |
| 4 | Task list, token usage and context ring | [GEN-22](https://linear.app/gencberke/issue/GEN-22) | `real-source/conversation-source.ts` always returns `progress: {}`; `TurnOverview.progress` is never mapped. Plan cards are connected | Small to medium |
| 5 | General and Session view settings save and apply | [GEN-25](https://linear.app/gencberke/issue/GEN-25) | No real settings part. Keys that exist: `sessionView`, `general.autoContinue`, `editor`, `titleModel`. "Keep running when the window closes" has no engine key (M2) and stays out | Medium, then small |
| 6 | Title model setting | [GEN-26](https://linear.app/gencberke/issue/GEN-26) | Needs row 5. Manual rename is connected | Small |
| 7 | File links open the chosen editor | [GEN-24](https://linear.app/gencberke/issue/GEN-24) | Nothing calls the host's `open_editor`. The seam sits inside the mock-shaped attachment part, the controller builds an absolute path where the host expects Session id and relative path, and links are enabled only when an attachment part exists | Small to medium |
| 8 | Continue offer and countdown after an interrupted Turn | GEN-19 | `engine-connection.ts` does not apply `restartContinuationChanged`; the notice reads a mock-only `history` part; nothing sends `continueInterruptedTurn` or `cancelRestartContinuation`. The switch needs row 5 | Medium |
| 9 | Error log opens from Settings | [GEN-27](https://linear.app/gencberke/issue/GEN-27) | No real diagnostics part; nothing calls `read_local_error_log`; the view lacks the contract's `warning` | Small to medium |
| 10 | Add, edit and remove provider profiles | [GEN-16](https://linear.app/gencberke/issue/GEN-16), [GEN-17](https://linear.app/gencberke/issue/GEN-17) | `RealProviders` has no create, edit or remove, hard-codes the name "Default", ignores `snapshot.providerProfiles`, and the connection does not apply `providerProfilesChanged` or `providerCheckRemoved`. Checks, Check again and Acknowledge are connected | Medium to large |
| 11 | Attach files and images | [GEN-23](https://linear.app/gencberke/issue/GEN-23) after [GEN-58](https://linear.app/gencberke/issue/GEN-58) | No real attachment part. The six host commands and the drop event exist; nothing calls them or sends `submitAttachedMessage`. Saved previews read a mock list, not the message's attachments | Large |
| 12 | Questions | [GEN-20](https://linear.app/gencberke/issue/GEN-20) | Answering is connected. Nothing to build for cancelling: the spec follows T3 Code, which offers Answer or Stop. The native case and installed-provider acceptance remain | Small |

Two structure changes are prerequisites, in narrow form:

- **Settings and diagnostics outside the shared controller**
  ([GEN-57](https://linear.app/gencberke/issue/GEN-57)), before rows 5 to 9:
  the two parts are read through their own subscription, as `useAppearance`
  already does for Appearance, and are not copied into controller state. The
  controller keeps a direct provider read for admission.
- **Composer flow** ([GEN-58](https://linear.app/gencberke/issue/GEN-58)),
  before row 11: drafts, the attachment members and `send` move into an object
  owned by the composer and keyed by the engine's draft identity. Rows 1 to 4
  need neither change.

Each row closes with a native case for its flow. The baseline coverage gap for
rows 1 to 11 was recorded in [GEN-104](https://linear.app/gencberke/issue/GEN-104).

### 2. Engine and adapter fixes

| Result | Issue | Gap at the starting assessment |
| --- | --- | --- |
| A Codex request to approve an MCP tool is answered instead of ending the Turn | [GEN-131](https://linear.app/gencberke/issue/GEN-131) | Any server request other than command, file or permission approval and questions gets an error and fails the Turn (`crates/sphyrna-codex/src/approval.rs:159`). T3 Code maps the elicitation request to an approval |
| A Codex question with a field the adapter does not know still shows | [GEN-132](https://linear.app/gencberke/issue/GEN-132) | An unknown field fails the Turn (`crates/sphyrna-codex/src/question.rs:24-33`) |
| Titles generate with the owner's Codex configuration, or the app says why not | [GEN-135](https://linear.app/gencberke/issue/GEN-135) | The title job refuses to run when any MCP server is enabled (`crates/sphyrna-codex/src/lib.rs:404-409`) while the capability is still advertised; every title silently falls back |
| A newer provider version keeps working | [GEN-136](https://linear.app/gencberke/issue/GEN-136) | One exact version per provider counts as tested; any other asks for confirmation on every app run and switches off steering and titles |
| An update is shown in the status bar and one action updates every provider | [GEN-80](https://linear.app/gencberke/issue/GEN-80), design in [GEN-137](https://linear.app/gencberke/issue/GEN-137) | Nothing checks for a newer version or updates a provider. The owner approved the implementation choices on 2026-11-20 |
| A provider that crashes says why | [GEN-133](https://linear.app/gencberke/issue/GEN-133) | Standard error is discarded twice (`crates/sphyrna-runtime/src/lib.rs:513`, `714`) |
| Codex MCP tool calls and web searches show what they did | [GEN-134](https://linear.app/gencberke/issue/GEN-134) | They appear as "Codex activity: <type>" with no input or output (`crates/sphyrna-codex/src/lib.rs:1210`). The owner approved including it on 2026-11-20 |

Order: GEN-131 and GEN-136 first, because they interrupt daily work the most;
GEN-80 after GEN-136 and after GEN-137's states are approved.

Not in this round: a Claude model without effort levels fails the whole Claude
check (`crates/sphyrna-claude/src/lib.rs:266-278`). The owner judged on
2026-11-20 that current models all report effort levels.

### 3. Design parity

The first native comparisons and the owner's
[D-55](../decisions.md#d-55-design-parity-choices-from-the-first-native-comparison)
choices are recorded in [GEN-130](https://linear.app/gencberke/issue/GEN-130).
The [design checkpoint](../design/ui-implementation-checkpoint.md) records the
design references; their approval is on the issues.

General uses `settings/application-settings` and Providers uses the compact
layout from `settings:providers`, as recorded in [surfaces](../design/surfaces.md).
The `settings:general` sidebar rows stay in M2. The managed launch, attachment
preview and queued attachment states have comparison fixtures. GEN-130
also tracks placement differences around launch notices and the work dock.
The starting assessment recorded missing data for the latest-turn preview
([GEN-123](https://linear.app/gencberke/issue/GEN-123)), reasoning duration and
message delivery states.

App material and translucency, traffic-light placement, WebKit tone steps,
the Glass composer, focus and hover need native comparison. Keep individual
native behavior, fixture parity and owner acceptance distinct.

### 4. Packaging

[GEN-28](https://linear.app/gencberke/issue/GEN-28) packages the hardened
app for formal M1 acceptance. The [hardening plan](structure-revision.md#order-and-ownership)
owns the order after the assembled feature review.

- `tauri.conf.json` has `"bundle": { "active": false }`; a build yields a bare
  executable without the runtime launcher.
- The host looks for `sphyrna-runtime-launcher` beside its executable, which is
  `Contents/MacOS/` in a bundle, so the lookup needs no change. The launcher
  has to be built and staged into the bundle by a package script, with the
  bundle settings in a separate configuration so `pnpm dev` is unaffected.
- For the owner's own Mac no Apple signing or notarization is needed. Without
  a stable signing identity, macOS asks for folder access again after every
  rebuild.
- The store is in the application data folder named by the identifier
  `dev.sphyrna.desktop`. A development build and an installed app with the
  same identifier would share it, and the store lock would refuse the second.
- Editor lookup reads the host's own `PATH`
  (`apps/desktop/src-tauri/src/editor.rs:39-41`), which a Dock launch does not
  have; provider discovery already uses the discovered path.
- The [desktop Vite build](../../apps/desktop/vite.config.ts) includes the app and
  fixture gallery. GEN-173 removed the mock entry.

The [release plan](release-0.1.0.md) now owns the package contents, the rename
to ByteBite Code and the order to version 0.1.0
([D-58](../decisions.md#d-58-the-app-ships-as-bytebite-code-first-release-010)).

On 2026-11-21 the owner chose their own stable signing identity and deferred
installation to a later task. The app name and bundle identifier remain open
for that task ([GEN-124](https://linear.app/gencberke/issue/GEN-124)); a later
identifier change would move the store.

### 5. Review, acceptance and what follows

The lead reviews scope, source and evidence on the assembled M1 app. That
review and the owner's scope agreement let hardening start. Manual checks
can proceed while fixes are developed. After packaging, the owner closes
[GEN-29](https://linear.app/gencberke/issue/GEN-29) with the focused recovery
checks, [native evidence on the acceptance revision](https://linear.app/gencberke/issue/GEN-148)
and the daily workflow in the installed app with both Codex and Claude Code.

## Decisions of 2026-11-20

- The round's order above, and who runs each track.
- Codex MCP approvals follow T3 Code.
- Provider versions and updates follow T3 Code
  ([D-54](../decisions.md#d-54-provider-versions-follow-t3-code)).
- Title generation is fixed; using a provider's own conversation title is
  welcome where it exists.
- The Claude effort-level strictness is left as it is.
- The structure revision is shaped in a separate brainstorm after the review,
  not from the research alone.

The owner confirmed on 2026-11-20 that the question fixture keeps Cancel and
the native app offers Answer and Stop ([GEN-20](https://linear.app/gencberke/issue/GEN-20)).
Codex MCP tool and web search rows are in this round
([GEN-134](https://linear.app/gencberke/issue/GEN-134)).
The version floors are Codex 0.167.0 and Claude Code 2.1.311, with a warning
for older releases and no currently blocked release
([GEN-136](https://linear.app/gencberke/issue/GEN-136)).
The owner approved the five provider-update choices recorded in
[GEN-80](https://linear.app/gencberke/issue/GEN-80) and [D-54](../decisions.md#d-54-provider-versions-follow-t3-code).

The M1 Settings references are settled in [surfaces](../design/surfaces.md).
D-55 retires the landing fixture. The first-install packaging choices above
remain with the owner.

## Acceptance and checks

- Each connection row: `pnpm check --quick`, the affected app and real-source
  tests, a native case for the flow on the scripted provider, and the
  fixture/app pairs of the surface it changes
  ([UI parity](../workflows/ui-parity.md)). A regression test must fail without
  the change.
- Each engine fix: the affected adapter and engine suites
  ([testing](../testing.md#focused-engine-commands)); a scripted-peer case for
  the new protocol path.
- Native cases open windows. Run only the cases of the changed flow and say so
  first; a full native run needs the owner's word (D-48).
- For the installed-provider acceptance cases in this closeout, the owner
  authorized Codex `gpt-6-luna` at medium effort and Claude
  `claude-haiku-5-5` at medium effort. Other live-model runs need separate
  permission.

## Implementation review

The starting assessment above predates the integration.
[GEN-29](https://linear.app/gencberke/issue/GEN-29) records the assembled
review, its observed checks and any remaining owner acceptance.

- **State:** review required on the revisions after `c2c9494`. Current results
  and acceptance evidence belong to [GEN-29](https://linear.app/gencberke/issue/GEN-29)
  and the individual findings.
- **Last review:** 2026-11-20, the lead session (Claude Fable 5.2, Claude Code,
  session `51faf28f-98d0-4eee-a1a9-71f67dc650d7`) with seven Claude Opus 5.5
  subagents; none of them built tracks 1 to 3. Scope: the 42 commits
  `545370a..c2c9494` (engine, adapters, runtime, host, real sources, screens,
  tests, recorded evidence and documents), read from source on a clean tree.
  `pnpm check --quick` passed 15 of 15
  (`artifacts/check/2026-11-20T15-29-17.143Z`). The app was not launched and no
  native case was run; the visual pairs were the owner's acceptance on GEN-130,
  not part of this review. No crash, data-loss or blocking defect was found.
- **Findings from that review:** before acceptance
  [GEN-144](https://linear.app/gencberke/issue/GEN-144) (a Codex request the app
  cannot answer ends the Turn),
  [GEN-145](https://linear.app/gencberke/issue/GEN-145) (a refused setting stops
  later settings from saving) and
  [GEN-148](https://linear.app/gencberke/issue/GEN-148) (no native case ran on
  the final tree); then
  [GEN-146](https://linear.app/gencberke/issue/GEN-146) (provider update
  feedback) and [GEN-147](https://linear.app/gencberke/issue/GEN-147) (composer
  errors and the sending lock cross Sessions). Unscheduled:
  [GEN-149](https://linear.app/gencberke/issue/GEN-149) (installer edge cases),
  [GEN-138](https://linear.app/gencberke/issue/GEN-138) (the same consent gap
  for Claude Code) and the stale documents on
  [GEN-111](https://linear.app/gencberke/issue/GEN-111).
