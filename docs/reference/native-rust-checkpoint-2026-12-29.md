# Native Rust desktop evidence, 29 December 2026

[GEN-410](https://linear.app/gencberke/issue/GEN-410) · [Plan](../plans/native-rust-desktop.md) · [Previous checkpoint](native-rust-checkpoint-2026-12-28.md)

The owner resumed the private candidate after `a799e60f`. The priority is
the local functionality of 0.4.1-beta.1 with less resource use and better
recovery. The 24-hour endurance run is separate. The installed beta stays
in use. No live provider, live profile, migration or distribution is involved.

## Work and user control

- **Quit.** An in-progress attachment could disappear on exit. Protect the
  intake until its durable draft is ready. A failed save keeps the window
  and the draft available. Hiding the window leaves the process alive.
  The AppKit request goes through the same decision, including its deferred
  reply. See `d0817fdf`, `50b51172`, `10fa6177` and the native Quit probe
  corrected in `0cf7b049`.
- **Reconnect and history.** The first edit after reconnect survives.
  The page 33 regression reproduced a loading placeholder in place of
  readable output. `7edbdda5` keeps the previous partial page across
  appends and failed reads. Retry checks the current content identity.
  `36688b89` also covers a failed read after the turn settles.
- **Keyboard.** The session menu, panel and Extensions use one activation
  per deliberate keypress. Before `120a07ea`, Shift+Space closed Changes
  or opened an unwanted draft. Check the before and after event streams
  in `buttons-red-*` and `button-green-*`. The original unsent draft
  survives switching back.
- **Settings and navigation.** Shared quota groups, release history,
  accessibility preferences and checked provider versions are visible.
  The Resources menu now describes the desktop PID and separate preview
  processes. See `resources76a/evidence/006.png`.
- **Remote.** On `7417e43e` a private loopback browser and native Mac host
  exercised two conversations, three scripted starts, a 196,613-byte
  transfer, terminal reconnection and revocation. The keyring was isolated.
  The account UI, real device, persisted credentials, second desktop and
  push remain unverified. See `remote-78e26e9e/connected-b`.

Local evidence names above are relative to `artifacts/gen-410/resume76/`.

## Setup and account selection

- On `b0dd7df6`, removing the built-in agent left a confirmation visible
  after Back and Get started. A successful Finish left the editor unfocused.
  A rejected SQLite write to `firstRun.completed` still left setup. See
  `native-first-red`, `setup-focus-old` and `setup-finish-old`.
  `5aea291d` clears obsolete confirmations, waits for a successful save
  and returns focus to the editor. A failed save keeps Finish available.
  The five targets ran 18 journeys and eight relaunches, including real
  write failures on Mac, Windows and Ubuntu. See `r76-5aea291d/matrix.json`.
  `6a7f5513` adjusts only a click for a Linux line wrap.
- On a fresh draft with a signed-out primary, `239b3340` chooses an
  available account. A saved draft, an edit or an explicit selection
  blocks the automatic change. Sending during a pending selection leaves
  the text intact and requires another deliberate send. Compare
  `initial-provider-red` and `initial-edit-red` with
  `account-b-initial-provider` and `account-b-initial-provider-edit`.
  `account-b-retained` reopened the saved draft with the original account
  and no work requests. A failed selection leaves a manual choice.
- `8677ebe3` detects terminal sign-in when the window regains focus.
  Passive checks are at least ten seconds apart and skip busy accounts,
  pending installation and rejected credentials. The Mac check
  `focus-burst-a` hid and showed the window four times. A 37-byte draft
  remained in the editor and on disk without starting a thread or turn.

## Paired resource measurements

The Mac ran two pairs in alternating order, on AC, dark appearance, 2×
scale and motion enabled. The verified release source was `8e353f04`.
The native revision was `e3b01f63`. Each used a fresh store with 200
sessions and 20,000 items, a scripted 64-fragment stream and a Stop.
Both builds had measurement or acceptance instrumentation. See
`artifacts/native-rust/2026-12-28T22-18-01.199Z` for per-process samples.
Deltas use unrounded values. CPU deltas are percentage points.

| Metric | Beta 1 | Rust 1 | Δ 1 | Beta 2 | Rust 2 | Δ 2 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| App peak, MiB | 450.72 | 103.11 | −347.61 | 456.47 | 102.47 | −354.00 |
| App after 30 s, MiB | 221.55 | 95.06 | −126.49 | 204.28 | 96.69 | −107.60 |
| App after 60 s, MiB | 221.50 | 95.05 | −126.46 | 204.24 | 94.36 | −109.88 |
| Animated new session, CPU % | 5.28 | 9.03 | +3.74 | 5.60 | 10.09 | +4.48 |
| Sidebar toggles, CPU % | 22.90 | 8.89 | −14.01 | 19.66 | 9.09 | −10.57 |
| Streaming, CPU % | 27.10 | 17.94 | −9.16 | 30.34 | 16.19 | −14.16 |
| Recovery, CPU % | 0.16 | 0.16 | 0.00 | 0.23 | 0.16 | −0.07 |
| Peer peak, MiB | 1.55 | 1.63 | +0.08 | 1.58 | 1.59 | +0.02 |
| Peer streaming, CPU % | 1.55 | 1.84 | +0.29 | 1.59 | 1.65 | +0.06 |
| First partial observed, ms | 200 | 386 | +186 | 222 | 344 | +122 |
| Interrupted observed, ms | 32 | 97 | +65 | 28 | 97 | +69 |

These runs support continued work. The moving scene still costs more CPU.
A first-tab caret timer previously kept repainting after Stop. The focused
editor regression dropped from nine repaints in five seconds to zero and
accepted the next edit. The separate scene comparison checked 32,692,725
cells for equal output, recorded in `scene-bench/run-2.log`.

After `239b3340`, the tile bounds in `6de05f0f` avoided sampling shapes
outside their outline. All 136,596,250 cells matched across 6,875 frames
in five scenes (`scene-bench/production.log`). In two alternating Mac
pairs on the same scripted workload, the first moving window used 9.313%
and 9.710% CPU before, 8.304% and 8.909% after. CPU time per observed frame
fell from 13.416 to 12.362 ms and from 13.854 to 13.505 ms. Frame counts
differed (63 to 61 and 64 to 60). See `tile-pairs.log`. These estimates
include host work and do not establish parity with the beta.

Driver observations include target lookup and polling. In a separate native
diagnostic (`stop-observed76`) the driver logged the click at 16 ms, the
peer's interrupt and terminal markers arrived at 30 ms and the driver
reported interruption at 69 ms. This single trace does not establish input
latency or equivalent timing across drivers. The scripted runs measure
dispatches and local process usage. Live model charges remain unknown.

## Platform checks

At `b0dd7df6` the release driver used a private home, separate store and
scripted peer. `r76-b0dd7df6/source.json` records 1,028 input hashes. Its
SHA-256 is `b3e22bf8cfbf9317139720cf9425569f1aae8444927d09a7452f27bc3b97de3d`.
The Linux runs used one x86-64 build from Ubuntu. See `matrix-audit.log`
and the per-target checked folders in the same directory.

| Environment | Common journeys | Embedded HTML |
| --- | ---: | --- |
| macOS arm64, foreground | 21 | 24 app steps and 8 probe steps |
| Windows 11 x64, interactive session 1 | 21 | 24 app steps and 8 probe steps |
| Ubuntu 24.04 x64, Docker and Xvfb | 21 | Nested sandbox could not start. File remained available. |
| Debian 13 x64, OrbStack and Xvfb | 21 | Nested sandbox could not start. File remained available. |
| Arch x64 userland, isolated Xvfb on the Debian laptop | 21 | 24 app steps and 3 sandbox tests |
| Debian 13 x64, separate QEMU guest without a network device | Card only | 31 app steps and 3 sandbox tests |

Each common set covered 965 steps and 113 captures. Its wire log contained
22 scripted starts, 5 interrupts, 1 thread resume and no steering or extra
item injection. Model and effort were `scripted-model` and `low` on all
starts. The idle editor recorded zero additional paints in its five-second
window. The driver found no page host or child in the ordinary journeys.

The Mac and Windows probes received no TCP connections or UDP datagrams.
The two restricted Linux environments failed the positive isolation test.
Each passed 14 separate steps that checked the failure, file access and
cleanup without a page host or child. No sandbox setting was weakened.
In the Debian guest the counter remained at 1 after expansion and return.
It was 0 on a new page after leaving the conversation, with no overlapping
child. See `guest-card/evidence` images 010, 013, 017 and 027.

The Mac sampler collected 500 complete samples. One query failed at exit
during queue removal. WebKit appeared only in live-card samples. Follow-up
samples at 0, 3 and 13 seconds found no surviving tracked helpers.
On the laptop a transient guard checked AC, two fans, CPU and battery
during the Arch run. Peak observed temperatures were 63 °C and 30.9 °C
respectively. The guard was stopped after collection.

### Account and draft checks at `8677ebe3`

The same 1,029 source inputs reached Mac, interactive Windows 11 and
Ubuntu. Debian and Arch used the verified Ubuntu executables. See
`r76-8677ebe3/source.json`, SHA-256
`9449bf4165cb9ca7ff015708a0fb87a8389778cca696c7fa3e08fcc3bb7bf0c5`.
Mac ran in the background. Each target passed seven journeys (355 steps,
60 captures, five scripted starts) and a two-step setup relaunch. Both
two-account journeys had zero thread starts, resumes, injections, turns
or steering before the explicit send. Each then sent one turn using the
second account. The other journeys covered branch drafts, offline
selection, recovery, setup and the screen tour. The AppKit focus check
above remains Mac-only. See `verify.py` and `matrix.json` in that folder.
The laptop was on AC with both fans active. The periodic guard recorded
61 °C CPU and 30.7 °C battery peaks. A separate collection reading reached
63 °C CPU. The guard stopped and the temporary Windows task was removed.

The Mac tour also exposed two local interaction gaps. Pressing Down and
Enter from Rename opened Rename instead of Pin (`tab-pin-red-a`). The
Archived popover could restore a session but clicking its title did not
open its history (`tray-open-red-a`). Settings already offered Open.

The Mac comparison of the 11 top-level Settings pages against the pinned
beta shows similar layouts in Sidebar, Sessions, Transcript and Usage.
The archive count is absent from the native sidebar. Appearance and Scene
show different motion frames. General reports disabled app updates,
Providers disables Add and update checks, and Notifications has no host
in this build. The Remote capture shows a pending device check. These
states still need equivalent evidence. No owner acceptance is implied.

## What the comparison establishes

The paired memory and streaming gains justify continuing the private
port. Keeping two user interfaces in sync still costs development and
verification time. Current evidence does not justify replacing the beta.

- `coverage.csv` maps captures to 250 of 1,690 platform and state rows,
  50 per target. Some show only part of the state. Of 31 Mac pairs,
  Updates lacked provider rows and Resources lacked a beta sample.
  The other 29 still need review. In `compare.csv` a median 1.631% of
  pixels differed by more than 24 in at least one 8-bit RGB channel.
  Resources differed most (5.580%). Motion, live values and incomplete
  states affect this measure. It cannot establish design acceptance.
  The setup failures from this revision are covered by the later
  [setup checks](#setup-and-account-selection).
- Physical clipboard, IME, OS close paths across targets, Wayland,
  full desktop Linux sessions, sustained interaction and broad visual
  comparison remain open. Recall still limits text to 2 MiB and Retry to
  16 MiB. Upgrades, profile transfer, rollback and release remain unproven.
