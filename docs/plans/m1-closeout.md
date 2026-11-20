# M1 closeout

Status: active

Bring M1 from "the engine can do it" to "the owner uses it daily": connect the
finished engine features to the real app, fix the engine gaps that would
disturb daily use, match the real app to the approved design, package it and
accept it. The owner agreed this order on 2026-11-20; each track starts when
the owner assigns a session to it. State and ownership are in the linked
issues, not here.

## Where M1 stands

Read from source at `5ae29b7` on 2026-11-20; `pnpm check --quick` passed 15 of
15 on that tree (`artifacts/check/2026-11-20T10-04-31.408Z`). The app was not
launched and no native case was run for this assessment.

- **Engine:** every M1 capability has an implementation with headless tests.
  The gaps that matter are listed under [engine and adapter fixes](#2-engine-and-adapter-fixes).
- **Design:** the redesigned fixtures cover most M1 states. The missing and
  pending states are listed under [design parity](#3-design-parity).
- **Real app:** the core loop is connected for Codex and Claude (first message,
  follow-up, approvals, answering questions, Stop, queue with Resume, restart
  and resume, Projects, current Changes, paged history, work modes and Plan,
  provider checks, Appearance). Most features finished in the engine on
  2026-11-20 are not connected.

One cause explains most of the gap. `createRealSessionSource()` in
`apps/desktop/src/real-source/session-source.ts` supplies appearance, side
panels, the history reader, providers, conversation, work control and workspace
Changes. It supplies no `settings`, `diagnostics`, `attachments`, `workspaces`
or `history` (recovery) part. The screens already hide what a missing part
would feed, so each feature appears once its real part exists. The mock source
implements all of these parts: the UI seam exists and the real implementation
is what is missing. Settings therefore shows only Appearance and Providers.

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

| # | Result | Issue | Missing in the real app | Size |
| --- | --- | --- | --- | --- |
| 1 | Start a Session without a Project | [GEN-18](https://linear.app/gencberke/issue/GEN-18) | No `workspaces` part, so the launch never offers the managed target. The engine now refuses a chosen folder without a Project (`crates/sphyrna-engine/src/setup.rs:125-127`), so a projectless start is closed in the ordinary build. Native cases set `SPHYRNA_WORKSPACE` and do not cover it | Small to medium |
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

Each row closes with a native case for its flow. Today no automatic check on
the real app covers any of rows 1 to 11
([GEN-104](https://linear.app/gencberke/issue/GEN-104)).

### 2. Engine and adapter fixes

| Result | Issue | Today |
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

[GEN-130](https://linear.app/gencberke/issue/GEN-130), with
[GEN-30](https://linear.app/gencberke/issue/GEN-30)'s pending states. The real
screens add almost no markup of their own (`screens/` has two class names), so
a surface follows the redesign once its feature is connected. What a static
read found:

- **States with no fixture:** the launch picker in its managed ("Without a
  project") state; an image preview; attachments on a queued message; the
  provider add dialog, remove confirmation, empty list and save error (the
  composite has them); a visible "renamed" title; the provider update states
  in the status bar and on the provider card
  ([GEN-137](https://linear.app/gencberke/issue/GEN-137)).
- **Settings references:** the owner chose `settings/application-settings`
  for General and the compact `settings:providers` list for Providers, as recorded
  in [surfaces](../design/surfaces.md). The `settings:general` sidebar rows stay
  in M2. The real Providers page uses the compact layout in `ProviderManagement`.
- **Other fixture differences:** `app-shell:changesOpen` shows the legacy per-Turn
  panel where the real app shows the workspace panel. The real app never renders
  `app-shell:landing`.
- **Placement differences to settle:** the launch adds notices and the
  connection row between the controls and the composer; the queue renders in
  the work dock, while `composer:workingQueue*` shows it above the composer.
- **Absent by engine data:** the latest-turn line in Session rows
  ([GEN-123](https://linear.app/gencberke/issue/GEN-123)), "Thought for…"
  on reasoning, and sending or failed delivery on a user message.
- **Only a native comparison settles:** window material and translucency,
  traffic-light placement on the window bar, tone steps under WebKit, the
  Glass composer, focus and hover.

### 4. Packaging

[GEN-28](https://linear.app/gencberke/issue/GEN-28), after tracks 1 to 3; the
owner is indifferent whether it comes before or after the structure revision.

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
- The production build includes the mock and fixture pages.

Owner choices before the first install: the app name and bundle identifier
(the rename in [GEN-124](https://linear.app/gencberke/issue/GEN-124) would move
the store if made later) and the signing identity.

### 5. Review, acceptance and what follows

The lead session reviews scope, source and evidence on the assembled app, then
[GEN-29](https://linear.app/gencberke/issue/GEN-29) runs the daily workflow on
both installed providers and goes to the owner. After that the owner and the
lead session shape the [structure revision](structure-revision.md).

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
Whether the landing fixture stays (GEN-130) and the packaging choices above
remain open.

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
- No live-model run is authorized by this plan.

## Implementation review

- **State:** not reviewed.
- **Last review:** none. The assessment above is a read of the source before
  the work, not a review of it.
- **Open findings:** not assessed.
