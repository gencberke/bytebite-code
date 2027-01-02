# Native testing operations

This guide's desktop commands target Tauri. For the GPUI app in
`apps/native`, use the [Rust driver and scripted peers](../tests/native-rust/README.md#check-a-local-workflow).

Read this guide when preparing or running native, provider, engine, or fixture
acceptance. Start with [commands and prerequisites](#commands-and-prerequisites),
then consult the relevant scenario: [Codex](#first-real-provider-gate),
[history](#durable-history-acceptance), [foundation](#session-foundation-acceptance),
[continuation](#session-continuation-acceptance), or [Projects and Sessions](#projects-and-sessions-acceptance).
For physical input, see [fixture limits](#native-fixture-input-limits) and
[required fixture acceptance](#physical-fixture-acceptance-still-required).
The [testing policy](testing.md) governs selection and completion; historical
results here are not fresh acceptance evidence. Pointers below to the journey
record describe runs up to 2026-11-20; later results are in each issue's result
(D-49).

The focused `--ui-parity --case multi-session` uses a scripted Codex peer and
isolated storage for sidebar previews, drag destinations, two Session panes,
independent tools, drafts and sending one reference. `--case multi-session-fixtures`
captures the provisional targets. Pair with `--case history-selection` for
the tab strip, Escape, history and text selection. The measured DOM pointer
events do not establish physical pointer behavior or owner acceptance.

The focused `--ui-parity --case draft-covered-motion` case counts WebGL draws
on the real New session canvas before, during and after Settings. It needs
a visible, focused window and WebGL 2. The `paged-background-task` UI-parity
case keeps a task alive across eight later Turns, then opens it from the inspector
with its original Turn outside the current history window.

## Actual-app boundary

Real-mode acceptance uses the actual Tauri binary and its webview. It enters text, clicks controls and reads visible outcomes through the ordinary screen/controller path. It must not stub `invoke`, swap the engine for a JavaScript store, inject prebuilt domain events into the screen, or use direct backend calls in place of the UI action being tested.

The external provider may be the scripted fake child process. Its scenarios control output, waits, terminal events, errors and process exit. Scenario configuration belongs to development/test setup, not product UI. Keep the adapter, contracts, command path, state updates and subscription code real.

Test setup can choose a scenario and a temporary workspace. Read-only backend diagnostics may support an assertion, but cannot substitute for the required visible outcome. No API credentials, paid model calls or edits to the user's projects are needed for scripted acceptance.

The remaining walking-skeleton cases, A2 (gated Stop) and A5 (renderer reload), run on the test-support fake provider (`BYTEBITE_CODE_TEST_DRIVER=fake`), not a product adapter. They are **test-adapter evidence**: the runner labels the `skeleton` suite `evidence: "test-adapter"` in `results.json` and prints it apart from the real-adapter suites. The former A1, A3, A4 and A6 are retired; their points are covered through the production Codex adapter by `C1-stream`, `C5-reported`, `C5-silent-exit` and `C6-menu`, and `--case A1`, `A3`, `A4` or `A6` exits 2 naming those replacements.

## First real-provider gate

The agreed [Codex spec](specs/codex.md) adds two complementary forms of native
evidence. Deterministic C scenarios run the **production Codex adapter** against
a scripted external peer speaking the validated Codex protocol. Keep UI, IPC,
engine and adapter real; substituting the generic fake adapter cannot validate
Codex request routing. Preserve the existing fake-provider lifecycle regressions.

L scenarios run the actual installed Codex through the native UI, with the
existing account and disposable files. Real file contents and observed native
approval/denial are required; model prose alone is insufficient. Keep these calls
explicit and bounded rather than adding model usage to every default check.
Record live and scripted results separately, including effective policy, CLI/model,
source/build identity, actual disk effects and owned-process cleanup. Do not log
credentials or mutate global account/configuration settings for a test.

Implemented commands for this gate:

| Command | Required role |
| --- | --- |
| `pnpm test:codex:native` | Focused C scenarios using the shared native runner and scripted Codex peer. |
| `pnpm test:codex:live` | Explicit L scenarios using the real installed Codex and existing account. |
| `pnpm check` | Continue existing static/engine checks and include required deterministic native scenarios for both adapters; no paid/live calls. |

`pnpm test:native --ui-parity --case mcp-approval` uses the scripted Codex peer
to submit two Turns in one Session. It verifies the connector name, the exact
native responses for Allow once and Decline, and completion of both Turns, then
captures the pending connector fixture and app card in light and dark.

The original first-provider delivery required both deterministic aggregate and
live evidence; its historical gate does not require every later Codex change to
rerun either complete suite. Select subsequent checks by impact while retaining
the specified live evidence where provider compatibility is actually at issue.
Missing prerequisites, quota/auth failures or an approval
that was never elicited remain failed/unverified live criteria. No silent skip,
scripted substitute or unlimited retry may turn them green. Use focused headless
tests for native RPC correlation and response/terminal races that UI cannot force;
do not duplicate ordinary flows across new unit suites.

The scripted `C5-exit` case checks that Details reveals the provider's bounded
failure excerpt. `C5-reported` has the peer end the Turn with a failed status and
its own error, which the alert shows with the partial text kept. `C5-silent-exit`
has the peer exit with code 37 mid-Turn, with no terminal event and no stderr:
the alert reads "Codex exited before the turn finished." (the product copy names
the exit but not its code; the result records `exitCodeShown`), the partial text
stays and the child is reaped. Use `pnpm test:native --ui-parity --case failure` to compare
that state with its pending fixture in light and dark. The headless
`crash_diagnostics` suite exercises Codex and Claude exits, successful Turns
with stderr, child cleanup, saved details and the typed local error log.

## Reported Turn progress

Run `pnpm test:native --ui-parity --case codex-progress` and the equivalent
`--case claude-progress` for the two scripted peers. Both check the collapsible task list
after the latest message and the context in the Session details, then verify saved
per-Turn usage and task status after restarting the app. Codex exercises a
known window and preserved Plan
Item; Claude exercises a missing window and distinct complete, partial and
unavailable usage through paged history, including absence of a checklist without a task report. Each case writes its real-app and
pending-fixture pairs in light and dark under `ui-parity/pairs/`.

## Default provider state

`pnpm test:native --ui-parity --case providers` exercises the real default Codex
source through compact Providers settings: held automatic check, stale catalog
after a failed refresh, retry, an older release with a missing Project folder,
and a newer release with successful first work after correcting the workspace.
Only the external peer is scripted. The case captures light/dark, full/reduced
motion and a 760-pixel narrow view. It verifies that the newer release clears
the warning, the saved Session can select its next model on that release and no
provider work begins before Send. Use `--ui-parity --case
version` to capture the composer advisory and compact Providers row against
the pending fixtures, or `--ui-parity --case provider-version-fixtures` to
capture those fixtures without the scripted peer. They do not establish
installed-provider account isolation or complete provider management in the
launch and providers journey.

`pnpm test:native --ui-parity --case version-broken` changes the scripted Codex
release after a draft has been composed in a saved Session. The real engine
refuses admission, preserves the draft and prior Turns, and shows the refusal
in the composer and compact Providers with focus return. The synthetic release
`0.0.9999` is classified as broken only in the opt-in acceptance build. The
shipped policy's broken-version list is empty. The case captures both states
against the design in light and dark.

`pnpm test:native --built --ui-parity --case provider-checks` registers scripted
Codex and Claude adapters and adds a named profile for each. It checks passive
startup and relaunch, a named Claude auth failure, its instance-scoped retry,
and a pending light/dark comparison of the signed-out row. The separate
`providers` case still covers stale catalogs and invalid workspaces.

Use `pnpm test:native --built --ui-parity --case provider-checks-installed`
only for an explicitly authorized installed check. This opens a disposable
store with release lookups off, reads the installed Codex and Claude readiness
in Providers, and checks each one in a disposable workspace. It sends no
model prompt. `BYTEBITE_CODE_INSTALLED_CODEX` and `BYTEBITE_CODE_INSTALLED_CLAUDE` can
select absolute executable paths. Installed account responses are not traced.

`pnpm test:native --built --ui-parity --case provider-profiles` adds a named
Codex account through Add provider after a validation error, uses it for a real
saved Session, edits its name, verifies the binding after relaunch and removes
it. Removal immediately clears the row, keeps the Session readable and leaves
its composer with the reason it cannot continue. It then removes the built-in
Codex while a Session uses it, relaunches, adds it back and sends again in that
Session. The add, validation failure,
bound edit, removal and ready dialogs have pending light and dark comparisons.

`pnpm test:native --ui-parity --case limit-recovery` has the scripted Codex
peer stop the first Turn at its usage limit with a reset 20 seconds ahead
([limit recovery](specs/limit-recovery.md), GEN-72). It checks the notice and
the Limited row, chooses Resume at reset and waits for the one automatic
continuation with the fixed prompt, then has a second Turn hit the limit and
continues it with Resume. It captures the notice, the armed notice and the
continued Session.

`pnpm test:native --built --ui-parity --case restart-continuation` interrupts
scripted Codex work with actual app loss. It proves the manual offer, arming and
disarming with the stored General preference, Cancel through the former
deadline, a guarded manual resume, and automatic continuation after a second
restart. It captures the offer and countdown against the fixtures in both
themes. `--ui-parity --case queue-recovery` covers durable paused work and its
separate Resume action.

The focused Codex case `C1-send-retry` drops an accepted follow-up Send's
reply at the native command boundary. It checks that Enter in the unchanged
composer resolves the original command and that typing a new message while
the Turn runs puts it in the queue. It also holds the version probe to compare
the pending Send control with its fixture in both themes.

`pnpm test:native --case composer-finishing` holds process cleanup after a
terminal event on the test-support adapter. It compares the wait control in
light and dark and checks that Enter preserves the draft until the runtime is
released, then sends it once.

## Local error log

`pnpm test:native --built --ui-parity --case local-error-log` opens the empty
real log from General, records a typed provider check failure, and checks
warning and Retry through the actual host and disposable log files. The test
verifies privacy and focuses Open log after Escape. Light and dark comparisons
cover empty, warning and failed reads against the pending viewer fixtures.
The same run redirects the disposable provider logs directory, checks
the failure state and opens the repaired folder in the system file manager.

## Editor links

`pnpm test:native --built --ui-parity --case editor-links` saves the real
preferred editor and clicks actual file links in a scripted Codex reply. It
checks a missing literal path, creates that file in the disposable workspace,
then retries with the macOS default text editor or Windows Notepad. The case
opens an editor window. It captures failure and successful position-limitation
notices against pending fixtures in light and dark. Existing host tests verify
exact line and column launch arguments for named editors.

## First run

`pnpm test:native --ui-parity --case first-run` opts into the first run, which
acceptance builds otherwise skip because every case starts on an empty store.
It walks the welcome, waits for the scripted Codex to show Ready, removes an
agent and adds it back, skips account creation, chooses Dark
and Cursor, finishes, and checks that the app opens. After a relaunch the app
opens directly with Dark and Cursor kept. It captures all four steps.

## Session titles

`pnpm test:native --built --ui-parity --case titles` drives Sessions settings and
the real host with scripted Codex. It covers no initial selection, a blocked
model becoming selectable after recheck, clearing, an unavailable saved choice, a separate title model and
workspace, fallback, manual rename, and Quit/relaunch. Light and dark pairs
compare the Session titles group with its pending fixtures.

Installed title verification is explicit. Use `pnpm test:native --built
--installed-titles --live --case codex` and the same command with `--case claude`.
The matching installed models are GPT-6 Luna and Claude Haiku 5.5 at medium
effort. Each case sends one isolated installed title request while a scripted
provider handles its coding Turn. The evidence records the CLI version,
allowlisted title model and effort, the synthetic title response, and the
visible saved result. The cases use a disposable workspace and store and never
run as part of the deterministic suite.

## External sessions

`pnpm test:native --ui-parity --case external-sessions` uses a disposable
Codex home and scripted CLI. It covers the last Project and default after
restart, projectless launch, import review, the CLI resume command, Tab
indentation and editing an interrupted follow-up.

## Window commands

`pnpm test:native --ui-parity --case window-commands` drives the window from
the keyboard over one Session that waits for an approval (GEN-348): the
greeting on New session and ⌘J, ⌘T and ⌘W, palette actions (theme, a Settings
page, the shortcut list), ↑ in the empty message box, and Undo after an
archive. On macOS it also presses ⌘W through the system, which closes the tab
while two are open and the window when one is.

## Appearance settings

Use `pnpm test:native --ui-parity --case composer-design` to open the live
launch controls, select a Git Project whose headline names it and its branch,
check a narrow window, send a message and stop its Turn with both side panels
open at the 800px minimum. There the card composer's foot must drop to one row
of icons over an empty draft with two lines' room, and the sidebar must offer
its window toggle and Activity above the list. The case pairs the
New session canvas with `new-session/new-session:gitProjectReady` and the
working card with `composer/composer:workingCodex` (GEN-290, accepted
2026-12-05), in light and dark and captures the launch glow in the Warm and Cool
palettes.

`pnpm test:native --ui-parity --case usage-limits` opens the status bar's
Usage popover over the scripted Codex peer's plan limits and checks its card,
meters and Refresh. It verifies opening shares the startup read, counts RPCs on
Refresh, compares both sides of a local reset against the fixtures and
checks that the next read replaces the estimate.
`--ui-parity --case usage-providers` registers all four scripted providers.
It checks separate Antigravity buckets and the OpenCode Go allowance in
the popover and all four providers in Settings → Usage. Cost and Tokens
keep providers without records visible alongside the seeded Codex total.
Two scripted prompts then add 570 and 620 tokens without changing the
estimate (GEN-318). On refresh, seeded SQLite request metadata replaces
both reports without duplication. An external Session adds 100 tokens and
$0.25 in reported cost (GEN-360). Compare the four provider rows with mixedCost and
mixedTokens. The fixture has two active providers, the seeded app has one.
Finally two Claude child replies six minutes apart add 10K tokens once.
Compare the 8K (80%) gap subset under Totals with subagentTokens.
`--ui-parity --case usage-page` opens Settings → Usage
over a seeded Codex home (never the machine's own history): Limits shows the
Codex card, Cost reads the seeded session's exact estimate with an unpriced
model and a partial source named, Tokens reads its exact total, and 7 days and
Refresh read again.

`pnpm test:native --ui-parity --case application-settings` saves Sessions and
Transcript preferences, checks that the history opens tool output from the
saved detail level, and Quits and relaunches the real app. A trigger on the
case's disposable SQLite store tests failed-save feedback and Retry while the
store remains faulted. With a pending approval, the same fault removes the live
wait and clock from the saved working Turn. After reopening, the original saved Turn uses its
previous detail preference before a fresh save changes the view. General, Appearance, Sessions, Transcript and Archive captures compare the
connected dialog with the Settings fixtures at the dialog’s size in both themes.

`pnpm test:native --ui-parity --case background-tasks-ui` checks that a command
ending inside its Turn folds into the work and can be inspected there. A task
that outlives its Turn remains visible through Stop and its later end.

`pnpm test:native --ui-parity --case provider-updates` uses a disposable
Homebrew layout on macOS or an isolated npm prefix on Windows with scripted
provider peers. The Windows case denies file creation only in the disposable
manual prefix and restores access on cleanup. One click in Providers upgrades
two eligible installations once each. The suite exercises the real installer
discovery, status bar action, manual command, Retry, per-provider sending,
old and new process versions, a verified old version, a failed post-install
version check in both update views, a manual version recheck with automatic
updates disabled, Quit waiting,
and manual refresh while automatic checks stay off. Scripted replies change
from offline to current to available without running an installer during refresh. The run captures the status bar, Providers page and
composer against the approved states in both themes. Run `--ui-parity --case provider-update-actions` for those release checks and installer actions alone. The unchanged version,
Quit and offline cases can run individually as `provider-update-outdated`,
`provider-update-quit` or `provider-update-offline`. The Quit case sends macOS
Command-Q to the acceptance host PID and observes the application's menu
callback before releasing the blocked installer. `--codex --case C6-menu` presses
Quit ByteBite Code through the native application menu during a running Codex Turn. The focused Quit cases need a
visible macOS test session and permission for native keyboard or Accessibility
input respectively. Windows uses the owned window’s native Close request for
`provider-update-quit` and confirms Quit during active work in `C6-window-quit`.
Routine teardown uses an acceptance-only shutdown command.

`pnpm test:native --codex --case C7-window-layout` ([GEN-317](https://linear.app/gencberke/issue/GEN-317))
moves and resizes the window, adjusts both panels and hides the sidebar.
It checks the frame and sidebar after Quit and relaunch, then checks the
same Session's widths before and after narrowing the window. Windows also
checks maximizing, minimizing, quitting and relaunching before restoring the
normal bounds. `C7-minimize` checks continued streaming and completion while
minimized on Windows. The following Dock case applies to macOS.

`pnpm test:native --codex --case C7-window-close` ([GEN-76](https://linear.app/gencberke/issue/GEN-76))
starts a scripted streamed Codex Turn, presses the window's own close button
through Accessibility and checks that the host keeps running with no window on
screen while the same provider streams the later chunks and the Turn completes
(read from the hidden page's DOM). It then clicks the host's Dock tile, checks
that the same window shows the same Session with no new provider process, and
quits through AppKit's terminate (the quit request Dock Quit sends), observing
the host's terminate hook before the owned processes and host exit. It needs a
visible macOS session with Accessibility access, and has not been run yet.

`pnpm test:native --codex --case C7-window-close-confirm` (GEN-76) starts a
scripted streamed Codex Turn, turns Keep sessions running off in Settings →
General and checks the saved value, then presses the window's close button. The
window must ask "Stop running work and quit?" (captured as `confirmation`).
Cancel must close the dialog and leave the window visible, the Turn working and
its provider alive; a second close and Quit must take the awaited shutdown,
reap every owned provider process and end the host. It needs the same visible
session and Accessibility access, and has not been run yet.

`pnpm test:native --codex --case C8-notify-completed` ([GEN-41](https://linear.app/gencberke/issue/GEN-41))
turns Notifications on in Settings (the acceptance build's recording sink starts
not determined and grants the one request), starts a scripted streamed Turn,
opens New session and presses the window's close button. It checks that
nothing is delivered while the Turn works, releases the Turn and reads the
recorded delivery from `notifications.json` in the control directory: one
"Session completed" with the Session's saved title and a Dock badge of 1. A
Dock reopen must remove the shown notification and clear the badge.
`pnpm test:native --codex --case C8-notify-approval` does the same with the
`paged-history` peer's gated approval: one "Approval needed" with the Session
title and not the command, then the acceptance `click_notification` command,
which takes the host's click path, must show the window on that Session with
the Request still waiting, remove the notification and clear the badge
(captured as `clicked`). Acceptance builds never call macOS's notification
center, which needs an installed bundle; real delivery, the permission dialog
and clicking a real notification are checked in the installed app by a person.
Both need a visible session with Accessibility access; both passed on
2026-12-06 on the acceptance build of `f50f9e6d`.

The slash menu cases ([GEN-75](https://linear.app/gencberke/issue/GEN-75))
type `/` in the real composer, choose the provider's project Skill
`fixture-review` with Enter and send it after a pill:
`pnpm test:native --codex --case C9-skill` checks that the scripted Codex peer
was asked `skills/list` once and received the Skill as a `skill` input item
with its path before the text; `pnpm test:native --claude --case CS11-skill`
checks that `/context` is offered and `/model` hidden, that `/model haiku`
typed by hand is refused at Send with the draft kept, and that the Skill
reached Claude as the last text block `/fixture-review focus on errors`;
`pnpm test:native --antigravity --case AG3-skill` checks that the list is read
from a conversation without a prompt before any Turn, that Antigravity's
`plan` is hidden and that the prompt began with `/fixture-review`. They have
not been run yet.

`pnpm test:native --codex --case C9-subagents` (GEN-68) runs two linked
Codex subagent threads: one group in the parent Turn, the child's command
approval named after it and answered once, and the failed child counted in
the settled group's header.

`pnpm test:native --ui-parity --case appearance` checks the Full default, the
stationary working ring, the elapsed-time label in System, Full and Reduced, and the saved choice after
Quit and restart. The native Motion run with macOS Reduce motion on is recorded
in [GEN-142](https://linear.app/gencberke/issue/GEN-142). The case also checks
the disabled transparency controls in the opaque state and captures the app
and fixture in light and dark. The owner accepted the color themes and
transparency, including the explanatory note, on 2026-11-20
([GEN-47](https://linear.app/gencberke/issue/GEN-47) and
[GEN-130](https://linear.app/gencberke/issue/GEN-130)). The provider is scripted.
Physical input and animation timing require evidence beyond the hidden captures.

## First assembled history and message flow

The real history/message smoke is selected with
`pnpm test:native --ui-parity --case paging-smoke`. It creates completed Turns
through Send, reopens the latest-three window, uses Find to reveal a nonresident
prompt and wrap to the last match, loads and reads older work,
returns to latest, sends a same-Session follow-up with an actual file effect,
and verifies it after Quit/restart. `--built` reuses a matching acceptance binary.
The existing main and interrupt cases protect adjacent behavior. Evidence and
limits are on the [journey record](journeys.md#a2-first-assembled-native-history-and-message-flow).

`--built --ui-parity --case history-fixtures` captures only affected existing
Turn/composer/tool and history loading/retry fixture exports in both themes.
These are independent references; the command does not claim matched pairs or
owner approval. App captures wait for visible content hydration and tool
disclosures before labelling those states ready.

The installed embedded driver's wheel implementation ignores element origin and
scrolls the window, not nested conversation containers. The smoke positions the
real viewport; its normal scroll/edge handler starts the read. Do not send an
additional wheel during the anchor measurement, because that is a second reader
movement. It does not inject domain events or replace IPC/storage. Result JSON
retains input diagnostics. This is
automated real-app evidence, not physical-wheel/trackpad acceptance.

The later history-foundation version asserts that the same Item stays within 2 CSS px after prepend
and all mounted message hydration. A separate UI-created persisted long message
forces actual `read_history_text` calls: a transport gate delays delivery of
their unmodified real responses, first while the reader stays still and then
while the reader chooses a different Item. Eight pending/settled frame samples
protect both positions. Short messages arrive complete inline and cannot prove
the delayed body path. The original Jump/send/file/restart assertions remain;
adjacent `--case chat-scroll` guards live follow, reader-held settlement and Stop.
See [the reading-position record](journeys.md#a4-older-message-reading-position) for source,
red/green results, images and remaining PH/physical-input limits.

## Chat viewport library comparison

`pnpm test:native --ui-parity --case chat-scroll` exercises real streaming,
near-end following, reader-held settlement, Jump to latest, same-Session
continuation, confirmed Stop and actual file effect. It reselects the Session
without expanding its work and checks that both Turns stay folded, the draft
survives, and the view lands at the end with Jump to latest hidden.
It saves light/dark and full/reduced-motion states plus a narrow view. Its
viewport positioning uses DOM scrolling, not domain injection or physical input
acceptance. A motion-mode screenshot alone does not verify animation timing.

The assembled assistant-ui candidate failed preservation at a 40 px distance
and was removed. Original/restored runs pass. A separate exploratory native
prepend-offset probe found 42.25 px drift on both implementations; its source
and failures remain in the [library comparison evidence](journeys.md#a3-assistant-ui-comparison-and-diff-candidate).
That historical probe is preserved. The history foundation registers the stronger ordinary-message
offset and delayed-hydration assertions in paging-smoke; its selected pass does
not establish complete nested/eviction/resync anchor correctness.

## Pierre provider-card cases

- `pnpm test:native --codex --case C2-file`: real provider add/update/delete,
  multi-hunk numbers and literal prefixes; exact Copy diff against the OS clipboard;
  matched light/dark/full/reduced and narrow captures.
- `pnpm test:native --built --ui-parity --case diff-large`: real 10,003-row patch,
  bounded mounted rows, first/final hunk, long Unicode/narrow wrap, reopen and
  exact whole-content copy. Guards the 1.6.4 final-window batch-rounding failure.
- `--built --ui-parity --case diff-unavailable`: malformed provider patch is
  unavailable rather than falsely empty; Copy absent, actual work still completes.
- `--built --ui-parity --case chat-scroll`: also guards the four removed normal
  text rows while preserving follow/reader/Stop/draft behavior.
- `--built --ui-parity --case diff-fixtures`: five affected file/error/work-control
  fixture states, renderer hydration before capture, light/dark; not domain proof.

Only reuse `--built` with a matching acceptance binary. Only the external provider
is scripted; viewport positioning observes/scrolls real DOM, not physical wheel
acceptance. Clipboard checks use actual app buttons and privately restore prior
plain text. Evidence and narrower adoption/read-revision limits are on the
[journey record](journeys.md#a3-pierre-provider-card-trial-and-composer-cleanup).

## Runner and artifacts

- Start with a native launch-and-interact smoke test before expanding the suite. Validate the tool on this host instead of assuming that a browser test reaches the native app.
- Prefer the currently documented WebdriverIO Tauri service with its embedded WebDriver for the macOS native runner. Verify compatible package versions and plugin configuration during implementation. Use test-only build/launch configuration; the automation listener and permissions must be absent from the normal app build.
- Do not enable IPC mocking for acceptance. A Vite/Chrome browser mode is useful for isolated UI work but is not native acceptance.
- Wait for observable conditions with bounded timeouts; do not depend on arbitrary sleeps. Use fake-provider gates where lifecycle ordering needs to be controlled. Each run owns its temporary directory and child processes and cleans them up on success and failure.
- Save the tested build/configuration, scenario results, relevant logs and failure screenshots to an ignored artifact directory. Keep reproducible commands and a concise result table in the delivery record; do not commit bulky recordings or machine-specific artifacts.
- `source.json` records the commit and uncommitted changes when the native run starts, whether they changed during the run, and whether the build was reused. `build.json` and `staging.json` record executable hashes. For final-tree evidence build during the run. With `--built`, the recorded source identifies the test checkout and the executable hashes identify the reused build.
- A runner unable to open or control the native app reports failure or an unmet prerequisite. It must not silently skip scenarios while returning an overall passing result. Record manual native observations separately if automation is blocked, and leave the automated criterion open.
- Every native window opened through the shared harness first restores its own host to visible, by the PID in its private `host.json` and never by application name, and fails within 10 s with the page and macOS state when it cannot. A locked screen draws no window, so nothing can be restored: the open records `screenLocked` and the case goes on, because checks that read the DOM, the store or a provider journal still observe real behavior; a wait for animation frames then times out. `windowAtOpen` and `windowAtFailure.host` in each `result.json` record that state.
- Expose focused acceptance commands and an aggregate repo check command that includes native acceptance. Choose them by change impact during development and at delivery. The aggregate must report unmet native prerequisites clearly rather than claiming full verification.

The shared runner originated in the first test-adapter (walking-skeleton) delivery. Commands are below; historical skeleton evidence lives in [walking-skeleton-brief.md](archive/walking-skeleton-brief.md) and Codex C/L evidence in [first-codex-brief.md](archive/first-codex-brief.md). Today only A2 and A5 remain of the skeleton, as test-adapter evidence.

`pnpm test:native --built --ui-parity --case external-tools` drives scripted
Codex MCP calls and a web search while running and after completion. It checks
the displayed input and results, the explicit MCP failure, and the durable
tool Items. The pending fixture pairs use the existing Tool run and line.

`--ui-parity --case mcp-approval` captures the Codex connector approval and
checks both answers. `--ui-parity --case mcp-decline` checks that a form
requiring typed input is declined on the wire, leaves a visible explanation
and completes the Turn.

## Commands and prerequisites

Run from the repository root:

| Command | Checks |
| --- | --- |
| `pnpm docs:check` | Local doc navigation and lifecycle; no application acceptance. |
| `pnpm test:app` | Controller, history and source checks on the real source for ordering, background consistency, reset and cancellation. |
| `pnpm check` | Sixteen steps: documentation structure, Rust boundaries, tooling tests, `cargo fmt --check`, Prettier format, clippy, normal host compile without acceptance, UI typecheck, lint, `check:ui`, generated-type freshness, app tests, rendered-component tests, engine and checkpoint integration and wire serialization, the detail-stream cost check, then the default `pnpm test:native` run (it builds the native app first). Every step runs even after a failure. `--quick --all` omits only that last step. Plain `--quick` selects focused checks and opens no windows. The full command opens test windows and needs the owner's word ([testing](testing.md#command-routes)). The native build runs the UI typecheck and Vite production build, including the fixture gallery. |
| `pnpm test:native` arguments | Every argument must be a suite flag, `--built`, `--release`, `--case <id>` or `--stage <root>` (requires `--built --release`); anything else, such as a misspelt flag or several flags passed as one shell word, exits 2 naming it before anything is built or opened. |
| `pnpm test:native` | Builds the external peers and the real Tauri binary, then drives the test-adapter skeleton cases A2 and A5 (reported separately as test-adapter evidence), the C, deterministic H, N, PH, T and PJ suites, the controls and [M1 closeout cases](#m1-closeout), scripted Claude (`CS1`–`CS14-late-steer`), scripted Antigravity (`AG1`–`AG5-steps`) and the scripted work modes through the bundled frontend with embedded WebDriver. Every suite runs all of its cases even after a failure. Exit 0 passed, 1 failed, 3 when nothing failed but physical input was not exercised; `results.json` starts as `running` and a run that ends without an outcome is recorded as failed. No Vite server, browser-mode IPC substitute, backend state injection or invoke mock. |
| `pnpm test:engine` | Real-process lifecycle/approval/discovery/ownership regressions, real SQLite rollback/restart invariants and contract wire serialization. |
| `pnpm test:codex:native` | Build and run only C1, C1-stream, C1-titled-work, C1-send-retry, C2-command, C2-file, C2-permission, C3, C4, C4-background-tasks, C5-exit, C5-capability, C5-reported, C5-silent-exit, C6, C6-menu (Windows C6-window-quit), C7-window-layout, C7-window-close (Windows C7-minimize), C7-window-close-confirm, C8-notify-completed, C8-notify-approval, C9-skill and C9-subagents with the production Codex adapter and external native-protocol peer. `--codex --case <id>` runs one; C6-menu drives the native application menu and needs Accessibility permission. |
| `pnpm test:native --case A2` / `--case A5` | One walking-skeleton case on the test-support fake provider; test-adapter evidence, not product-adapter evidence. |
| `pnpm test:codex:live` | Explicit L1–L4, L5-background-task, L6-background-continuation, CPL1 and DL1 against installed Codex and existing sign-in; bounded model calls in disposable folders. `--built` reuses the acceptance binary for a matched deterministic/live delivery. `CPL1` compacts from the slash menu and checks a follow-up recalls an earlier word (GEN-73); `DL1` registers the installed OpenCode and has a Full access parent delegate one task to `opencode/deepseek-v4.1-flash-free` at `low`, checking the child's line, one delivery and that the parent names the result in its own final reply (GEN-69). Only `DL2` (wait and acknowledge in a single parent Turn) is opt-in via `--case DL2`. |
| `pnpm test:native --history` | Only deterministic H cases: H1, H2, H2-terminal-interrupted, H2-terminal-completed, H3-pending, H3-submitted, H4, H5-corrupt, H5-newer, H5-unusable, H5-transaction. `--case <exact id>` focuses one; bare `H3` and `H5` select nothing and fail with "No history case selected". |
| `pnpm test:native --history --live --case H6` | One actual gpt-6-luna / medium file-writing Turn, Quit/relaunch and zero-replay trace. Explicit only; never part of `pnpm check`. |
| `pnpm test:native --foundation` | Session foundation cases N1-completed, N1-pending, N1-failure, N2–N5 and N7-hidden-window (`--case N1` selects the three N1 cases). No live cases. |
| `pnpm test:native --continuation` | Continuation cases T1–T8; `--live` adds LT1–LT2 (`--case LT1` or `LT2` implies live). |
| `pnpm test:native --projects` | Project and session cases PJ1–PJ7, PJManaged, PJMigration-success and PJMigration-rollback (`--case PJMigration` selects both). Default run has no live cases; `--case PJL7-codex` and `--case PJL7-claude` are explicit live variants. |
| `pnpm test:native --claude` | Scripted Claude cases CS1–CS14-late-steer, which run without a live model; `--claude --live` runs CL1–CL7 against installed Claude. |
| `pnpm test:native --antigravity` | Scripted Antigravity cases AG1 (an edit approval answered Allow once), AG2 (a two-question form answered on one card), AG3 (an invoked subagent whose request names it and which ends with its Turn, GEN-68), AG3-skill (a Skill from the slash menu, GEN-75), AG4-steer (Mod+Enter steers a draft into the working Turn as a second prompt, GEN-320) and AG5-steps (live task tray and saved steps after restart, GEN-306). `--antigravity --live` runs AL1–AL6 against the installed `agy`: first message, follow-up, restart and agreement between complete prompt counts and unpriced Usage history (AL1), Allow once (AL2), Decline (AL3), Stop during an approval (AL4) and during a command (AL5), and a question (AL6). `--case AL<n>` implies both flags. Live cases use only Gemini 4 Hydrogen at low thinking, which the owner approved for them on 2026-11-30; any other model needs the owner's word (D-63). Their workspace sits outside the runner's temporary directory, where Antigravity writes without asking. |
| `pnpm test:native --work-modes` | Scripted WM-Codex and WM-Claude; `--live` runs WML-Codex, WML-Claude and, by `--case`, WML-Claude-restrictions. |
| `pnpm test:native --paged-history` | Paged-history cases PH1–PH9. No live cases. |
| `pnpm test:native --ui-focus` | Explicit F1–F6 native fixture inspection, isolated from provider work. `--built --case F5` reuses the acceptance binary and focuses the palette regression. Full physical-input prerequisites must pass; otherwise exits nonzero as `unverified`. |
| `pnpm test:native --ui-parity` | Explicit design-parity captures ([UI parity](workflows/ui-parity.md)). `--case pairs` runs `main`, `approval`, `interrupt`, `failure`, `version`, `setup`, `mcp-approval`, `external-tools` and then `fixtures` to join their fixture/app pairs. Both themes are required under `ui-parity/pairs/`. A missing capture or comparison region fails the case. `--case fixtures` captures the fixtures by themselves. The combined pairs run is separate from `pnpm check`. |
| `pnpm contracts` / `pnpm contracts:check` | Regenerate types / fail on stale committed output before checking frontend consumers. |
| `pnpm lint` / `pnpm format:check` | Focused static checks. `format:check` runs Prettier only, on the paths in `scripts/format-paths.mjs` (no Rust, no unrelated bulk reformat of the existing UI); Rust format is `cargo fmt --all --check`, a separate `pnpm check` step. |

Install with `pnpm install`. Verified locally on 2026-11-11: macOS arm64,
Rust/Cargo 1.99.1 with rustfmt/clippy (the current `rust-toolchain.toml` pin
is 1.101.0), Xcode, Node 26.9.0, pnpm 12.18.0,
Tauri 2.12.5 / CLI 2.12.4, ts-rs 12.0.1, Tokio 1.54.1,
`@wdio/tauri-service` and `tauri-plugin-wdio-webdriver` 1.5.1,
WebdriverIO 9.31.9. Native capabilities report WebKit 605.1.15 and macOS.
An interactive desktop and free loopback ports 4445 (main) and 4446 (H4 and T5 second host) are required.
Before the first case the runner checks both ports; a leftover holder fails the run at once with its PID and
command in `results.json`, rather than failing every case in turn. The service
owns the launched application. Do not launch two acceptance runs concurrently.
The root scripts add `~/.cargo/bin` only to child-command PATH.

The implementation uses the service's standalone `startWdioSession` API rather
than a separate WDIO/Mocha runner. Only the embedded plugin is needed: tests use
ordinary element actions, WebDriver execution for presentation/DOM observations,
and the real application commands. The richer mocking/IPC plugin is not installed.
The `acceptance` Cargo feature registers the embedded HTTP server;
`tauri.acceptance.conf.json` alone adds its capability. Both are absent from the
ordinary `pnpm dev` build. Scenario/gate environment variables and the panic
artifact hook are also compiled only with `acceptance`.

`artifacts/native/<UTC-run-id>/` contains the tested binary SHA-256 and config,
build/WebDriver logs, per-scenario results/screenshots, and child PID/stage logs.
`artifacts/native/latest-run.txt` points to the latest attempt. A build failure is recorded as `failed`; a runner error is `unverified` only when physical input could not be exercised (`NATIVE_INPUT_UNVERIFIED`, exit 3), otherwise `failed`. The Codex suites list their scenarios as `unverified` up front, so scenarios not reached after a crash stay `unverified`; failed setup is a nonzero command.
`artifacts/check/<UTC-run-id>/` contains each aggregate step's log and result.
Deterministic runs have separate `skeleton/` (test-adapter), `codex/` and `history/` results; explicit live runs use `live/` for Codex, `claude/` for Claude and `antigravity/` for Antigravity. Each suite entry in the run's `results.json` carries `evidence` (`real-adapter` or `test-adapter`), and the command's closing summary lists the two groups separately. Codex condition bounds are 15s (45s passive setup, 180s live work), and owned-process checks are 10s. Each Codex result includes actual disk effects, visible state, native response correlation and owned PIDs. Model prose is never the file/permission oracle. All artifacts are ignored by Git.

Native terminal assertions require a displayed Turn line and the appropriate
user-visible result prefix (Worked for / Interrupted after / Failed after), with
elapsed time left variable. Failed alerts must be displayed. The gated Stop also
checks visible Stopping text; C6-menu checks restored interrupted history after application-menu Quit and relaunch, with the
accepted user message retained, unfinished assistant text omitted, the Application closed alert shown and no provider
started beyond the one passive startup check (D-24) and the plan limits read that follows it (usage-limits spec). C1-stream streams three deltas before the completed Item and checks
each chunk appears exactly once and one provider process served the Turn. C1-titled-work opens a compact command title to its full shell line and opens both nonempty reasoning rows after the peer also sent a whitespace-only one. Per-scenario result JSON records the observed visible text in addition
to engine-state diagnostics.

C4-background-tasks drives the composer Stop with two Sessions in the same Project, then uses the production host commands to stop one task and read its bounded output. It checks that the sibling task and the other Session keep running. L5-background-task verifies that an installed Codex command survives its Turn and that task Stop ends its OS process. L6-background-continuation first checks a foreground command creates no task, then releases an installed background command after its Turn and inspects the follow-up prompt, visible notice and reply. CS10-background-continuation answers a scripted Claude permission request on its provider-origin Turn and checks that the same Turn returns on reopening the Session. The task-specific Stop button belongs to the later interface checks.

The scenarios create temporary workspaces and gate only the external peer.
They wait for visible state/text or a peer stage, with 12s (test-adapter skeleton) or 15s (Codex suites) condition bounds,
30s native startup and 5s WebDriver requests without retries. Peer cleanup is
bounded at 7s in the test-adapter skeleton suite and 10s for the Codex suites' owned-process checks. Routine teardown waits for the host's shutdown path
before emergency service teardown/PID cleanup, and leaked children fail the run.
Presentation inspection waits for finite animations and paint frames, not sleeps.
The fake protocol, frame bounds and watchdog defaults are documented in
[README.md](../crates/bytebite-code-provider-test-support/README.md).

The engine tests add controls not available in the UI: duplicate first-message
and Stop delivery; updates buffered across the snapshot/subscription handoff;
completion racing Stop and late output; spawn, malformed-protocol, idle and
interrupt-ack timeout failures. A fourth Unix regression pauses the single runtime
thread while the real Rust fake child flushes pending final output and closes its
input, then queues Stop before resuming. It checks full text plus Completed,
missing-terminal EOF, stalled stdout, malformed output and responsive shutdown,
including child reaping. This regression fails on the pre-correction adapter. One wire test protects serde discriminator/camel
case drift and JavaScript-exact u32 sequence representation. It is not a component
unit suite. Native acceptance covers ordinary user flows instead of repeating
them across layers.

The Codex correction work extends these existing tests rather than adding a parser
unit suite: C1 uses isolated normal executable-search inputs and configuration /
catalog frames larger than 128 KiB; C2-file expands real update hunks and retains
add/delete bodies; C6 quits double-forked/reparented work with an unrelated live
sentinel and a gated delayed disk effect. Headless tests force the unsent-selection
closure race and terminal/Stop/Quit reparenting while the adapter cannot observe
the intermediate forks. The shared `bytebite-code-launcher` is built alongside the peers/host.
Live fixture setup selects the owner's requested model/effort through the actual
menu and rejects unavailable catalog values before submitting model work.

## M1 closeout

The default `pnpm test:native` runs these M1 cases together, with results
under `closeout/`: `first-run`, `application-settings`, `titles`, `editor-links`,
`restart-continuation`, `local-error-log`, `provider-profiles`,
`provider-checks`, `attachments` (Codex and Claude), `question-lifecycle`,
`mcp-approval`, `mcp-decline`, `provider-updates` (offline, update and retry,
still outdated, Command-Q during install), and `version-broken`. The same
default run covers `external-tools` under `controls/` and Claude MCP approval
in `claude/CS6`. To run one closeout case, use `--ui-parity --case <id>`.

The default run reports `attachments-native-pick` as requiring a person
unless the foreground picker handoff is enabled. `C6-menu` (in `--codex`) drives
the macOS Quit menu and `provider-update-quit` drives Command-Q. Relaunches that use the
host teardown command prove shutdown and persistence independently of those
menu inputs.

## Durable-history acceptance

`tests/native/durable-history.mjs` uses the same actual Tauri host, UI commands,
SQLite store and external scripted Codex peer as the existing runner. Every
scenario has an isolated `BYTEBITE_CODE_DATA_DIR` inside its disposable stage; that
selector exists only in acceptance builds. The normal host resolves its own
application-local directory. C6 and C6-menu retain runtime-cleanup assertions and
expect restored interrupted history rather than an empty relaunch.

H1 holds a read-only SQLite transaction across the scripted approval
resolution until the Turn finishes and checks that saving stays available.
It checks the private provider log after Quit for one prompt write and
a terminal result without message content, paths or Session and Turn IDs.
It checks Session search and Find against the same saved reply before
selection, then opens it in the palette and checks highlight, focus, wrapping,
dismissal and the empty result. It restores the exact content, IDs, order and approval receipt after Quit,
relaunch and renderer reload with the workspace missing, while the installed
scripted provider records no start, resume or answer after the startup check;
a further relaunch with the CLI missing shows the same history. H2 completes one
message then streams a distinct unfinished message/output; SIGKILL targets the
actual private-fixture host PID. SQL payloads and database bytes must omit those
fragments, recovery must preserve the completed Item, and a second relaunch must
be identical. H3 crashes pending and submitted/unresolved Requests separately;
expired receipts retain uncertainty and never offer or resend answers. H4 drives
three real second hosts against direct, symlink and hardlink aliases and checks
release after Quit and SIGKILL. H5 (cases H5-corrupt, H5-newer, H5-unusable, H5-transaction) preserves corrupt/newer/unusable store bytes
and uses a real SQLite trigger failure to roll back entity/receipt writes before any thread/Turn can start. H6 explicitly selects the live
catalog model/effort, verifies exact file output and reopens the saved Turn with
zero additional provider traffic.

Headless real-process checks force boundaries the UI cannot schedule precisely:
accepted-but-not-yet-written response selection, duplicate receipt across restart,
stale historical answer rejection, and actual SQLite failures during message,
answer and completed-Item transactions. They inspect real rows and protocol logs;
there is no mocked store or source-text assertion. Native cases remain the main
proof of restart user flows.

A killed host does not run its shutdown path. Crash-fixture teardown separately
bootouts only the staged launchd jobs whose private plist matches that exact
workspace and staged launcher, then verifies their known PIDs are gone. This is
recorded as fixture cleanup, not application crash-containment proof. Residual
transport sockets have no copyable payload: the archive preserves their relative
names in `fixtures/transport-sockets.json`, all regular fixtures/SQL/traces, and
only then removes the owned stage. No OS permission or security setting changes.

## Native fixture input limits

The fixture gallery accepts `state=<namedExport>` alongside `file`, `theme` and
`motion`. Use it to isolate an interactive state from default-open sibling
dialogs/popovers. F1–F6 record target, fixture URL, actual observed focus/hover,
opacity and screenshots after finite animations/paint, using the same-byte native
host and isolated stores. No engine/provider work is required for these fixtures:
each case fences the one D-39 passive startup check, then fails on any further
provider traffic.

On this host, embedded driver 1.5.1 generates untrusted DOM input events. Synthetic
Tab does not traverse focus, pointer movement does not establish CSS `:hover`,
and ordinary button keyboard activation/context-menu defaults are unavailable.
Click also explicitly focuses its target. Therefore passing component Arrow/Escape
handlers, autofocus/return-focus checks or click observations do not prove physical
keyboard reachability or hover appearance. Tests may read DOM/computed state but
must not inject focus/classes and count that as keyboard acceptance. Native UI/IPC
regressions retain their actual-app boundary; this limitation qualifies the input
modality they exercise.

`--ui-focus` records independent `componentChecks` separately from full case
status. Missing input prerequisites produce `unverified` and exit 3, never a
passing skip. The palette focus-return regression has a preserved native red/green
result; full-input/owner-inspection residuals and the bounded Codex CUA attempt
are documented in [ui-focus-brief.md](archive/ui-focus-brief.md). Keep fixture inspection distinct from a
connected product user flow and from owner visual approval.

## Review and completion

The feature's spec owns the acceptance matrix. Its report records each scenario as passed, failed or unverified, with the command and evidence location. Distinguish automated native acceptance from manual native checks and fixture inspection. Do not mark the roadmap step or spec implemented while a required acceptance criterion is unverified.

The feature's completion owner runs the selected combined checks once its connected
changes are ready and checks the evidence against the agreed outcome. This is the
same duty for one session owning both engine/UI and for several collaborating
sessions; a separate coordination chat is not required. An engine-only or UI-only
pass cannot close a shared feature. Apply the selection rules above, including
affected visual parity, and keep unavailable required evidence explicitly open.

## References checked

- T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `docs/orchestration-v2/testing-strategy.md`: real orchestration with substitutions at external boundaries, and a few high-value integration scenarios. The local checkout matched the pin on 2026-11-11. ByteBite Code does not adopt its Effect services or replay framework; real-provider transcript replay remains Later (P17).
- [Tauri testing](https://v2.tauri.app/develop/tests/) and [WebDriver](https://v2.tauri.app/develop/tests/webdriver/), read 2026-11-11: the documented embedded WebdriverIO route includes macOS; direct `tauri-driver` usage has different platform limits.
- [WebdriverIO Tauri setup](https://webdriver.io/docs/desktop-testing/tauri) and [plugins](https://webdriver.io/docs/desktop-testing/tauri/plugin-setup): implementation references. Their actual compatibility must be established by the native smoke test.

## Codex ordering evidence

The four Codex integration scenarios in
`../crates/bytebite-code-codex/tests/approval_lifecycle.rs` use the real engine and
production adapter with an external peer. They force the following orderings
that ordinary UI actions cannot reliably schedule:

- Multiple Requests with native numeric `7` and string `"7"`, duplicate and
  competing answers, exact rule-amendment payload, independent resolution and a
  late resolution racing Stop.
- Accepted but unsent answer immediately followed by Stop on a single runtime
  thread: the revoked answer must never reach the peer.
- A peer that has flushed final content and exited before Stop is consumed:
  pipe-write failure cannot discard Completed or authoritative final text.
- Quit while passive setup is silent: shutdown must await the cancelled task's
  runtime release before returning to the host. The new test failed before the
  await fix and passed afterward; red/green logs are linked in the brief.

The generic fake's earlier closed-input regression remains unchanged. Native C
scenarios own ordinary setup/allow/deny/reload/Stop/failure/quit flows; L scenarios
own installed-provider compatibility, protected-path enforcement and real disk
effects. These ordering checks supplement those flows without a unit-test quota.

## macOS generated-process staging

The engine and native runners use `scripts/process-staging.mjs` to copy generated
executables into a private temporary directory and verify their SHA-256 identity.
Disposable workspaces/control/output follow a child-only TMPDIR. Logs and fixture
copies return to `artifacts/`, then the owned stage is removed on success or failure.
This avoids the observed rebuilt launchd helper Documents-consent prerequisite
without changing production runtime policy or macOS security settings. Normal
development launches from protected folders can still require consent. Stage
cleanup receipts and executable hashes are part of acceptance evidence.

## Release-profile build for measurements

`pnpm native:build --release --stage` builds the host (acceptance feature and
configuration, no packaging), the runtime launcher and the scripted/fake
providers in the release profile, stages them like the native runner does and
writes `identity.json` beside the staged `bin/`: source commit and
uncommitted-change identity, whether it changed during the build, profile,
Cargo features per package, the exact build commands and the SHA-256 of every
staged executable. A copy goes to `artifacts/native-build/<time>/identity.json`;
`artifacts/native-build/latest-stage.txt` names the stage, which stays until it is
removed by hand. The host keeps the acceptance feature, so the embedded WebDriver
is part of every measured build.

To drive cases with release executables, add `--release` to a runner command:
`pnpm test:native --built --release …` stages `target/release`, and without
`--built` the runner builds the release profile first. `source.json` then records
`"profile": "release"` and `staging.json` the hashes of the release executables
run. Compare those hashes with the identity record to tie a measurement to its build.

To run acceptance against a specific retained release build, use
`pnpm test:native --built --release --stage <root> …`, where `<root>` contains
`identity.json` and `bin/` from `pnpm native:build --release --stage`. The runner
checks all staged executable names and hashes (seven on macOS/Linux, eight on
Windows where `bytebite-code-wire-recorder` is added), verifies its private run
copies, and records the selected build identity in `staging.json`. Measurement stages
and files that differ from their recorded hashes are refused. Without `--stage`,
`--built --release` continues to use `target/release`.

### Measurement build

`pnpm native:build --release --stage --measure` adds the host's `measure`
feature (with acceptance) and lists it in `identity.json`. It is for GEN-62
measurements only, never for ordinary use or evidence of behavior: it builds
into `target/measure` and is used from its staged copy, so
`pnpm test:native --built` never reuses it, and it needs `--stage`. With
`BYTEBITE_CODE_MEASURE_DIR` set, the host appends epoch-stamped JSON lines to
`events.jsonl` there (command received and durably accepted, version probe,
provider start, Codex app-server spawn, first output, provider confirmation of
Stop and answers, store open with or without a schema migration, engine
ready) and writes `aggregates.json` at shutdown: engine lock wait and hold per
call site and overall, and history commit durations. The acceptance WebView
reads and resets the same aggregates with
`window.__TAURI_INTERNALS__.invoke('measure_take')`. Without the feature the
engine lock is the plain mutex and nothing is recorded.
`cargo run -p bytebite-code-engine --features measure --bin bytebite-code-measure-store --
--out <new folder> --workspace <folder>` writes a disposable store of a chosen
size (`--sessions`, `--turns`, `--items`, `--text-bytes`, `--seed`) through the
engine's commit path, with completed Codex Sessions on the `default` instance,
and prints a JSON summary; launch the host with `BYTEBITE_CODE_DATA_DIR` set to that
folder. It refuses an existing store.

### Measurement runs

`pnpm native:measure [--workload <id>] [--runs <n>]` runs GEN-62 workloads on
the stage named by `artifacts/native-build/latest-stage.txt`. It is not
evidence of behavior. It refuses a stage that is not a release build with the
`measure` feature or whose executables differ from `identity.json`, and it
stops when port 4445 or 4446 is held. Generated stores and the scripted Codex
peer are the only data. Each workload opens its own windows, one at a time:

| Workload | Measures |
| --- | --- |
| `startup` | Launch to a usable window on the base, 10x-history and 10x-Session stores, and apart a start that migrates `settled-v6.sql`. The host's start, store open and engine ready come from its events. WebDriver attaches about 1.5 s after launch, usually after the window is ready. Usable is therefore the later of the first contentful paint and `renderer.connected`, a measure-build host event when `connect` returns the engine snapshot. The budget verdict uses that figure for both large stores, and the WebDriver look is recorded as an upper bound. |
| `send` | Three sends in new Sessions. Click to durable acceptance is ByteBite Code's share, split into dispatch, version probe and commit. Provider process start and first output are reported apart. |
| `navigation` | Alternating two Sessions, then visiting all 20 of the base store: click to loaded history, reads, retained cache and RSS. RSS is then watched for 60 s for its return within 10% of the start. |
| `navigation-long` | The same navigation on the 10x-history store, 100 Turns per Session, so switching is judged on a realistic history rather than the tiny base store. |
| `idle-window` | Samples the device every two seconds with the test window closed for 16 seconds, open on the untouched composer for 40 seconds after settling, then closed for 16 seconds. No renderer polling during the phases. GPU and battery include other apps. The open samples also contain host and WebContent counters. |
| `short-reply` | Replays a tool-free UTF-8 Markdown answer at a fixed cadence. Records CPU time of the exact host and WebContent processes, renderer RSS, idle and settled samples, frame times and the input digest. Verifies the final Copy value and stored answer byte for byte. Set `BYTEBITE_CODE_MEASURE_REPLY` to the same local UTF-8 fixture (up to 64 KiB) for a paired comparison. The separate macOS sampler reads physical footprint, process energy where available, system thermal state and device-wide GPU utilization and battery discharge. |
| `covered-reply` | The short reply replayed under Settings. Settlement waits through four dismissal frames so the return gap can be measured separately. The first uncovered frame must already contain the settled reply’s rendered text. Reports click-to-first-frame and the longest interval across dismissal alongside whole-stream timing. |
| `stream-shape` | 256 KiB streamed into a 2,000-item Session as 4,096 small or 16 large fragments of the same text (scripted `measure-stream`). The longest frame comes from requestAnimationFrame deltas through the completed reply's final paragraph, its Copy control, and two subsequent frames. The working reply’s rendered character count is sampled every 250 ms so a stream that only appears at completion is visible in the record. Items in history, resident entries and drawn rows are counted apart. |
| `sidebar` | macOS, 200 Sessions. At 40% measure Projects expansion, Projects scroll and Activity scroll. At 80% measure three rounds of Activity scroll and six hide/show pairs, then 30 seconds of recovery. |
| `sidebar-scroll` | macOS control for the 80% sidebar run. The same three scrolls, each followed by nine seconds of rest instead of six hide/show pairs. |
| `image-panes` | macOS. Two scripted Sessions in one workspace open 1536 × 1024 and 512 × 512 PNGs in separate panes. Verify decoded dimensions, hide and reopen twice, then measure 30 and 60 seconds after hiding both. Log workspace file reads without copying image bodies. |
| `scroll-back` | Opens the 2,000-item Session at its end and scrolls 600 px per frame to its first Turn, then back to the end. Each leg ends once its edge holds for 1.5 s with nothing older loading, or after 90 s, recorded as not reached. Reports each leg's time and older-page reads, frame times, drawn rows, resident history and WebContent memory. |
| `controls` | Three Sessions stream in three Projects. Two answers and a Stop are each timed from the click to durable acceptance and to acceptance on screen, with the provider's confirmation apart. |
| `reconnect` | The host receiver pauses until the engine broadcast overflows, then resumes: time to reconnect and to the exact content, resync count, and an exact final text. |
| `memory` | A 5 MiB output opened and closed five times: host and WebContent RSS before (after a 5 s settle), then sampled for 60 s after the last close. It records when each process returns within 10% of before; a missing return time means not within 60 s, and the last value over before is judged against the budget. Retained history bytes and DOM nodes are also kept. |
| `numbered-output` | Opens a 5 MiB command log of unique numbered lines five times. Separates cold open, first reopen and median reopen. Measures RSS and physical footprint at baseline and after 60 seconds. Then measures click through layout for three opens at a narrower width, verifies native selection, End and exact Copy, and compares with natural layout across widths, sizes and a Settings font change. |
| `large-diff` | The 10,003-row Work diff opens, scrolls and closes three times. It records cold open, slower reopen, longest scroll frame, peak mounted rows and WebContent RSS before, during and ten seconds after the last close. |

Run `pnpm native:matrix --group sidebar --dry-run` to preview both cases,
then omit `--dry-run` for two focused windows. Keep the window visible and
focused. The cases request dark mode, Full Motion and 1280 × 850. Each
scripted scroll spans 240 frame intervals. The report separates active CPU
from peak footprint over the whole phase. The sampler checks the host and
its WebContent, GPU and Networking processes every 500 ms. It can miss
shorter peaks. Resize notifications are a proxy for size changes only.

For a [paired comparison](plans/resource-stability.md#1-make-the-first-regression-reproducible),
keep the two stage directories containing `identity.json` and run
`pnpm native:matrix --case sidebar-40 --paired <stageA> <stageB>` or select
`sidebar-80`. This opens 12 windows in sequence, first three A/A pairs,
then A/B, B/A and A/B. See `pairs.json` under the printed output directory
for stage hashes, order, raw run paths, noise and signed B minus A deltas.
Higher and lower describe direction only. Confirm a gain separately.
Regular `--compare <matrixA> <matrixB>` prints all comparable metrics and
returns a nonzero status for gaps or incompatible cases.

`idle-window`, `short-reply`, `covered-reply`, `stream-shape`, `navigation`, `navigation-long`, `scroll-back`, `side-panel-markdown`, `large-diff`, `memory` and selected UI parity scenarios use the fresh store’s transparency unless
`BYTEBITE_CODE_MEASURE_TRANSLUCENCY` is `off`, `min` (10%), `low` (20%), `mediumLow` (30%), `medium` (40%), `high` (60%) or `max` (80%). Then the
window chooses it in the real Settings page before sampling. The run asserts the
page root, the shell and the native window opacity and records the result as
`raw.appearance`; `run.json` lists the variables under `conditions`. Four
diagnostic switches split the transparency cost. `BYTEBITE_CODE_MEASURE_BACKDROP=none`
adds a page style that removes every CSS `backdrop-filter`.
`BYTEBITE_CODE_MEASURE_WINDOW_MATERIAL=none` makes the measurement host keep the window
transparent without the native material. `BYTEBITE_CODE_MEASURE_WINDOW_SHADOW=none`
makes the measurement host turn off the window's shadow; the run asserts it
through the host's `window-shadow` marker and records `observed.windowShadow`.
`BYTEBITE_CODE_MEASURE_WINDOW_BACKGROUND=clear` makes the host back a transparent
window with clear instead of the product's 1% fill of its background color,
which reproduces the resting redraw cost that fill removes (GEN-228).
`BYTEBITE_CODE_MEASURE_WINDOW_OPAQUE=true` makes the host mark the window opaque while
it keeps its material, which separates the window's opacity flag from what it
draws; the run expects an opaque window marker. The four host switches exist only
in the `measure` feature. None of these switches is a product state.

The 5 MiB output workload also samples each fully open disclosure before closing it, so short open intervals appear in its memory measurements.

For a single UI parity case, add
`BYTEBITE_CODE_MEASURE_SURFACE_RESOURCES=1` to sample CPU, physical memory, device
GPU and energy during the interaction. The case's `results.json` contains the
timestamped counters. The interval includes UI captures and fixture visits in the first window. A deliberate restart ends that sample before the host quits. The case then continues verifying the restored window.

On supported Apple Silicon hardware the test sampler reads the SMC `PSTR` system
power sensor on battery or AC. It integrates consecutive watt samples over their
actual intervals and reports joules and mean watts. Both include other activity on
the Mac. Intervals shorter than the sensor update period (about one second on the
M2 test machine) have limited resolution. GPU utilization also covers the device.
Host and WebContent CPU, physical memory and available process energy counters are measured by their exact process IDs.
An unavailable reading is omitted. [SMC key reference](https://asahilinux.org/docs/hw/soc/smc/)

`BYTEBITE_CODE_MEASURE_MODE` is `light` or `dark`: the window chooses that Theme in
the same Settings page, and the run asserts the page root's dark class, so a
run can compare a transparency in both modes.

Two more diagnostic switches change the window after the transparency.
`BYTEBITE_CODE_MEASURE_PAGE` adds a page style: `blank` hides every element over a
transparent root, `still` stops CSS animations, transitions and the caret and
blurs the focused element, `flat` removes `will-change` and transforms,
`opaque` paints the page root opaque, `content-opaque` paints only the
conversation panel opaque, `nomask` removes every `mask-image`, and `reduced`
sets the root's `data-motion` to `reduced` as Settings' Motion would,
`nobreathe` stops the working bar's breathing text, `nospin` the spinners, and
`stepped` moves the spinners in 8 steps and the breathing text in 4 per cycle
(the app's own motion since GEN-264, so it changes only older builds),
and `nospin-still` stops the spinners, transitions and the caret but keeps the
breathing text; the
`short-reply` record keeps the root's `data-motion` after the stream as
`raw.motion`. In `short-reply`, `BYTEBITE_CODE_MEASURE_FRAMES=none` skips the
requestAnimationFrame frame recorder, so the stream runs without its rendering
update on every frame; the run then reports no longest frame. In `covered-reply`
the same switch keeps the stream passive and records frames only around
dismissal. Both protocols report the time from click to observed dialog
removal and to the first animation callback separately. Neither timestamp
measures a completed GPU presentation. Compare dismissal with `ready-reply`
on the same build. It opens Settings after the whole answer is visible,
keeps the Turn working, and checks that the text before opening, on the
first uncovered frame and after completion matches. Compare only dismissal
metrics between these two workloads. Streaming and wait durations differ.
`BYTEBITE_CODE_MEASURE_WINDOW_SIZE=<width>x<height>[@<x>,<y>]` resizes or moves the
window through WebDriver. Every run also records `observed.windowRect` and
`observed.rest`: animation frames, timer callbacks, DOM mutations and running
animations during two seconds at rest, counted before sampling starts.

The memory workload verifies the output by counting its text nodes' total
length and checking a bounded suffix. This avoids allocating a second full copy
when the output spans multiple nodes. The raw result identifies the readiness check.

Every workload also records engine lock wait and hold and commit time from
`measure_take`. Results go to `artifacts/measure/<time>/`. `run.json` holds the
identity record, machine, load average and store tool hash. There is one JSON
file per workload with store sizes and seeds, the condition of each run (the
first run in a series, otherwise warm; OS caches are never flushed) and raw
samples. `windows/` holds logs and screenshots, and `summary.json` the table.
The summary prints median and range per budget, and a ranked list of the slowest
parts. `pnpm native:measure --summary <run folder>` prints it again. Screen
times come from a MutationObserver, which is the DOM change, not the
paint. WebKit has no Long Tasks API, and a covered window delivers no frames:
its frame figures are then missing, not zero. Fewer than five runs are smoke
numbers, not a baseline.

## Evidence limits

The engine's late-output regression now waits for the run to end, checks that
the peer wrote its late text, and verifies that the settled Items are unchanged.
The native A2 case checks visible Stop and Interrupted through the test adapter,
which stops reading at the terminal frame. The one-off cold-build failure
didn't recur in the focused reruns. The store-lock failure fixed in
[GEN-90](https://linear.app/gencberke/issue/GEN-90) is a plausible explanation
for it, still unconfirmed ([GEN-36](https://linear.app/gencberke/issue/GEN-36)).

Ordinary installed-app and Finder-launch coverage is tracked in
[GEN-28](https://linear.app/gencberke/issue/GEN-28). See
[physical fixture acceptance](#physical-fixture-acceptance-still-required) for
physical-input requirements and the [parity checkpoint](design/ui-implementation-checkpoint.md)
for visual evidence. The [archived test record](archive/testing-evidence-2026-11-13.md)
retains exact historical failures, corrections, hashes and hardening results.
Keep failed attempts alongside later fixes and passing runs.

## Session foundation acceptance

`tests/native/session-foundation.mjs` adds N1–N5 and N7 to the default native/aggregate
check. `pnpm test:native --foundation` focuses that suite; `--case N1` through
`--case N5` focuses a case. N1 has completed/pending/failure variants. Existing
relaunch/reload cases select a Session from the real sidebar before inspecting
history. H5 uses a receipts trigger after entity writes and a schema greater than
the current schema for the newer-store rejection.
N4 (`pnpm test:native --foundation --case N4`) starts two Sessions in one Project
folder and confirms they share a Codex process. It matches approval and Stop
to each Session’s saved conversation and checks both show the same edit in Changes.
N7-hidden-window relaunches a completed Session, hides the owned host, shows that
a two-frame wait stalls (ended by a page timer, not the WebDriver timeout), then
restores the host by its PID and checks that frames and the hydrated history
resume. It needs an unlocked screen.

Genuine v1 SQL stores and capture provenance are committed under
`tests/fixtures/session-foundation/`. They came from the production engine and
Codex adapter at `7665f69` with an external scripted peer. Migration rollback uses
a real conflicting destination table after earlier DDL in the same transaction;
the entire original file must remain byte-identical.

N6 is a focused real-store engine test. It seeds 1,000 historical Items (2,048,000
text bytes), then measures 300 32-byte provider deltas and a completed Item.
SQLite audit triggers record INSERT/UPDATE/DELETE on every product table:
Sessions, Turns, Items, Requests, Projects, receipts, owned runtimes and metadata.
Prepared-Item deltas require zero writes; completion permits only the measured
Item, its Session and sequence metadata updates. The old build
fails the fragment-size regression; same-host measurements and the old benchmark
source are in `artifacts/session-foundation/cost/`. This measures engine ingestion
and serialized updates, not native rendering throughput. `tests/session-detail-cost.mjs` is the focused
renderer regression for indexed fragment notifications, unchanged rows and
sequence-fenced detail refresh; it runs in the aggregate before native acceptance.
Package results and live
H6/L2 evidence are recorded in [session-foundation-brief.md](archive/session-foundation-brief.md).

## Session continuation acceptance

`tests/native/session-continuation.mjs` adds T1–T8 to the default aggregate native
run. `pnpm test:native --continuation --case T5` focuses a deterministic case;
`pnpm test:native --continuation --live --case LT1` selects an explicit live case.
`LT1` checks file work and recall of a chat-only tag in an immediate follow-up
and again after Quit/relaunch on the same provider conversation. It checks
that the first two Turns share a provider process, distinguishes the warm
settings read from the new attachment, and verifies a fresh process after Quit.
`--built` reuses the current acceptance binary. No default check starts a model.
The authoritative results, exact build hash and live count are recorded in
[session-continuation-brief.md](archive/session-continuation-brief.md).

T1–T8 cover native follow-up, provider-free relaunch, legacy read-only history,
resume failures/retry, owned crash cleanup, cross-Turn approvals, older-version
warning, upgrade and cumulative output truncation/unknown activity. Adverse stale
commands use the real Tauri dispatch seam; ordinary flows use UI controls.
The scripted peer retains conversation files across its processes. T2 checks
launch and selection with the executable both missing and present, including a
separate version-probe journal. T5 observes an unrelated sentinel and another
store's live runtime surviving cleanup, then counts one fresh runtime, one resume
of the original conversation and one provider Turn. T7 checks work after dismissing the older-version warning, handshake failure and
continuation on a newer version after relaunch. T1 changes the version after
setup and checks that the saved conversation can continue. It then ends the idle
scripted Codex process and verifies one follow-up on the original conversation
in a fresh process. Direct negative commands supplement the ordinary UI send
path. The tests do not alter the UI's read-only state.
T4 sends the follow-up with Enter as soon as the composer offers Send after a
visible failure, and verifies one message on the original conversation.

Headless checks add duplicate follow-up across restart, terminal/cleanup ordering,
and real process loss after confirmation is enqueued but before its store commit.
The last case kills a dedicated child test process while ingestion is locked;
production code has no crash hook. A controlled version/setup race verifies a
late run observation cannot invalidate a newer draft. Existing ownership checks
inject failure in the second durable-token write before provider exec. Existing
cost coverage now checks truncated UTF-8 fragments cause no per-delta SQL writes.
Pre-acceptance version tests additionally hold the probe open to verify engine
state remains accessible, duplicate commands still start once, and changed setup
refuses a stale send without changing history or the new setup.

LT2 freezes the observed live runtime and detached worker before host loss,
checks that the worker survives the loss, then requires a successful kernel
SIGKILL observation from the relaunched host for that worker in the original
runtime coalition. All old PIDs and owned-runtime rows must be gone before the
follow-up. The optional adapter trace distinguishes a sent signal from ESRCH;
process disappearance alone cannot credit application cleanup. Freezing is
fixture control, not a production lifecycle change.

A command's retained output is capped at 8 MiB; the drop count saturates at u32
maximum and the UI then says "at least". A single JSON protocol frame over 8 MiB
still fails the transport guard; this is distinct from cumulative command output.

## Next-message model and effort

`pnpm test:native --built --ui-parity --case next-model` selects a saved
Codex Session's next model and effort, sends a follow-up, queues a message with
different effort and confirms the captured selections on the provider wire.
The next selection survives relaunch. Scripted Claude case CS1 checks the
saved model and effort and observes the live effort acknowledgement before the
follow-up prompt on the same CLI process. The Codex admission suite checks
stale catalog rejection at the engine boundary.

The `queue` control case steers draft text and a queued message during a
scripted Codex Default Turn, checks applied and rejected receipts, and verifies
that Codex Plan queues without Steer. Scripted Claude case CS5 queues while
Claude works and sees Steer offered on the row; CS13-steer and Antigravity's
AG4-steer steer a draft into the working Turn (D-83). The Codex admission suite exercises Stop during
an in-flight steer, uncertain delivery and late acknowledgements.
Use `--built --ui-parity --case steering-receipt-fixtures` for the pending
applied and rejected work-dock fixture captures. Pair them with the app
receipt captures from the `queue` case.

## Projects and Sessions acceptance

`tests/native/projects-and-sessions.mjs` adds PJ1–PJ7, PJManaged and two genuine v3 migration
cases to the default native run. Use `pnpm test:native --projects` or
`--case PJ1` through `PJ7`; `--case PJMigration` runs success and rollback.
`--case PJFork` branches at the first of two scripted Codex replies, checks
the saved source and fork, and captures both directions in light and dark.
PJ7 covers [Session worktrees](specs/session-worktrees.md) (GEN-74) in a
disposable Git repository with the scripted Codex peer: the headline's
workspace menu chooses a new worktree, the first Send creates `bytebite/<hex>`
and the provider starts in it while the checkout stays on `main`; Session
details name it; an existing linked worktree is listed and used; delete keeps a
worktree by default and, with removal ticked, counts the untracked file,
removes the folder and keeps the branch. It captures the menu, Session details
and both delete dialog states in light and dark. `--built --projects --case PJL7-codex`
and `PJL7-claude` are explicit live variants (never in the default run): one
short Turn in an app-made worktree on gpt-6-luna or Haiku 5.5 at medium. On
2026-12-06 both completed without a folder-trust or approval request, with the
provider's working folder the worktree.
Use `pnpm test:native --built --projects --case PJManaged` for the managed
workspace launch and relaunch without a preselected workspace. The case uses
isolated app data outside the checkout and captures the picker and workspace
notice alongside their fixtures in light and dark.
Fixtures under `tests/fixtures/projects-and-sessions/` are an unchanged logical
dump from the accepted native N2 run for subsequent messages and Codex resume, with provenance and hashes.

Project creation needs the real macOS folder chooser, beyond the embedded
WebDriver's DOM input. `BYTEBITE_CODE_MANUAL_PICKER=1 pnpm check` (or the focused native
command) opts into an actual-input handoff: same-byte executables are linked into
a temporary copy of the existing acceptance app identity. No signing or OS
permission change occurs. `artifacts/native/picker-request.json` identifies each
pending folder and bundle. The operator uses native input to select that folder,
observes the applied result, then writes the matching request id with status
`applied` to `picker-response.json`. The harness independently waits for the
stored Project and archives both records. Without actual input, related cases
remain unverified: the native command exits 3 and `pnpm check` lists them as
needing a person without failing. They are never counted as passed; direct real
bridge setup is only partial connected evidence, never a substitute UI pass.

PJ3 also holds a real SelectSession fetch transport request behind a local
promise, then forwards its original arguments to the actual bridge. It supplies no fake
receipt or state. This controlled scheduling verifies Send stays disabled while
selection is pending and that no provider work begins; the original bridge and
queued call are restored/released in finally. Ordinary PJ operations still use
the actual visible controls.

Group 2's initial Computer Use attempt failed with ScreenCaptureKit -3811. The
2026-11-13 follow-up successfully performed all actual folder selections, and
`BYTEBITE_CODE_MANUAL_PICKER=1 pnpm check` passed all 49 native variants. Evidence and
the historical unverified runs remain in [projects-and-sessions-brief.md](archive/projects-and-sessions-brief.md).
Default runs without actual picker input still honestly report the applicable
cases unverified; previous successful evidence is not substituted into a run.
Existing physical hover/keyboard debt stays open.


## Message attachments

Run `pnpm test:native --built --ui-parity --case attachments` for the scripted
Codex and Claude peers. The actual WebKit renderer receives browser-synthetic
file drop and clipboard events and sends their bytes through real IPC and
preparation. Codex covers CSV intake, attachments-only Send while a
real preparation command is held before transport, queued attachment preview
and removal, and saved previews and one queued dispatch after Stop and Quit.
Both peers verify native image blocks and saved attachment paths with exact
file bytes. The long text paste uses the same renderer intake as clipboard
text. This run writes light/dark
pairs for the drop overlay, image preview and queued attachment. It does not
touch the system clipboard or exercise Finder or the native picker.

For native pick, drop, and paste, use the foreground
`BYTEBITE_CODE_MANUAL_PICKER=1 pnpm test:native --built --ui-parity --case attachments-native-input`
handoff. The picker request file lists the action and the exact scratch file
under `file`. Handle requests in order.

1. `pick-attachment`: In the macOS chooser, press Command-Shift-G, enter the
   requested image path, and choose Open.
2. `drop-attachment`: Reveal the requested text file in Finder and drag it
   onto the composer in the staged ByteBite Code window.
3. `paste-attachment`: Use only the text in the requested scratch file. Paste
   it into the acceptance composer with a native app paste that restores the
   previous clipboard, or open the scratch file as text, select all, copy,
   and press Command-V yourself. The test does not read or write the system
   clipboard directly.

After pick or paste, reply with its matching request ID and status `applied`,
as in the project picker above. Finder drop advances when the host reports the
requested file. The paste observer admits only an actual
trusted paste event containing the exact scratch text. The case checks the
prepared previews and exact provider payload, removes the three scratch
sources after sending, and reopens their saved previews. A run without the
foreground handoff exits 3 as unverified.

Use `BYTEBITE_CODE_MANUAL_PICKER=1 pnpm test:native --built --ui-parity --case attachments-native-paste`
to repeat only the paste handoff, sending, and saved preview after deletion of
the scratch source. Use `--case attachments-native-pick` with the same
foreground handoff to choose the image, send it and reopen it from saved
history after removing the picker source. Use `--case attachments-native-drop` with the same
foreground handoff to check only Finder. It verifies the host drop event and
the real filename in the draft, provider input and saved preview. The physical
cases take best-effort screenshots directly.
The scripted attachment parity case supplies the light and dark pairs.

## Evidence records and current-tree limits

The [archive index](archive/README.md) routes to each accepted delivery's exact
commands, build hashes, passed/failed/unverified results and live-call ledger.
These are observations of those revisions. Existing dirty UI fixes do not inherit
their runtime or visual acceptance. The current [parity checkpoint](design/ui-implementation-checkpoint.md)
records the UI boundary; open verification work is tracked as Linear issues
([tracking](workflows/tracking.md)).
Raw artifacts are ignored and local. Another checkout may need the named run
transferred or reproduced; an absent artifact is never a fresh passing result.

The last engine hardening recorded 49 native variants on identical host bytes
across a broad run and focused PJ6 retry. The broad/aggregate commands remained
failed; no new aggregate pass is asserted by documentation maintenance. Exact
limits are in the archived test record, not a second living results ledger here.

## Documentation-only checks

`pnpm docs:check` validates owned navigation, anchors, plan/spec lifecycle and
word budgets on `AGENTS.md`, `docs/working-agreement.md`,
`docs/workflows/tracking.md` and `docs/testing.md`;
it is the first step of `pnpm check`. It has no native or model prerequisite.
For a docs-only change, run it plus whitespace checks; if the checker changes,
run Node syntax, focused lint/format and positive/negative temporary fixtures.
Do not run provider/native suites merely because a historical report moved.
A substantial reorganization also gets the fresh-context continuation check in
[documentation maintenance](workflows/documentation.md).

## Large messages and command output

Run `pnpm test:native --ui-parity --case large-content` for complete multi-chunk
user/reply/code/output rendering and real OS clipboard, head/middle/tail visible
reachability, Unicode/GFM, exact selection across a command-output segment boundary,
horizontal access to a long line, narrow output and reply/output copy after restart.
`--case large-output --ui-parity` exercises the existing retained 8 MiB output
policy with an explicit original-byte-loss marker; its complete retained value
and marker must display/copy exactly after restart. Only the external peer is
scripted; source files in the disposable workspace provide known provider text.

Use `--case output-fixtures --ui-parity` for the three pending output composites.
The helper waits for the requested fixture content because native navigation
can return while the previous page is still mounted. `--built` requires a matching
recorded product binary. Adjacent paging-smoke/chat-scroll protect anchor/live
behavior after completed-body ownership changes. Focused source checks are
`node --import ./tests/runaway-guard.mjs --test --test-concurrency=1 tests/app/history-text-residency.test.mjs tests/app/history-text-state.test.mjs`.

Compare full expected source with actual clipboard, not a DOM selection/preview.
Text/code/output hashes avoid logging megabytes; marker ranges intersect the
actual viewport. Prior clipboard plain text is restored privately. The
[journey record](journeys.md#a4-large-messages-and-command-output) owns exact source/build,
failures, full results, images and limitations. Do not interpret these selected
passes as arbitrary Markdown-size, multi-body budget/RSS or full PH acceptance.

## Current workspace Changes

Run `pnpm test:native --ui-parity --case diff-comments` to open the
mounted gutter action with a synthetic pointer event and use the file
heading route for both sides of the same path. Remove the other layer's
comment, refresh Git, reload and preview the original selection. The scripted
provider must see only the original excerpt on one explicit follow-up.
Compare the editor and draft in both themes against the pending fixtures.

Run `pnpm test:native --ui-parity --case workspace-changes` for the assembled
D-43 query/panel. It prepares disposable real Git state and drives visible
controls through Tauri/engine: tool-list counts across staged and unstaged edits,
external edits between the counts and panel reads, staged/unstaged cancellation, deletion, new/ignored/
binary/large files, exact OS clipboard, manual/reopen/settled-work refresh,
Session switching/restart and distinct no-Git/unavailable/error/Retry/clean states.
It compares index bytes, HEAD and refs around a product read. Only the external
Codex provider is scripted; test fixture Git setup writes no user repository.
`--case workspace-fixtures --ui-parity` captures the workspace Changes fixtures
separately. See [surfaces](design/surfaces.md#planned-surfaces-and-choices) for
the scope of the approved baseline.
Adjacent `--codex --case C2-file` protects the shared Pierre provider-card path.
Use `--built` only when the recorded binary matches the current product source.

Focused boundary checks are `node scripts/rust-command.mjs test -p bytebite-code-checkpoint --test working_changes`, `--lib git_read::tests` on that crate,
and `node --import ./tests/runaway-guard.mjs --test --test-concurrency=1 tests/app/workspace-changes-source.test.mjs`. These cover
repository/path scope, limits/process cleanup, non-UTF-8/filter/symlink behavior
and stale delayed reads that native input cannot deterministically schedule.
The [journey record](journeys.md#a3-current-uncommitted-workspace-changes) records actual
runs, comparison and remaining limits; no broader paging/live/M1 pass is implied.

The workspace case applies OS clipboard patches in a second disposable
repository. It checks executable and symlink modes, file/directory replacements
one row at a time, and both sections of a tracked file changing to a symlink.
It exercises custom diff prefixes and compares both rendered lines with the
`trackedTypeChange` fixture. It also checks
that unavailable counts do not say zero in accessible disclosure text. The
focused rendered-content regression is
`pnpm --dir apps/desktop test:file tests/changed-file-counts.test.tsx`.

## Physical fixture acceptance still required

F1–F6 remain physical-input obligations, not merely synthetic component checks.
Use light/dark and representative full/reduced-motion states, actual pointer and
keyboard input, visible focused/hovered targets and a case/action capture record.
Never inject focus or classes to manufacture a pass. Native prerequisite gaps
remain unverified; a fixture result does not establish a connected product flow.

| Case | Required observation |
| --- | --- |
| F1 | Session row/card hover, keyboard reachability, visible selected/focus state; child disclosure does not select its parent. |
| F2 | Timeline disclosure hover/focus, keyboard open/close and focus retention through collapse. |
| F3 | Message/code copy controls revealed by hover/focus; label, keyboard activation and visible confirmation within existing permissions. |
| F4 | Menu trigger, keyboard navigation, Escape return; existing rename/delete-cancel fixture interactions without destructive real-data operations. |
| F5 | Search palette fixture input/results navigation, dismissal and return to opener; no claim of real search/backend wiring. |
| F6 | Status controls' hover/focus, keyboard menu/popover opening and Escape return; no keep-awake/resource engine implementation implied. |

The [focus delivery record](archive/ui-focus-brief.md) preserves the accepted F5
focus-return correction and partial observations. Broader coverage remains open
until each required action has evidence; later row-menu observations close only
their exact surface, not all F1–F6.

## Durable queue controls

Read-only disposable-store diagnostics wait up to five seconds for an active
SQLite writer before reporting a lock error; they do not change the app's
transactions or retry a product command.

Run `pnpm test:native --ui-parity --case queue` for enqueue/delete, captured
model/runtime settings, FIFO continuation and drafting while Settings is open.
Its one-message trays compare with `composer/work-control` fixtures `queueOne`
and `queueInsteadOfSteer`. The latter uses Claude for its example, while the
scripted peer exercises a saved Codex Plan Session.
Run `pnpm test:native --ui-parity --case queue-recovery` for Stop, paused queue
persistence, the Resume hint, passive-only restart, provider failure and explicit Resume.
The `workspace-files` case selects real workspace mentions in the initial and saved
Session composers, checks one provider text input with the encoded relative path,
filters loaded paths and opens a match by keyboard
from New tab. The `delegation-archive` case also opens an archived parent from
the fixed sidebar section and restores it without triggering result delivery.

Use `--ui-parity --case agent-sender` to race two senders with the same
request ID and retry each once, stop the target, restart, resume in saved
order and open both senders from history. Count
provider inputs separately from visible labels.

Use `--ui-parity --case queue-during-stop` for the first message entered
while Stop is pending. It must survive restart and reach the peer once on Resume.
These cases drive the assembled real app against the external scripted Codex peer and
inspect its disposable store/traffic. They do not establish installed-provider
queue fidelity or later model/mode/steering support.

`--ui-parity --case concurrent-session-controls` streams three Sessions in
different Projects. It delivers the last first-message receipt after the
reader has switched back to the first Project and checks that its history
stays open without another read. It then delays a real history response between
the host and renderer while another Session answers and a third stops. It
checks the queue and a rejected Steer against each Session, including after
late delivery. The artificial hold is separate from the measured host round
trip. This case does not measure contention inside a SQLite read.

`--ui-parity --case covered-replacement` holds a real final text response
across Settings dismissal. The previous short reply and loading status
stay visible without Copy. Delivery restores the full final Markdown and
the case verifies what Copy writes without changing the system clipboard.

The [journey record](journeys.md) keeps build identities, failed attempts and
historical mock/real visual comparisons.

## Blocking question subset

The scripted Codex question cases run the real source, engine and adapter through the
shared QuestionCard; only the external provider is scripted. Run sequentially:

```sh
node scripts/native-acceptance.mjs --built --ui-parity --case questions
node scripts/native-acceptance.mjs --built --ui-parity --case question-stop
node scripts/native-acceptance.mjs --built --ui-parity --case question-restart
node scripts/native-acceptance.mjs --built --ui-parity --case question-expiry
```

They exercise required single choice/Other, navigation drafts, accepted answers
across renderer reload, outcome-less native closure, Stop, host-loss expiry and
pre-submit native expiry without replay. A submitted Codex answer stays
unconfirmed even when its Turn completes, because the wire closure has no
answer-specific outcome (settled under [GEN-20](https://linear.app/gencberke/issue/GEN-20)).
Installed-provider question fidelity is a separate live gate, run
under GEN-20; these scripted cases alone are not owner acceptance.

For the connection path, `pnpm test:native --built --ui-parity --case
question-lifecycle` exercises Answer, Stop with an unanswered question, and
host loss with another unanswered question in one scripted run. The pending
comparison preserves the fixture's Cancel control. The app offers Answer or
Stop while its provider blocks for a response.

Installed runs are explicit and use disposable workspaces. Run `pnpm
test:native --built --installed-questions --live --case codex` or the same
command with `--case claude`. Each sends one synthetic read-only Turn in the initial permission (no Plan, D-60),
using the authorized GPT-6 Luna or Claude Haiku 5.5 at medium effort. Before
Send the case checks the selected model ID and displayed effort against the
provider catalog. Unexpected blockers fail the case and trigger app cleanup.
The visible card and correlated transport establish the actual answer. Claude also
checks that a native ExitPlanMode proposal produces a saved Plan and the
provider receives a denial for the mode change. A provider that never issues
the native request does not satisfy the case.

The `--ui-parity --case questions` flow also checks one async message card, a live steer and replay suppression. It saves consistent SQLite backups at
submitted and settled boundaries, with schema/sequence/hash provenance. The
[paged-history v6 fixtures](../tests/fixtures/paged-history/README.md) were exported
from these actual runtime stores. Backup/import comparison proves the fixture
origin; it does not establish the new schema's migration or bounded paging.

## Cold history read failure and Retry

Run `pnpm test:native --ui-parity --case history-read-retry`. It first fails the
initial Turn-window read with a real SQLite lock, then recovers through visible
Retry in the same Session. An idle saved Session
has four completed Turns; reselecting loads only the latest three. The runner
delays the actual cold body request before forwarding it, holds a real external
SQLite `BEGIN EXCLUSIVE` beyond the existing busy timeout, then forwards the
unchanged request. Only the acceptance build allows the two read-lock cases
(`history-read-retry` and `history-nested-resync`) to use DELETE journaling on
their disposable stores. WAL lets readers continue through an exclusive writer. It separately exercises an older-page failure. No fake IPC
response, store content or domain event is injected.

Require a readable local Retry, no global storage failure, preserved validated
messages/anchor, no automatic retry loop, another honest failure while locked,
and recovery after rollback plus Retry without relaunch. Verify complete UTF-8
body/OS clipboard, narrow Retry visibility and subsequent Send. Always rollback/
close the external connection before app cleanup; do not attempt writes while
holding the lock, since write failures follow a separate policy. Prior clipboard
plain text is restored privately, not every clipboard format.

The [journey record](journeys.md#a4-cold-history-read-failure-and-retry) owns source/build,
failed attempts, eight-frame offsets, pictures and limits. Preserve the existing
cold-corruption global-refusal engine check. This selected read-only contention
case does not establish live append/resync failure races or physical wheel/motion
acceptance. `--built` requires the recorded matching product binary.

The `history-nested-resync` native case also holds the actual nested anchor
request before forwarding it, fails it under a real SQLite lock and checks the
same open output node, inner position and outer anchor through failure and Retry.

## Paged history PH1–PH9

Run `pnpm test:native --paged-history`, or add `--built` for an already recorded
matching native build. The default route runs 16 distinct real-app cases serially;
`--case PH1` through `PH9` select the relevant native subset. Individual cases are
`history-traversal`, `paging-smoke`, `history-nested-resync`, `large-content`,
`large-output`, `history-diff-revisions`, `history-file-pages`, `history-pressure`,
`history-read-retry`, `history-selection`, `history-resync`, `history-archive-gap`,
`chat-scroll`, `history-multi-restart`, `history-migration` and `history-corruption`.
Traversal, multi-restart and corruption import the tracked 41-Session
[browse store](../tests/fixtures/paged-history/README.md#browse-store) into a
fresh store, so no case needs local `artifacts/` evidence. The deterministic
aggregate also registers these cases; a pass of this suite
alone does not imply a global aggregate pass.

`history-nested-resync` and `history-file-pages` also hold a real older read
with the first retained call or file below the top of the viewport. Both the
loading state and the inserted page must keep that row within two pixels of
its initial reading position. The previous page must remain reachable.

`history-pressure` holds the first page of a running command while a
final 1 KiB append brings its output to 7 MiB. Copy must stay unavailable
until hydration, the reader must advance without repeating offsets, and
the complete copy must match the source before resync and trimming.

Only external provider peers are scripted. Native tests drive actual UI/IPC,
engine, adapter and SQLite, delay actual requests/responses without changing
their payload, cause genuine broadcast lag through an acceptance-only receiver
pause and check the actual clipboard. Prior plain-text clipboard is privately
restored. Temporary stores/workspaces and exact owned processes are cleaned.
The canonical-v8 native inspector reconstructs saved data for assertions; it
also retains the genuine legacy fixture format for migration checks. It is not
a production renderer data source.

Traversal records exact IDs, bounded response/retained counts, DOM nodes and
cache release. Nested/pressure cases check mounted-node and inner/outer anchors
across actual resync. File refresh checks an expanded file beyond the first
descriptor page and captures before Copy's separate scrollIntoView interaction.
Pressure covers two full outputs, an honest admission error preserving old data,
disabled Copy, held Retry and exact recovered retained tail/loss notice. Matched
pending fixtures are captured after core resource sampling has finished.

PH9 also requires the existing engine real-store/decode/index/rollback checks;
the native alias alone is insufficient. Native sampling every 500 ms attributes
only exact host/WebContent PIDs; RSS is not heap or the serialized cache budget,
and sampled CPU is not a percentile or input-latency benchmark. Sampling skips
intervals while a prior sample is still pending. A lost process fails its run
and lets the measurement series continue. Both PIDs and process start times
stay fixed across phases in one WebDriver session. A read-only
acceptance getter/trace supplies diagnostics, never behavior input. Arbitrarily
large unfinished provider memory and a giant Markdown renderer are not promised.

The [history-foundation completion record](journeys.md#a4-foundation-completion) pins source,
build, PH matrix, failed attempts, measurements, fresh pictures and limits.
Viewport positioning and synthetic edge events do not prove physical input.
Fixture approval, static appearance, actual motion timing and owner acceptance
remain separate from automated runtime checks.

## Claude provider selection and installed acceptance

`pnpm test:native --claude --case CS1` picks Codex, then Claude, from the harness
rail in the model picker (GEN-192), a checked disposable workspace and a completed Session.
Only the external Claude and Codex executables are scripted. The app, IPC,
engine, adapters, runtime owner and SQLite are real. The other scripted cases
use the same setup and run without a live model:

- CS2: the approval card names the Write target before Allow once; the scripted
  tool writes its file, the receipt and the succeeded work are shown and saved,
  and the Turn completes.
- CS3: the user denies the Write approval, the scripted tool writes no file,
  the receipt and the declined work are shown and saved, and the Turn completes.
- CS4: AskUserQuestion answered in the question card; the exact answers reach
  the provider, the receipt shows them and the Turn completes.
- CS5: Stop while a Turn streams; the interrupt goes over the native protocol,
  output after it is not shown, the provider processes end, the composer can
  send again and the interrupted Turn is saved. The first Enter after Stop starts
  a single follow-up on the same Claude conversation, and that Turn completes.
- CS6: allow or decline MCP consent in the approval card. The scripted process
  receives the chosen answer and both Turns complete.
- CS7: Stop while a Write approval is pending; the card gives way to a
  Cancelled receipt during Stopping, no answer is sent, no file is written and
  the interrupted Turn is saved.
- CS8: Stop while the scripted command has a child process; the recorded child
  and the provider processes are gone after the interruption.
- CS9: the provider withdraws a pending approval; the card gives way to a
  Cancelled receipt, nothing is answered and the Turn then completes.
- CS11-subagents (GEN-68): two `Agent` children, one backgrounded, are one
  group in the parent Turn; the foreground child's request card names it and
  is answered; no child text joins the reply; the backgrounded child finishes
  after the Turn. On reopening, select a child from the Turn while the list
  and detail reads are held, check Back during loading and after release,
  and verify that both children restore settled.
- CS12-hosted: hosted advisor and web search results, one failed advisor and
  a client tool with a reused id stay distinct. Expand the search to read its
  input and result, check the saved outcomes and compare the tool run fixture.
- CS12-hosted-shell: expand a failed hosted shell among seven calls. Verify
  the literal multiline command including outer whitespace, exit code and
  readable output without the service signature.
- CS13-steer (GEN-320, D-83): while a command runs, a queued row offers Steer
  and Mod+Enter steers the draft. Claude receives it as a `next` user message
  that is not marked synthetic, the guidance shows applied inside the Turn,
  and that one Turn completes.
- CS14-late-steer (GEN-354) steers a queued message that Claude starts after
  the first result. Check both replies before and after reopening the Session,
  a drained queue and exactly one native steer.

`pnpm test:native --claude --live --case CL1` opts into the installed Claude CLI
and existing sign-in. Live calls are never part of default checks; the models
below are allowed without asking ([D-63](decisions.md#d-63-live-runs-with-claude-haiku-55-and-gpt-6-luna-at-medium-need-no-further-permission)),
and any other needs the owner's word. The suite requires the catalog alias `haiku`,
resolved model `claude-haiku-5-5` and effort `medium`, selected through the UI;
unavailable values fail rather than selecting another model. Cases:

- CL1: exact file write (answering approvals if requested), recall of a chat-only
  tag in an immediate follow-up, then Quit/relaunch, passive history read and
  recall again on the same native conversation.
- CL2: genuine Write permission denial and absent file effect.
- CL3: genuine AskUserQuestion and exact answer routing.
- CL4: Stop during foreground command work, including owned shell/sleep cleanup.
- CL5: Stop while a native permission request is pending, without a file effect.
- CL6: genuine Write permission allowed once, with exact file bytes afterward.
- CL7-background-continuation: a real Bash task outlives its user Turn. After release, Claude starts a provider-origin Turn and reports a task-notification result on the same Session.

`--built` reuses a matching native build. The acceptance-only transparent Python
proxy records protocol frames and process identities for the installed executable;
it does not script replies, change policy or record the auth-status response.
The runner retains screenshots, wire evidence, isolated store and exact build hash
under `artifacts/native/`. Deterministic and installed evidence remain distinct.

Set `BYTEBITE_CODE_ACCEPTANCE_BACKGROUND=1` to keep acceptance windows hidden and avoid
activating over the owner's work. This switch exists only in acceptance builds.
WebKit, IPC and engine remain real; screenshots settle finite animations in
hidden windows. Such captures do not verify physical focus, native window
material or animation timing. The run records `backgroundWindow` explicitly.
Hidden WebKit windows deliver no animation frames, so the skeleton, paged-history
and other frame-dependent suites time out when hidden.
Layout reads in the paged-history cases wait for a settled value
(`tests/native/layout-settling.mjs`) instead of a fixed number of frames: a frame
callback runs before ResizeObserver restores the reading anchor, so one early
frame can show a position that is never painted. A value settles when it stays
within 0.5 px for eight frames and 100 ms (scroll positions: five frames and
50 ms), within 5 s; the case then asserts on the settled value. A wait that times
out names what it waited for, the frames seen, the window's visibility and focus,
and the last values. The default run therefore
uses visible windows and hides only the work-mode suite, which requires it.

The embedded WebDriver's click is not a pointer press: it centres its target
with `scrollIntoView({ block: 'center' })` and then calls `element.click()`.
Every click is therefore also a reader scroll. History preserves the reader's
place, so after a click the view may no longer follow new work, and a target
close to the top of a short loaded window lands on the very top and loads earlier
content. A case that depends on the reading position places the target itself and
presses it where it is, or returns through Jump to latest, as a reader would.
Counting mounted Turns after a reopen is also wrong: a reopened Session mounts
only its latest Turns.


## Live chat matrix and release parity

`pnpm test:native --built --live --case matrix-<provider>-<scenario>` drives one
installed-provider chat flow (`tests/native/live-chat-matrix.mjs`): `recovery`
(Stop with a queued follow-up, Quit, relaunch, Resume once), `consecutive`,
`fifo`, `stopstream`, `toolstop`, `approvalstop`, `decline`, `restart` (Quit
with a pending approval), `crash` (provider SIGKILL), `edited` (first Turn's
Edited line), `links` (`path:line` links), `scroll` (reading position during a
long reply) and `concurrent` (two Sessions in one Project); Codex only:
`foreground`, `server` (a loopback server in Full access, stopped from the
Session inspector) and `steering`. Each case sends tiny prompts with the
authorized models and is explicit, never part of a default run.

`pnpm test:native --built --ui-parity --case m1-parity` captures the composer
idle, image, mixed-attachment and Stop-requested states and the Edited line's
tooltip beside their fixtures, recording draft type size, wrapping and control
alignment. The embedded driver's Enter is a synthetic event that cannot
activate a native button, so keyboard activation of the Edited line needs a
person.

`pnpm test:native --built --ui-parity --case m2-parity`
(`tests/native/m2-parity.mjs`) drives the sidebar Activity view
([GEN-77](specs/activity-view.md)) and Session archive and restore
([GEN-45](specs/session-archive.md)) over one private store in four launches
of the scripted Codex peer: a failed Turn, then settled, pinned, projectless,
waiting-for-approval and working Sessions, the read failure in Recent and,
marked unread, in Needs you before the approval (GEN-290), ⌘1/⌘2, all four combinations of the Activity checkboxes from
the view button's menu, filtering to Working and revealing hidden requests, a card's worktree from a worktree Project, the saved
view across relaunch, Archive from the Session menu and its working-Turn
refusal, the Activity archive shortcut, independent archive and deletion presets (Off, 3, 7, 30 days), Open, Restore from the
composer and the list, and archive state across relaunch. Refused saves come
from a SQLite trigger on the private store, last in a launch because the fault
latches; the triggers are added and dropped in one transaction that waits out
the engine's lock. It writes `observations.json` and Target, or Pending fixture, beside
Test app pairs in light and dark. A wrong behavior fails after the pairs are
written; fixture states the scripted app cannot reach are listed with their
reasons instead.

## Delegated tasks and OpenCode

`pnpm test:native --built --ui-parity --case delegation`
(`tests/native/delegated-tasks.mjs`, [GEN-69](specs/session-delegation.md))
has the scripted Codex peer's `delegate` scenario call `delegate` through the
app's agent endpoint, from its own process, with the arguments in the control
folder's `delegate.json`; the child runs on the scripted Claude peer's
`approval` scenario. It checks the child's line in the parent's Turn (title,
Claude's mark), the child's approval in the parent's dock answered there, no
additional parent prompt for permission review, the delivery Turn shown in the open timeline, the child's file, one
delivery prompt and one end line in it, the child off the sidebar,
Open Session, and after Quit and relaunch still one delivery (watched for three
seconds). `--case delegation-archive` archives a parent whose child waits:
the dialog with Cancel focused, Archive when it ends with its waiting line,
then the archive once the child's approval is answered, with no delivery; then
Stop and archive for a second parent, one interrupt to its child and its Turn
Interrupted.
`--case delegation-limit` stops the result delivery at the scripted Codex
peer's usage limit before any reply. Reopen the store, Resume once, and
compare the input with the original result and the opening with the child's
line. Only the provider receives the possible-repeat warning.

`--case delegation-push` also sends the actual delegation receipt as an MCP
tool result padded beyond the history preview, checks that the store keeps
it and that the child alone represents it during and after the Turn. It
keeps the parent's first Turn working after
`delegate` (`delegate-hold`; `finish-turn` ends it, `inject-read` has the
parent echo each note as input on that Turn) and runs the child on the scripted Claude
peer's `text` scenario at its parent's level, where `report-parent` has it
send that text to its parent through `send_message` and reply once
`release-report` exists. It checks that the report and then the result
reach the provider inside the working Turn (`delegate-inject` in the
journal), each as one line of the child in the Turn's work and no message
bubble, and that no delivery Turn follows when the Turn ends.

`--case opencode` (`tests/native/opencode-app.mjs`,
[GEN-302](specs/opencode.md)) chooses OpenCode with the scripted OpenCode
peer's `subagent-stop-question` scenario: Full access and Manual on the permission menu, with no Plan control, a Turn whose working subagent opens in the detail panel, Stop closing the process
without `session/cancel`, a follow-up that loads the conversation in a new
process and answers a question on one card, a switch to Manual with an agent-endpoint checklist during edit approval and both steps completed after the write, Decline and Stop during separate pending edits with no further write, and the Providers row. Each case writes pending fixture pairs in
light and dark.

## Compaction, Keep awake and resources

`pnpm test:native --built --ui-parity --case compaction`
(`tests/native/idle-compaction.mjs`, CP6 of [GEN-73](specs/idle-compaction.md#verification))
runs the scripted Claude peer's `compact` scenario, whose ordinary replies
report 241,240 tokens of context and whose `/compact` is held by
`hold-compaction` until `release-compaction` or an interrupt. It checks Settings
→ General's "Compact idle sessions" (While you're away by default, When you return, Never), a
`/compact` from the slash menu with its notice running and completed, then
makes the Session stale by moving its latest Turn's saved settle time back 71
minutes in the case's store while the app is quit. After the relaunch a message
waits in the queue tray (no Steer offered, the sidebar row not working) behind
the running notice, which completes as "Context compacted before sending"
before the message's own Turn.

`--case keep-awake` and `--case resources`
(`tests/native/keep-awake-and-resources.mjs`, KA2 and RU3 of
[GEN-44](specs/resource-usage-and-keep-awake.md#verification)) run on the
scripted Claude `approval` scenario, whose Turn works until its approval is
answered. `keep-awake` picks Agent, On and Off from the cup's menu and reads
the cup's state beside `pmset -g assertions`: Agent held while the Turn works
and released when it settles, On held with the window closed (needs
Accessibility access, recorded when missing), Off and Quit releasing, and the
relaunch holding the saved On. `resources` reads the popover's first sample
(memory, no CPU) and the next (CPU), records whether closing the popover and
hiding the window stop sampling (a new watch's first sample shows again) and
the page's `visibilitychange` events, then opens the Session from its row.
Each case writes its fixture pairs in light and dark.

## Provider work modes

`BYTEBITE_CODE_ACCEPTANCE_BACKGROUND=1 NODE_OPTIONS=--max-old-space-size=2048 pnpm test:native --work-modes --built --case WM-Codex`
and `--case WM-Claude` exercise the real controls with scripted external peers.
They verify effective modes, that no Plan control shows (D-60), a Session saved
in Plan (seeded through the engine command) surviving restart and leaving Plan
when a permission is chosen, unchanged conversation identity and immutable
accepted modes. Screenshots pair provisional fixtures and native controls in
light/dark, full/reduced still states, at ordinary and narrow widths.

Explicitly authorized installed checks use `--live --case WML-Codex` or
`--live --case WML-Claude` (`--live` is implied by a `WML-` case). Required models are gpt-6-luna / medium and
Haiku 5.5 / medium respectively; no substitution. They add exact Auto file bytes and a protected/outside-workspace Full
access write. `--live --case WML-Claude-restrictions` checks bypass refusal,
a path deny rule and a PreToolUse hook in separate disposable workspaces.

Run these jobs serially; use `CARGO_BUILD_JOBS=2` for the build. The working
folder and ByteBite Code store are disposable, but the installed provider keeps its
normal user environment and conversation history. Native Codex test conversations
can therefore appear in the desktop sidebar even when acceptance windows are
hidden. These tests neither hide nor delete those provider histories.

## Windows linked pages

Run `pnpm test:native --ui-parity --case html-page` for interactive pages,
isolation and the provisional card comparison. Then use the same binary with
`pnpm test:native --built --ui-parity --case html-page-unavailable`. The
second case disables connection allowlists in its own WebView2 process and
checks both direct host rejection and the ordinary file viewer.

For DNS evidence set `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` only for the
positive scripted run to `--log-net-log="<absolute path to a private file>"`.
Inspect the WebView2 NetLog after exit. Require a speculative
`HOST_RESOLVER_MANAGER_REQUEST` for `preview-control.localhost` and none for
`preview-denied.localhost`. Both names are local. A missing control is
inconclusive. Keep raw logs local.
