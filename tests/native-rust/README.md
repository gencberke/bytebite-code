# Paired macOS measurement

Run from the candidate checkout on one unlocked Mac. Use a quiet foreground
desktop with stable power, a display large enough for a 1280 × 850 client area,
Xcode command line tools and the repository's native test dependencies. Keep
the measured window in front through both runs. Follow the repository's
approval and serialized build rules. Each pair opens two real windows in
sequence and takes about three minutes. No installed account is needed.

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
CARGO_TARGET_DIR=target/native-measure cargo build --release \
  -p bytebite-code-native --features driver --bin bytebite-code-native
node --input-type=module -e "import {sourceIdentity} from './scripts/source-identity.mjs'; console.log(sourceIdentity())"
shasum -a 256 target/native-measure/release/bytebite-code-native
```

Set BETA_STAGE, BETA_COMMIT (full source SHA) and BETA_CHECKOUT to the
verified values. Only use trusted local artifacts from the builds above.

```sh
node tests/native-rust/measurement.mjs \
  --stage "$BETA_STAGE" --beta-commit "$BETA_COMMIT" \
  --generator "$BETA_CHECKOUT/target/measure/release/bytebite-code-measure-store" \
  --candidate "$PWD/target/native-measure/release/bytebite-code-native" --pairs 2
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

The first pair runs Tauri then GPUI. Subsequent pairs alternate order.
One pair is exploratory. Use repeated balanced pairs to estimate spread.
Each launch starts a fresh process. OS and filesystem caches remain warm
when the OS chooses. The seed contains 200 Sessions with 10 Turns of 10 Items
each. The test leaves the initial sidebar grouping intact, observes idle,
hides and shows the sidebar six times, submits one new Session and waits for
a working response with 64 timed fragments following the first partial text.
It clicks Stop before provider completion. The peer journal must show one
send and an interrupt for the same Turn, followed by an interrupted terminal.
Recovery runs for another 60 seconds. Keep the display awake and unobstructed.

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
  sample within 750 ms of the observed interruption plus the interval.
- CPU is the change in cumulative user and system time divided by elapsed
  time. One fully occupied core is 100%. Changes of process identity omit
  that group's CPU metric for that phase. Check missing metrics before
  interpreting a comparison. Sampling can miss short-lived helpers.
- Focus loss, occlusion at checkpoints, unstable power, serious thermal
  pressure, incomplete counters, unexpected GPUI WebKit processes, unavailable
  Tauri helper attribution and mismatched viewport, scale, theme or motion
  exclude affected comparisons. Check raw observations for startup gaps.
- Launch to usable is an upper bound. Tauri waits for WebDriver, the page,
  sidebar and composer. GPUI observes the model and focused editor after a
  frame. Tauri uses WebDriver clicks and keys. GPUI uses local action dispatch,
  keystrokes and a click on the measured Stop control. Stop to observed
  interruption includes driver and state observation latency. These raw times
  are diagnostic and excluded from paired resource scores. No frame latency,
  hidden idle, large history, multi-pane, page lifecycle or visual parity
  claim follows from this workload.

## Keyboard checks

On macOS, `node tests/native-rust/flow.mjs --bin target/release --case session-menu-keys --background`
exercises the focus order and keyboard activation without taking the
foreground. The driver paints a hidden window and starts the scripted peer
after its first offscreen frame. It checks visibility and activation at
every recorded step. Use a visible run for launch, presentation, timing
and interactions that require visibility, including live questions.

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
