# Native desktop comparison before the client split

This is the starting point for [GEN-410](../plans/native-rust-desktop.md).
The [gap list](native-rust-gaps.csv) has 380 behavior checks across 115
families and 20 areas. Each check belongs to one workflow. Keep its ID
when recording later evidence, including where several checks share a screen.

| Workflow | Present in source | Partial | Missing | Total |
| --- | ---: | ---: | ---: | ---: |
| 1 · Draft and delivery | 49 | 4 | 0 | 53 |
| 2 · Conversation and branches | 42 | 1 | 2 | 45 |
| 3 · Shell and navigation | 69 | 3 | 3 | 75 |
| 4 · Decisions and delegation | 18 | 2 | 0 | 20 |
| 5 · Files, terminal and media | 50 | 0 | 0 | 50 |
| 6 · Setup and preferences | 77 | 0 | 0 | 77 |
| 7 · Remote, notifications and updates | 56 | 2 | 2 | 60 |
| **Total** | **361** | **12** | **7** | **380** |

Read `beta` relative to `apps/desktop/src` at `8e353f04` and `candidate`
relative to `apps/native/src` at [the integrated input](native-rust-integration.md)
`7a65a2eb`. Paths starting with `apps/` or `crates/` use the repository root.
A vertical bar separates locations. Present means a corresponding code path
was identified without a known gap. Partial means a known difference remains.
Missing means the behavior itself could not be located in the candidate.
For both, `remaining` names the work. `driverStart` is a way into a state.
Only the narrow observation in `runtime` ran on the named host. Other hosts,
visual matching and owner acceptance remain open for every row. Keep the
[earlier capture coverage](native-rust-checkpoint-2026-12-29.md) separate.

## Inputs and limits

The beta.1 tag resolves to `8e353f04af16718bc9c9d6a9f10e8f950ee8b891`.
The published package hashes, updater signatures and embedded version passed
the beta verification procedure. A read-only check of the installed Mac
version and arm64 host hash matched the archive. No installer ran and no
live profile was accessed. Installed versions on other hosts remain open.

| Package | SHA-256 |
| --- | --- |
| macOS arm64 app archive | `f23468ae586f210ce564c1e6b8a5ad7d187232cda40685f84cdeda499bc4d615` |
| Windows x64 setup | `93414242819e433f53d535af4c6d3e7ce81d0d5010a2e591f78a523d7b5dd52c` |
| Debian x64 | `83be42ad2d3c4daf530a091bd88f261a11276ad8247de38c8a238e979667d86f` |
| Arch x64 | `9efbc49efb74289cef9ec53a6edbc23254c58818d53c4180bb4f9249755291a0` |

The [measurement procedure](../../tests/native-rust/README.md) uses release
builds with the beta acceptance and measure features and the native driver.
All runs use private homes, scripted peers and disposable copies of the same
generated store on a MacBook Air M2, 16 GiB, macOS 27.2.1, on AC power.
No live providers participate. The baseline seed is 3, with 200 Sessions,
10 Turns per Session, 10 items per Turn and 2,048 bytes of item text.
Use the 2,000-item single-Session seed for history.

## Reading the results

The [paired observations](native-rust-pairs.csv) retain the separate values
and differences. The table gives medians with the range across matched runs.
Subtract beta from native within a pair before summarizing differences.
The whole app includes helpers. Providers have their own rows. CPU uses one
core as 100%. Active memory is the median of active samples per run.
Setup, idle and recovery waits stay outside it. The first stream warms
the process. Check both subsequent rounds separately for growth.

The input probe starts in each app. It identifies the relevant visible
content, then waits for a render callback. The DOM and clipped GPUI paint
offer different witnesses. They cannot measure physical presentation.
Launch is an upper bound from process creation to the first usable driver
observation. Keep the older polling numbers out of these comparisons.
Wakeups and available task energy cover the sampled processes only.
On this Mac a positive-control Metal workload still returned zero task GPU
time. Treat it as unavailable. No display trace established missed frames.

Each scored route ran twice in opposite order. That gives one pair per
order and no within-order replication. The amended baseline had zero
rejections in two launches per client. Compare only within each route,
then repeat on a single final candidate. The two-pane and preview routes
predate the per-sample display-sleep and console checks in `f9f72f43`.
They have foreground checks and power measurements. Use the stronger check
for follow-up comparisons. The test drivers changed between routes. There
were no intervening changes to product behavior.

| Route | Runner | Native release driver |
| --- | --- | --- |
| Sidebar and stream | `9e0dd612` | `dddfde2a` |
| Two panes | `c4d859a4` | `c2114501` |
| History | `dddfde2a` | `dddfde2a` |
| Preview and hide | `9cbe1895` | `c2114501` |
| Callback diagnostics | `9e0dd612` | `dddfde2a` |

| Executable | SHA-256 |
| --- | --- |
| Beta host | `35156e19d73d532bddfb09ba13538defe33b42a1ad3dcbff976109f2a045a8d5` |
| Launcher | `3b316e83b1c937d8ac9bf95069fd93cab9d8c510eac051b7a7a0cd1a36a4f66f` |
| Scripted Codex | `e338c6d8430281ae3db9dc6d64bd0b59638ea17149a92e088316f7ee813615e7` |
| Store generator | `cbda6fc0847ef44f553e72b041c3e2ba81cff7c00b13a807b461e39dc5e27b4e` |
| Native `c2114501` | `9aefe1b16db3335ed6a07385f36e76b748854204b02f009871ed7cc14b4469ec` |
| Native `dddfde2a` | `68526535c880a6e56f9cf7d4e3b1c0fbfe4092f53cae84a4716abc7e793469fa` |

### Sidebar, typing, stream and Stop

| Measure | Beta.1 | Native | Paired difference |
| --- | ---: | ---: | ---: |
| Active MiB | 469.16 (454.39 to 483.93) | 103.68 (103.66 to 103.70) | −365.48 (−380.28 to −350.68) |
| Peak MiB | 567.54 (562.77 to 572.32) | 103.92 (103.70 to 104.13) | −463.63 (−468.61 to −458.64) |
| Idle MiB | 214.07 (212.70 to 215.43) | 82.64 (82.63 to 82.65) | −131.43 (−132.79 to −130.07) |
| MiB after 30 s | 321.50 (321.11 to 321.89) | 94.45 (93.33 to 95.56) | −227.06 (−227.78 to −226.33) |
| MiB after 60 s | 320.86 (320.61 to 321.10) | 94.42 (93.33 to 95.52) | −226.43 (−227.77 to −225.10) |
| Idle CPU % | 4.25 (4.16 to 4.35) | 5.84 (5.83 to 5.85) | 1.59 (1.50 to 1.68) |
| Streaming CPU % | 20.34 (19.44 to 21.23) | 10.26 (9.75 to 10.76) | −10.08 (−11.48 to −8.68) |
| Sidebar CPU % | 16.56 (16.46 to 16.65) | 9.25 (9.21 to 9.29) | −7.30 (−7.44 to −7.17) |
| Stream idle wakeups/s | 22.23 (21.19 to 23.27) | 9.35 (8.93 to 9.76) | −12.88 (−13.51 to −12.26) |
| Stream interrupt wakeups/s | 319.14 (318.26 to 320.01) | 180.34 (177.26 to 183.43) | −138.79 (−142.76 to −134.83) |
| Stream energy J | 0.78 (0.75 to 0.81) | 0.31 (0.29 to 0.34) | −0.47 (−0.48 to −0.46) |
| First measured round MiB | 455.42 (440.36 to 470.47) | 103.60 (103.59 to 103.61) | −351.82 (−366.88 to −336.75) |
| Second measured round MiB | 510.86 (504.14 to 517.57) | 103.88 (103.70 to 104.06) | −406.97 (−413.86 to −400.08) |
| Provider active MiB | 1.61 (1.59 to 1.63) | 1.59 (1.56 to 1.61) | −0.02 (−0.06 to 0.02) |
| Send ms | 117.50 (112.50 to 122.50) | 97.91 (97.35 to 98.47) | −19.59 (−25.15 to −14.03) |
| Key ms | 28.25 (26.50 to 30.00) | 33.09 (32.90 to 33.28) | 4.84 (3.28 to 6.40) |
| Stop ms | 36.25 (35.00 to 37.50) | 32.36 (31.53 to 33.19) | −3.89 (−4.31 to −3.47) |
| Launch bound ms | 2408.00 (2108.00 to 2708.00) | 856.00 (276.00 to 1436.00) | −1552.00 (−1832.00 to −1272.00) |

In the same conversation screen, second-round native medians rose by
0.07 and 0.44 MiB. The five-second recovery samples rose by 0.05 and
0.45 MiB (beta.1 rose by 43.09 and 41.44 MiB). Native recovery varied by
0.03 MiB between first rounds and 0.44 MiB between second rounds. Keep
the larger change open for a longer repeated route in step 6. Two rounds
cannot distinguish sustained retention from a higher working set.

### Two active panes

| Measure | Beta.1 | Native | Paired difference |
| --- | ---: | ---: | ---: |
| Active MiB | 287.92 (281.56 to 294.28) | 103.12 (102.09 to 104.14) | −184.80 (−192.18 to −177.42) |
| Peak MiB | 478.54 (473.41 to 483.68) | 104.42 (103.25 to 105.58) | −374.13 (−378.10 to −370.16) |
| Idle MiB | 211.97 (211.47 to 212.46) | 82.54 (82.52 to 82.56) | −129.43 (−129.94 to −128.91) |
| MiB after 30 s | 265.13 (258.35 to 271.91) | 96.06 (95.08 to 97.05) | −169.07 (−174.86 to −163.27) |
| MiB after 60 s | 265.09 (258.29 to 271.89) | 96.07 (95.08 to 97.06) | −169.02 (−174.83 to −163.21) |
| Idle CPU % | 5.19 (5.14 to 5.24) | 6.72 (6.33 to 7.10) | 1.53 (1.09 to 1.96) |
| Two streams CPU % | 25.21 (22.36 to 28.06) | 9.19 (8.42 to 9.96) | −16.02 (−18.10 to −13.94) |
| Provider active MiB | 1.57 (1.57 to 1.58) | 1.56 (1.55 to 1.58) | −0.01 (−0.02 to −0.00) |
| Launch bound ms | 2440.00 (2077.00 to 2803.00) | 734.50 (299.00 to 1170.00) | −1705.50 (−1778.00 to −1633.00) |

### History prepend and return

| Measure | Beta.1 | Native | Paired difference |
| --- | ---: | ---: | ---: |
| Active MiB | 287.95 (286.03 to 289.86) | 102.58 (102.57 to 102.59) | −185.37 (−187.28 to −183.46) |
| Peak MiB | 388.75 (387.83 to 389.66) | 102.71 (102.67 to 102.75) | −286.03 (−286.91 to −285.16) |
| Idle MiB | 188.85 (187.36 to 190.34) | 98.58 (98.56 to 98.60) | −90.28 (−91.78 to −88.77) |
| MiB after 30 s | 195.75 (195.64 to 195.86) | 94.81 (94.78 to 94.84) | −100.94 (−101.02 to −100.86) |
| MiB after 60 s | 195.75 (195.61 to 195.89) | 94.81 (94.77 to 94.84) | −100.95 (−101.05 to −100.85) |
| Idle CPU % | 0.47 (0.45 to 0.50) | 0.67 (0.57 to 0.76) | 0.19 (0.12 to 0.27) |
| Scroll up CPU % | 22.46 (22.23 to 22.69) | 16.72 (16.17 to 17.27) | −5.74 (−6.06 to −5.42) |
| Return CPU % | 20.19 (20.11 to 20.26) | 14.33 (13.76 to 14.91) | −5.85 (−6.35 to −5.36) |
| Provider active MiB | 0.00 (0.00 to 0.00) | 0.00 (0.00 to 0.00) | 0.00 (0.00 to 0.00) |
| Launch bound ms | 2719.50 (2078.00 to 3361.00) | 776.50 (275.00 to 1278.00) | −1943.00 (−2083.00 to −1803.00) |

### Separate callback diagnostics

The run at `2026-12-30T01-41-56.310Z` reuses the verified stream seed.
For each measured round, observe the three seconds after the keypress
including the first callback at or beyond the deadline. Each row keeps
the two independent p95 intervals, their difference and the maximum gaps.
These callbacks can drive additional frames. No resource score uses them.

| Pair | Round | Beta p95 ms | Native p95 ms | Difference ms | Beta max ms | Native max ms | Gaps over 50 ms, beta / native |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 1 | 19.00 | 16.69 | −2.31 | 23.00 | 16.71 | 0 / 0 |
| 1 | 2 | 19.00 | 16.69 | −2.31 | 24.00 | 16.71 | 0 / 0 |
| 2 | 1 | 19.00 | 16.71 | −2.29 | 26.00 | 17.90 | 0 / 0 |
| 2 | 2 | 19.00 | 16.69 | −2.31 | 23.00 | 16.72 | 0 / 0 |

Using the median of each run’s two p95 values, beta measured 19.00 (19.00 to 19.00) ms
and native 16.70 (16.69 to 16.70) ms. The paired difference was −2.30 (−2.31 to −2.30) ms.
The millisecond resolution of WebKit’s clock limits comparisons of small gaps.
A callback is only an opportunity to display a frame.

## Exclusions and follow-up

The original stream series on `c2114501` and `5cd2d0e7` included a pair
missing two short-lived helpers (one of two native launches, neither beta launch). Even in the other pairs, WebKit could
report a partial in the DOM before the following animation callback. In
the first dedicated callback run, the next key arrived up to 27 ms before
that callback. Preserve those records as diagnostics. The reported baseline
uses `efb0773e`'s gate and rejects overlapping observations on both sides.

The two-pane script uses a provider gate so both panes have received
32 fragments when the first Turn stops. The second finishes. In history,
both sides load older Turn IDs and return to the actual last Turn. These
are single-pass routes. The repeated stream covers short-term variation
only. The [resource work](../plans/resource-stability.md#memory-across-two-panes)
also measured retained file bodies, decoded images and file reads. Two
streaming conversations cannot establish those savings.

### Page preview

The preview series at `2026-12-30T01-04-48.021Z` exercised three cycles
per launch, including expansion, Escape, collapse and leaving the tab.
No app-owned WebKit helper appeared before the first native preview.
The same GPU helper survived all three cycles within each native launch.
The last positive samples were 59.889 s and 59.830 s after leaving.
Its sampled footprint fell from 21.44 to 10.42 MiB and 21.67 to 10.69 MiB
with 2.91 and 2.22 ms of CPU. Confirm destruction and OS caching separately
before closing the discrepancy. Neither pair qualifies for a resource score.

The following are individual 30 s hidden phases, each with 61 samples and
a confirmed foreground restoration. Helper lifetime still invalidates both
overall pairs. The two views receive different Escape messages. In the
sandboxed beta frame the WebKit IPC handler name was visible. No IPC call
was attempted. The page could not read parent content or browser storage.

| Pair and app | Median MiB | Peak MiB | CPU % | Idle wakeups/s | Interrupt wakeups/s | mJ |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1-gpui | 98.13 | 98.55 | 0.02 | 0.50 | 2.17 | 0.5 |
| 1-tauri | 334.00 | 334.57 | 0.16 | 2.03 | 23.40 | 4.9 |
| 2-gpui | 100.53 | 100.97 | 0.02 | 0.07 | 2.10 | 0.6 |
| 2-tauri | 333.19 | 333.75 | 0.16 | 2.10 | 23.44 | 4.8 |

## Reliability before the split

The [recovery commands](../../tests/native-rust/README.md#recovery-on-the-reference-host)
use the embedded test driver and Quit command. The reference records below
are under `artifacts/native-rust/reference/` on the measurement Mac. A
negative result describes a reference behavior to protect against.

| Probe | Result | Evidence directory on 30 December UTC |
| --- | --- | --- |
| Reconnect | The renderer lost 1,796 events. A new subscription restored the 64 KiB stream. One provider request, same Session, Turn and local note after Quit and reopen. | `2026-12-30T01-31-44.331Z` |
| Retry and quit immediately | Both trials showed the corrected stored text in the page, then recovered the earlier marker after relaunch. No sends. | `2026-12-30T01-32-20.833Z`, `2026-12-30T01-33-38.403Z` |
| Retry and observe backing file | The retried text appeared in private storage 470 ms after the edit observation and survived relaunch. No sends. A fixed delay cannot guarantee durability. | `2026-12-30T01-33-14.700Z` |
| Enter at quota | Beta started a Turn. The scripted peer received the complete plain local edit once while the origin was full. The probe only checked the New session pending key after Enter. | `2026-12-30T01-33-33.535Z` |

### Stronger recovery checks

A second probe verifies the initial text in the private backing file before
applying quota in chunks. It observes all local pending keys at each sample.
A transient entry can still escape observation. The following single trials
used the same staged reference. Host and scripted peer counts agreed in
each run and all four trials passed cleanup checks.

| Probe | Observation | Evidence directory on 30 December UTC |
| --- | --- | --- |
| Reconnect | After 796 dropped events the replacement subscription showed the first 33,536 bytes. The remainder of the 64 KiB reply arrived while working. One request, exact rendered paragraphs, same Turn and draft after relaunch. | `2026-12-30T02-01-01.590Z` |
| Quit immediately | The final corrected text was visible in page storage. Relaunch recovered the initial question, losing the suffix. No sends. | `2026-12-30T02-01-10.617Z` |
| Observe backing file | Retried bytes seen after 526 ms, correct text on relaunch, no sends. This is an observation time, not a durability guarantee. | `2026-12-30T02-01-17.364Z` |
| Enter at quota | One Turn started with the complete unsaved text. No local pending entry observed at the Enter or peer-received checkpoints. | `2026-12-30T02-01-24.637Z` |

These are separate functional probes. Browser quota and SQLite contention
are different faults. Do not combine the results into a paired success rate.

The native writer-lock journey on `c2114501` with runner `4cb13ab7`
refused Enter, retained the original row and the visible edit, retried on
the next change and reopened the corrected draft with zero sends. The
Enter step took 5.147 s, with 5.234 s from edit to refusal. With `908c6a80` a diagnostic driver recorded 33 ms for Enter and 149 ms
from edit to refusal, again with no provider send and the corrected text
after relaunch. The writer uses FULL synchronous mode. This isolates
contention and does not bound slow disk writes. The first [integration checks](native-rust-integration.md)
cover native recovery and Stop while disconnected. Receiver overflow,
offline subscription loss and a provider failure are different conditions.
The later [abrupt exit check](native-rust-workflows.md#abrupt-exit-and-independent-review)
terminates the private app during provider work and checks the same Turn after restart.

## Later changes on main

Between `8e353f04` and `1501f44d`, the runtime change to evaluate is
`7b729c6c`, merged by `bde14a7f`. The other changes affect documentation
and beta.2 versioning. Keep the beta.1 identity for comparison. Leave the
caller's allocator environment unchanged on Linux.

### Linux allocator sensitivity

The integrated driver at `7a65a2eb` ran on Debian x64 with glibc 2.41 in
private 1280 × 850 Xvfb windows. Each fresh profile sent one message,
streamed 448 bytes in 64 fragments and interrupted the same Turn once.
The settled window started 2.5 seconds after the interruption. Each cell
shows median / peak in MiB. Private memory covers the app. Tree PSS includes
the launcher and scripted provider. The display server and sampler are
outside the tree. B used `MALLOC_ARENA_MAX=2`. The last run used only
`GLIBC_TUNABLES=glibc.malloc.arena_max=5`.

| Caller setting | Active private | Active tree PSS | Settled private | Settled tree PSS |
| --- | ---: | ---: | ---: | ---: |
| A1 · unset | 206.96 / 207.02 | 219.40 / 219.46 | 207.70 / 207.70 | 220.20 / 220.20 |
| B1 · 2 | 205.63 / 205.66 | 218.17 / 218.19 | 206.14 / 206.14 | 218.68 / 218.68 |
| B2 · 2 | 205.11 / 205.14 | 217.59 / 217.62 | 205.59 / 205.59 | 218.07 / 218.07 |
| A2 · unset | 208.09 / 208.20 | 220.54 / 220.65 | 208.99 / 208.99 | 221.50 / 221.50 |
| 5 | 206.20 / 206.23 | 218.71 / 218.74 | 206.90 / 206.90 | 219.40 / 219.40 |
| Empty string | 207.65 / 207.75 | 220.14 / 220.25 | 208.43 / 208.45 | 220.93 / 220.95 |
| Tunable · 5 | 205.27 / 205.30 | 217.82 / 217.85 | 205.90 / 205.90 | 218.45 / 218.45 |

B reduced active private memory by 1.33 and 2.98 MiB in the two pairs.
The repeated A runs differed by 1.13 MiB and the B runs by 0.52 MiB.
Settled private memory fell by 1.56 and 3.40 MiB. The benefit on this
small workload does not justify changing the environment inherited by
user tools. Process samples verified all seven settings down to the actual
scripted provider, including absence and an explicit empty value. Revisit
an app-only limit if representative multi-core runs show a larger benefit.

Thermal pauses invalidated the initial run and a second batch. The complete
batch used one CPU at nice 15 or lower priority, with the whole disposable
test scope capped at half a CPU in 5 ms periods. All seven runs finished
without a pause. This isolates allocator sensitivity under that constraint.
It provides no interactive timing or live WebView comparison.

The measurement Mac retains the driver inputs, process samples, executable
hashes, events and provider markers under
`artifacts/gen-410/night-20261230/linux-study/paired50/`. The combined
`complete.json` SHA-256 is
`dfc1f671385684067c6c3e3a5d588f5b4c32b1a7ada04f08db4229a6ecc3cc05`.
The parent directory retains the pinned runner and the exact steps.
