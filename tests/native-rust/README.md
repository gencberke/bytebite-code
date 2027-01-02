# Rust desktop testing

## Check a local workflow

Use the [GPUI candidate and platform prerequisites](../../docs/platforms.md#rust-desktop-candidate).
From the repository root, record `git rev-parse HEAD` and `git status -sb`.
Build the test driver and scripted Codex peer together. Choose the command
for your host. Run one build at a time. Keep this driver out of packages.

**Windows** in a Visual Studio developer shell

```powershell
cargo build --locked --profile native-release --target-dir target/native-measure --features bytebite-code-native/driver -p bytebite-code-native --bin bytebite-code-native -p bytebite-code-codex --bin bytebite-code-scripted-codex
```

**macOS and Linux** also need the launcher

```sh
cargo build --locked --profile native-release --target-dir target/native-measure \
  --features bytebite-code-native/driver -p bytebite-code-native --bin bytebite-code-native \
  -p bytebite-code-codex --bin bytebite-code-scripted-codex \
  -p bytebite-code-runtime --bin bytebite-code-launcher
```

**All three platforms**

```sh
node tests/native-rust/flow.mjs --bin target/native-measure/native-release --check-build
```

The preflight checks markers and prints binary hashes without launching
the app. For the first-run flow on an unlocked Mac or Windows desktop,
announce the window first. The runner uses a new profile and a scripted peer.

```sh
node tests/native-rust/flow.mjs --bin target/native-measure/native-release --case welcome
```

On Linux run as a normal user with Bash, coreutils, procfs, Xvfb, xauth,
mcookie and dbus-run-session. The runner prints a private run directory
on its first line. Use the printed directory for the final check.

```sh
STEPS="$(mktemp -d)/welcome.json"
node tests/native-rust/journey-input.mjs welcome linux --out "$STEPS"
bash tests/native-rust/linux-flow.sh target/native-measure/native-release "$STEPS" welcome
```

After the run, replace the example path with the printed directory.

```sh
node tests/native-rust/journey-input.mjs welcome linux --check /tmp/bytebite-native-XXXXXXXX
```

This verifies one workflow. Select a [journey](journeys.mjs) matching the
change for further evidence. Xvfb cannot verify Wayland behavior. Examples
below using `target/release` assume a separate release driver. Pass the
actual directory holding the matching binaries.

## Paired macOS measurement

Run from the candidate checkout on one unlocked Mac. Use a quiet foreground
desktop with stable power, a display large enough for a 1280 × 850 client area,
Xcode command line tools and the repository's native test dependencies. Keep
the measured window in front through both runs. Follow the repository's
approval and serialized build rules. Each pair opens two real windows in
sequence. Budget about four minutes for a baseline pair and five for an
`--everyday` pair. No installed account is needed.

## Prepare the inputs

Use the clean checkout of the verified beta source. Keep the release tag,
package hashes, source SHA and build logs with the evidence. The staged host
uses the real beta Tauri UI with acceptance, embedded WebDriver and measure
instrumentation. It is a separate build from the signed distributable.

```sh
pnpm native:build --release --stage --measure
CARGO_TARGET_DIR=target/measure cargo build --release -p bytebite-code-engine \
  --features measure --bin bytebite-code-measure-store
```

Record the exact directory containing the staged identity.json and bin/.
In the candidate checkout build the driver with a separate target directory.
Record the source identity before and after building and retain the executable
digest. Rebuild if the source changed. The GPUI driver enables acceptance
and GPUI test support. The workload does not request screenshots.

```sh
node --input-type=module -e "import {sourceIdentity} from './scripts/source-identity.mjs'; console.log(sourceIdentity())"
CARGO_TARGET_DIR=target/native-measure cargo build --profile native-release \
  -p bytebite-code-native --features driver --bin bytebite-code-native
node --input-type=module -e "import {sourceIdentity} from './scripts/source-identity.mjs'; console.log(sourceIdentity())"
shasum -a 256 target/native-measure/native-release/bytebite-code-native
```

The `native-release` profile in Cargo.toml is the one that packages ship, so
measure with it. The runner also accepts a plain `release` build. Set
`CARGO_PROFILE_NATIVE_RELEASE_LTO=fat` for a comparison build and copy each
executable to its own folder named `native-release` before the next build.

Set BETA_STAGE, BETA_COMMIT (full source SHA) and BETA_CHECKOUT to the
verified values. Only use trusted local artifacts from the builds above.

```sh
node tests/native-rust/measurement.mjs \
  --stage "$BETA_STAGE" --beta-commit "$BETA_COMMIT" \
  --generator "$BETA_CHECKOUT/target/measure/release/bytebite-code-measure-store" \
  --candidate "$PWD/target/native-measure/native-release/bytebite-code-native" --pairs 2
```

The command verifies the beta stage and release driver marker. It copies
both hosts, one launcher, one scripted Codex peer and the generated-store
tool into a short private stage and checks their SHA-256 hashes. Every launch
uses a fresh home, control directory, workspace and copy of the same generated
database at the same path. The native driver also gets its private store lock.
The script removes inherited provider and measurement overrides and deletes
its own stage on exit. It never opens an installed profile. The Tauri fixture
uses the existing embedded WebDriver port and the existing targeted focus
helper when necessary. A failure stops the series before another launch.

## Workload and evidence

Keep the display awake and unobstructed. Pairs alternate order, starting
with Tauri then GPUI. Use `--first gpui` to reverse the order or replace an
excluded pair. Record the exclusion and the new seed digest. Keep the same
workspace inputs, script and build identities. One pair is exploratory.
Use balanced pairs to report ranges. OS caches may remain warm. Each run
receives a private database copy, using copy-on-write when available.

| Route | Exercise | Evidence |
| --- | --- | --- |
| Default | Seed 200 Sessions with 10 Turns and 10 items each. Repeat in one process for one warm-up and two measured rounds. | Each round toggles the sidebar six times each way, sends into a new Session, types `x` during 64 scripted fragments, then interrupts the same Turn. Verify the retained draft and one provider send per round. |
| `--dense` | Same foreground route with 300 one-byte fragments in bursts of three about every 50 ms. | Synthetic stress for about five seconds. Compare only like streams. Check elapsed time and peer counts separately from the initial partial reply. |
| `--everyday` | One launch on a Session of 200 Turns: 20 seconds of the animated New session, ten of the settled conversation, scrolling, 40 keys at rest, the window behind another app, the hidden app, and a second Session streaming in the background. | Each phase proves the window state it needs. Verify the conversation, the Turns passed by each scroll leg, the typed draft, one provider send and a stream that outlasts its sample. |
| `--history` | Open one generated Session of 200 Turns and 2,000 items. Scroll up and return to the tail. | Compare visible Turn IDs with the database, require older history and an observed return. This samples a prepend without reading every row. |
| `--panes` | Open two Sessions and stream into both before stopping one. | Correlate both visible panes with the provider journal. Verify which Turn was interrupted and which completed. |
| `--preview` | Send once, open a workspace HTML report, expand it, let the script collapse it and leave the tab. Repeat from the same link. | Verify three cycles, check child attachment and sampled WebKit presence, and inspect the five-second intervals with the preview hidden. A detached child can still occupy memory. |
| `--preview --hidden` | After foreground recovery, hide only the staged host for a separate 30-second idle sample and restore it. | Match the executable, PID and start time. Require confirmed hidden and inactive state, then foreground restoration. The native driver waits on a timer without requesting frames. Inspect `hidden` separately. |

Use the active samples for each screen and round. Exclude warm-up,
setup, idle and recovery waits from active medians. The full run also
reports idle, sampled peak and 30/60-second recovery after the final
interaction. On the stream route, `idle` measures the animated new session.
`lateRecovery` measures seconds 30 through 60 after the last interruption,
a subset of `recovery`. Other routes use the same interval after their own
final interaction. Compare like routes only. Keep the raw provider counts,
missing metrics and excluded pairs alongside differences and ranges.

Reading the state at a mark runs inside both measured apps. The `quiet`
metrics leave out 100 ms before to 700 ms after every mark on both clients.
The uncut metrics keep their old meaning and names. Read both. `steadyStream`
covers 1.5 to 4.5 seconds after the stream mark, without the first render or
a tail. Neither correction makes an app cheaper. Input runs on a schedule
inside each app: the driver's `repeat` step and a page script on the beta. A
run manifest with `driver: 2` marks this. Compare toggle and stream figures
of earlier manifests only with each other.

`summary.json` gives each metric a verdict that must hold in every pair by
more than 5%. `unequal motion` means that the scene frame rates differ, so
compare `scene.*.cpuMsPerFrame` instead. Memory and the provider keep their
verdict. `oneSided` lists metrics that one
client did not produce. `balanced` needs an even number of at least four
pairs. `diagnostics` holds launch and input latency from the app clocks.
In a GPUI record, `work` counts redraws of each view between marks and
`helpers` lists every process the app started.

Read the timestamped folder under artifacts/native-rust/. The run manifest
records the beta stage, machine, staged hashes, generator output and runner
checkout identity. Match the latter and candidate hash against the build
records above. The runner cannot infer a binary's source revision from its
filename. Each client record contains timestamped observations, raw process
counters, peer evidence, phase metrics and exclusions. The summary shows
candidate minus beta differences per matched pair and per-metric counts,
medians and ranges. Exit 0 means all requested pairs matched. Exit 2 means
one or more comparisons were excluded. Other failures stop the run.

- The macOS sampler extends tests/native/measurement-macos.m in scratch.
  It samples at roughly 500 ms intervals. Each sample verifies the host
  executable path and tracks process start times. App footprint sums the host,
  descendants and WebKit services in its resource coalition, excluding the
  scripted provider and launcher subtree. Web is a subset of app. Total adds
  provider costs. MiB uses physical footprint, not RSS. Peaks are sampled
  maxima from idle through recovery. The 30/60 s points use the nearest
  sample within 750 ms of each recovery checkpoint.
- CPU is the change in cumulative user and system time divided by elapsed
  time. One fully occupied core is 100%. Report idle and interrupt wakeups per second and
  process energy in joules when available. Process churn invalidates a
  group’s cumulative deltas for that phase. Check missing metrics before
  interpreting a comparison. Sampling can miss short-lived helpers.
- CPU percent depends on clock speed and core type. Compare instructions and
  cycles per second beside it, above all between separate series. Disk
  figures are physical reads and writes and the logical writes behind them.
- `gpuMsPerSec` sums the GPU time of the app's processes from the registry
  entries of its Metal clients. The `device` rows cover the whole machine:
  the compositor's CPU and GPU time and the busy time of all cores. They
  include other apps and stay outside every app total. These private
  registry keys can change, and a missing value stays missing.
- Focus loss, occlusion at checkpoints, unstable power, serious thermal
  pressure, incomplete counters, unexpected GPUI WebKit processes, unavailable
  Tauri helper attribution and mismatched viewport, scale, theme or motion
  exclude affected comparisons. Check raw observations for startup gaps.
- Launch to usable is an upper bound that includes driver setup. For the
  default route, check `renderProbe` separately. In-app clocks start on
  Enter, the typed key or Stop mouse-up. They end at the callback after
  the visible partial text, edited draft or acknowledgement. WebKit uses
  consecutive animation callbacks and a visible DOM range. GPUI checks
  visible paint and the next callback. Compare valid observations for the
  same round and Turn. Preserve rejected observations and their reasons.
  Neither observer verifies physical display timing. Actual presentation
  cadence and missed frames remain unmeasured.

## Native Time Profiler

Add `--profile` to the foreground command to record only the staged GPUI
process. The first minute includes the animated new Session and streaming
replies. Align the trace start time with the Unix milliseconds in
`profile.json`. Use idle to first toggle and stream to stop, excluding
startup and warm-up. This route produces no resource score.

## Stream callback diagnostic

Use `--frame-diagnostic` on the foreground stream route to sample three
seconds of callbacks after the typed key. To run the normal pairs first
and reuse their generated seed, use `--with-frame-diagnostic` instead.
Every launch still has a fresh host, database and home. The two runs write
separate evidence directories and summaries. The diagnostic must have zero
matched resource pairs. Its exit code checks that every client has valid
`cadence` and `launchEvidence`, matching conditions and just the expected
diagnostic exclusion. See each client's JSON for rejected intervals.

Both clients finish the first partial observation before typing. Inputs
that overlap the preceding observation invalidate callback timing. The
first round warms the process. The next two report p95 and maximum callback
gaps separately, including any gap that crosses the three-second boundary.
GPUI observes a clipped paint followed by a frame callback. WebKit observes
a visible DOM range and the following animation callback. The sampler itself
requests callbacks. Do not use its CPU, energy or memory as a baseline.
Neither callback stream proves display cadence or missed frames.

## Redraw budget

`redraw-budget` counts redraws instead of timing them, so its result does not
depend on the machine. It bounds the redraws of the root view, the transcript
and the Session list while only the scene moves, during a 64-fragment reply,
while the caret blinks and at rest. A scene frame does not redraw the root view.
The case also fails when the scene draws fewer than seven frames a second. Lower
a limit when a change removes redraws. Never meet one with less visible motion.

```sh
node tests/native-rust/flow.mjs --bin target/release --case redraw-budget
```

## Recovery on the reference host

Run one case at a time in a foreground Mac or Windows desktop. Use only
the pinned beta measurement stage with its acceptance driver. The reference
runner checks the staged executables, creates a private browser profile and
records `build.json` and `recovery.json` under the printed directory.

```sh
node tests/native-rust/reference.mjs "$BETA_STAGE" --recovery reconnect
node tests/native-rust/reference.mjs "$BETA_STAGE" --recovery retry
node tests/native-rust/reference.mjs "$BETA_STAGE" --recovery retry-stored
node tests/native-rust/reference.mjs "$BETA_STAGE" --recovery quota-send
```

- `reconnect` pauses the renderer receiver during a scripted burst.
  Hold back the tail until a fresh subscription recovers the exact partial
  reply. Verify live delivery of the remaining text, then completion.
  Require one send and the same reply and draft after Quit and relaunch.
- The storage probes verify a fresh marker and the initial text in a private
  browser database or log before adding bounded temporary chunks up to
  the origin quota. Missing evidence or a quota above the cap prevents
  the comparison. Pending state covers all local composer keys at the
  observed instant. It cannot rule out entries between observations.
- `retry` frees space, appends a character and quits immediately through the
  app's Quit command. `retry-stored` also waits for the retried text in the
  private backing file. Only a cold reopen proves the result in either case.
- `quota-send` also presses Enter during the failure. Require refusal, no
  Turn and no provider send. The reference can fail this comparison. Check
  the recorded provider journal and cleanup even on a nonzero exit.

The native `draft-write-retry` journey holds an actual writer lock on the
private composer database. These are distinct failures. Compare the edit,
admission, dispatch count and reopened draft separately.

In `quit-composing`, the private draft has a saved prefix and a writer
lock when the input method marks its next character. Quit must leave
composition active. Release the lock, commit by moving focus, then check
the complete draft after relaunch.

Run `fork-lost-send` and `fork-unbound` with a visible window.
Both drop the accepted receipt for A on a fork whose provider refuses
to bind. They type A again during the corrected Send B. The first lets
B bind and the second refuses B too. **Check delivery** must retire
the earlier identity without consuming the retyped draft. Check both
the durable draft and the provider trace. A fork RPC can be retried
without the optional agent server, but only the bound B may start work.

In the visible `side-recovery` window, edit a stopped question with
both literal Markdown and a quote from the main answer. The driver uses
the Side quote action on a real passage, bypassing drag selection.
It fails only the edited follow-up, then loses the accepted **Try again**
receipt. **Check send** must preserve an independent Side draft and focus
without another provider start. Compare both threads and all interrupt
targets in the trace. The main answer keeps streaming until the final Stop.

Use `side-stop-locked` to hold the store unreadable while opening a Side
chat. Stop only the Side chat, release the lock and use Retry to load the
editor. The next edit must reach its draft and the active main Session
must remain independently interruptible.

Use `restore-stopped` with a visible window. It drops files, removes the
sources and stops the Turn. Typing during the first restore cancels it.
A second click must recover the original text and two independent copies
whose bytes match the saved files. Only one Turn and one interrupt should
reach the peer. `recall-message` covers Up after completion, including
leaving the editor during a copy.

Use `recall-long` to insert a 2 MiB + 5 byte message through the focused
input handler. A single native edit models text input without simulating
millions of key events. Ordinary large clipboard pastes follow a different
attachment path. The peer must receive every byte exactly once. Up restores
the whole body, then an appended character and the original must survive
relaunch and reopening the Session from Activity. The client retry test
uses an in-process peer for an original beyond 16 MiB. This does not
increase any provider transport limit.

## Keyboard checks

Use a visible Mac or Windows window. Each case discards the result of
one committed Send. The shortcut cases then append text and press
Cmd+Enter or Ctrl+Enter through the focused editor.

- `lost-send-context` corrects the last word after a lost reply and adds a
  new file. Check the original delivery. Reopen the Session and verify
  that the correction and its file survived with no new Turn.
- `lost-send-modifier` holds the provider start. With no alternate action
  available, both keys must check the original receipt. Require an empty
  queue, no extra Turn and the appended words still in the draft.
- `lost-send-steer` lets the provider accept steering. The same shortcut
  must issue one distinct Steer with the full text. Retype the original
  message and click Check delivery. The older receipt must retire without
  consuming the new text or starting another Turn.

Compare `delivery_events`, the scripted peer trace and the saved draft.
The five captures distinguish sending, uncertain delivery, a pending check
or alternate action, and the settled result.

On macOS, `node tests/native-rust/flow.mjs --bin target/release --case session-menu-keys --background`
exercises the focus order and keyboard activation without taking the
foreground. The driver paints a hidden window and starts the scripted peer
after its first offscreen frame. It checks visibility and activation at
every recorded step. Use a visible run for launch, presentation, timing
and interactions that require visibility, including live questions. The runner
refuses `--background` for a journey that needs focus. On macOS it takes the
foreground for such a journey once, before the first input, and names real
keyboard or pointer use when the run then fails.

On Windows, append `--secondary passive` to a single-window `flow.mjs`
run to open on a non-primary display without requesting foreground focus.
The driver refuses to start without a second display and checks the monitor
during the run. The runner refuses it for a journey that needs focus. Use
`--secondary focused` for one when the desktop is free.

Run `sidebar-peek` in a visible, active test window. The driver collapses
the sidebar, opens Usage and Keep computer awake at different widths, and
dismisses the temporary list without arming Stop. It drags a Session from
that list to the tab strip over a different active tab. The list must
withdraw before release. The original tab, draft and single provider Turn
must survive the drop. The test waits for the reveal to reach its target
before using the card. Escape cancels a pending hover and closes the list,
while an open Session preview consumes Escape ahead of the list.

Run `session-preview` in a visible, active window too. Hold a draft on
one Session, then hover two different Projects rows and Tab to the other
Session in Activity. The driver checks the prompt and final reply of the
painted card, the selected Session and Turn, the draft and the three
scripted starts used to populate both histories. The hover itself must
never send a message. Use `journey-input.mjs` to move this case between
hosts and validate its collected evidence.

## Local questions and delegated work

Run these cases with the isolated native driver. For `question-multi` add
`-p bytebite-code-provider-test-support --bin bytebite-code-scripted-claude`
to the same Cargo build as the native driver, launcher and scripted Codex
peer. The runner stages both peers beside the host. This case registers
only the staged Claude test peer with a private home and verifies its
returned answer array. Keep the question window focused.

```sh
node tests/native-rust/flow.mjs --bin target/release --case question-multi
node tests/native-rust/flow.mjs --bin target/release --case delegate-approvals
node tests/native-rust/flow.mjs --bin target/release --case delegate-wait
node tests/native-rust/flow.mjs --bin target/release --case delegate-parked
```

The approval case selects Auto in the disposable profile. A parent in Ask
mode delegates read-only tasks, which reject escalation before any approval
card appears. Check the lower card first and verify the independent choices
against the two scripted threads. The archive case keeps an old confirmation
open through a follow-up to the same child. Only a fresh confirmation may
stop the current pair. The parked case follows that replacement while the
parent panel is away.

## Connected browser with the native host

This separate functional check opens a GPUI window on the Mac. Build the
Remote browser with its matching WebAssembly toolchain and set `CHROME_BIN`
to the absolute path of a Chromium executable. Use the same source revision
for the gateway, browser bundle, driver and scripted peer.

```sh
node scripts/remote-build.mjs --web-only
cargo build --locked --release -p bytebite-code-directory
cargo build --locked --release -p bytebite-code-native --features bytebite-code-native/driver \
  --bin bytebite-code-native -p bytebite-code-runtime --bin bytebite-code-launcher \
  -p bytebite-code-codex --bin bytebite-code-scripted-codex
node tests/native-rust/flow.mjs --bin target/release --case remote
```

The driver uses a fresh store, process-local test keys, private pipes and
a loopback directory. The browser exercises phone-sized input, a read-only
device, reconnect, files, a terminal, a second account and revocation.
The check compares browser turn IDs to host history and counts scripted
provider starts. The gateway store and credential exchange are temporary.
Keep the private run directory printed by the driver local. The host uses
the controller shared with Settings. This run does not exercise its buttons,
OS credential persistence, push delivery or a second native desktop.
