# Local desktop comparison, step 5

The owner closed step 5 on 31 December 2026. GEN-410 remains open for
steps 6 and 7. Start with the [closing pass](#closing-pass-31-december).
The sections before it record earlier candidates. The owner requested a whole-window comparison on
30 December 2026. Judge proportions, widths, corners, spacing, clipping
and interaction, without requiring pixel identity. Keep the original PNGs
and distinguish a similar layout from a tested interaction.

## What to open

Open `artifacts/gen-410/step5/overview.html` for six full-window pairs
and `latest.html` in the same directory for all 30 local states.
The selector pairs the full windows. The checkbox substitutes the earlier
Rust build. Each title opens the original capture. `pairs2.json` gives the
routes, input steps, settings and files. `coverage.csv` tracks outstanding
states by target from the [inventory](native-rust-gaps.csv). A driver entry
is a starting point for testing a state, not an acceptance decision.

The installed Mac application reported 0.4.1-beta.1. The isolated Tauri
acceptance stage used the clean release tag at `8e353f04` and seven checked
binaries. Rust started at `9d435f1b` with the prior `b17b3294` driver.
The screen series used `04dbbd37`. The final candidate is `9f609deb`.
Mac and the focused rebuilds used diagnostic release drivers with
reduced optimization. Do not use its timings for release claims.

Each run used a separate temporary workspace, home and scripted Codex.
Run `node tests/native-rust/reference.mjs STAGE --overlays` followed by
`node tests/native-rust/flow.mjs --bin BIN --case screens` at the repo root. Both take focus.
The peer holds the same partial reply until Stop. Compare 30 local states,
excluding Remote access, in English, dark mode, 2×, default sizes, at
1280 × 850 and 960 × 700. The captures use WebDriver and the running GPUI
window. The opening pair in the overview also includes macOS window
captures at 2560 × 1700 with the scripted model loaded. Elapsed time, temporary paths, resource samples and animation
frames can vary.

The chat column, sidebar, narrow composer, inspector, settings cards and
Extensions grid have similar overall proportions. The candidate adjusts
sidebar tones, type rendering, welcome spacing, menu elevation and search
padding. Visible differences include focus outlines and focus return,
notification controls, the appearance sample and the private build's
disabled update explanation. The operating system delivered typing,
select all, deletion, Command-comma and Escape to the staged Mac PID on
Turkish Q. The accessibility tree exposed a text area and buttons. This
does not establish screen reader navigation or a physical IME session.

## Independent checks

- The beta `updateNotes` and Rust `update_notes` agreed on 45 of 47 inputs
  before the correction and 47 afterwards. A scratch change to the fence
  threshold caused 43 differences. See `notes/after`. The comparison used
  the Rust Anything recording format and a local byte comparison. Its CLI
  was unavailable. No new dependency or release gate was introduced.
- In `web.json` the Mac preview run on `4067c305` started without a Rust
  web helper. Across three cycles the views closed, but the attributed
  WebKit GPU process remained until about 60 seconds after the last close.
  Exclude this pair from scoring. The later menu and driver changes did
  not change preview ownership. This remains open on the final candidate.
- The isolated SQLite exercise in `journal/README.md` compares ten
  interruption histories. A Side chat launch can keep its question even
  when the draft is gone. The fork contains identifiers. A missing source
  and receipt after draft-removal evidence expires cannot distinguish an
  older restored history from deletion. Preserve ambiguous launches pending
  an explicit policy. This experiment models SQL and does not establish
  that the running app can identify a deletion.

## Platform results

The integrated driver at `04dbbd37` completed the 127-step screen route
on all five targets. Only macOS has matched beta captures for this pass.
See `runs.csv` for runs, failures, revisions and paths. The table counts
the first pass separately from the focused reruns.

| Target | First pass | Close retry at `9f609deb` | Preview evidence |
| --- | --- | --- | --- |
| macOS arm64 | 23/23 including screens | 94 steps | Retry passed. GPU lifetime still open. |
| Windows 11 x64, interactive desktop | 6/7 | 105 steps | Retry passed. Process lifetime still open. |
| Ubuntu 24.04 x64, Docker Xvfb | 8/10 | 105 steps | Live card failed. Source access and return passed. |
| Debian 13 x64, OrbStack Xvfb | 8/10 | 105 steps | Live card failed. Source access and return passed. |
| Arch x64 userland, isolated Xvfb on a Debian laptop | 9/10 | 105 steps | Live card passed. Process lifetime still open. |

A refused close left a stale message after a successful keyboard retry.
The original Mac journey missed this because it ended before the
attachment guard on other targets. The strengthened assertion failed at
step 45 on the old Mac build. The fix identifies a close refusal separately
and clears only that warning on committed close. It changes neither draft
persistence nor the guard. The two revisions differ only in close handling
and its journey assertion. Linux used the same four binaries across all
three environments for each pass. The final native SHA-256 starts with
`b4cb748c423b97e7`. The Windows one starts with `075e91f7d9fbfb69`.

On Ubuntu and Debian the previous fallback probe expected a cleared
failure on opening Settings. The current `live-card-retry` contract retains
the failure until explicit Retry. The 17-step probe in `retained.json`
checked that state, access to the source, and return without starting
another host or child. No isolation control was relaxed. Ubuntu also
passed typing, copy and paste via XTest in its own Xvfb display.

Offline recovery passed on all five targets. On Mac the Side chat retry
and unbound fork journeys ended with no launches or drafts in their
private journals. Neither journey reproduces deletion after a crash.
Ordinary driver samples had no page host or child. That is distinct from
an OS process trace. No qualifying resource, energy or latency comparison
is available from this pass. Real Wayland, physical IME and assistive
navigation, system notifications, signed update and relaunch, full
state coverage and owner acceptance remain open. Stop before step 6.

## Closing pass, 31 December

The owner asked to finish Windows, Debian and Arch, accepted the existing
Mac beta comparison for all targets and closed step 5. The list held 116
local journeys with the scripted peer. `panel-video` needs WebView2, so
Linux ran 115. Every journey passed on each target, counting reruns.

| Target            | Passed  | How it ran                                                                                    |
| ----------------- | ------- | --------------------------------------------------------------------------------------------- |
| Windows 11 x64    | 116/116 | Second display. 94 without focus, 22 with focus.                                              |
| Debian 13 x64     | 115/115 | 110 in OrbStack Xvfb. Five on a physical Debian laptop, including both live card journeys.    |
| Arch x64 userland | 115/115 | Xvfb in a Mac container and on the same laptop. Both live card journeys passed on the laptop. |

Linux used the binaries built at `673d56e0`. Windows used the driver at
`89a7d650`. `f4785bbd` then changed the diagram background and the driver's
second display size. On Windows it reran `panel-video`, added
`reply-formats` and `pane-layout`, and passed the illustration unit tests.
Linux did not rerun after it. macOS and Ubuntu were not part of this pass.
Their latest results are the earlier ones above.

First failures that passed on a rerun came from the test setup: parallel
load, an icon missing from the bundle, an unfocused Windows driver, and
container sandboxes that refuse the live card's isolation. The affected
journeys passed once the condition was removed. Evidence and per-run logs
are in `artifacts/gen-410/close5`.

### Accepted without a journey

36 of the 94 inventory rows that had no journey now name one in the
[inventory](native-rust-gaps.csv). A name means the journey touches that
state, not that it covers every clause. These 58 rows have no journey in
the assembled app. Some have unit tests for their logic. Watch for them
in the private trial and settle them before final acceptance in step 7.

| Area         | Rows | Inventory ids                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| ------------ | ---: | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| composer     |    8 | `composer-context`, `composer-refused`, `composer-reference`, `composer-no-results`, `composer-pause`, `composer-resume`, `composer-queue-held`, `composer-queue-steer`                                                                                                                                                                                                                                                                                                |
| conversation |   19 | `conversation-cancel`, `conversation-countdown`, `conversation-restart`, `conversation-armed`, `conversation-limit`, `conversation-obstacle`, `conversation-unknown`, `conversation-compaction`, `conversation-latest`, `conversation-older`, `conversation-older-loading`, `extra-history-prepend`, `conversation-inherited`, `extra-fork-boundary`, `conversation-plan`, `conversation-quote`, `conversation-navigator`, `conversation-expand`, `conversation-tasks` |
| shell        |    1 | `extra-identity`                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| sidebar      |   11 | `sidebar-pin`, `sidebar-remove`, `sidebar-rename`, `sidebar-children`, `sidebar-collapse`, `sidebar-more`, `extra-worktree-delete`, `sidebar-delete`, `sidebar-delete-failed`, `sidebar-held`, `sidebar-needs-input`                                                                                                                                                                                                                                                   |
| tabs         |    3 | `tabs-overflow`, `tabs-reorder`, `tabs-stack`                                                                                                                                                                                                                                                                                                                                                                                                                          |
| requests     |    2 | `requests-stale`, `requests-unconfirmed`                                                                                                                                                                                                                                                                                                                                                                                                                               |
| inspector    |    7 | `extra-editor-route`, `extra-reading`, `inspector-table`, `inspector-unsupported`, `inspector-unavailable`, `inspector-overflow`, `inspector-no-diff`                                                                                                                                                                                                                                                                                                                  |
| media        |    1 | `media-audio`                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| extensions   |    5 | `extensions-failure`, `extensions-install`, `extensions-remove`, `extensions-proposal`, `extensions-sign-in`                                                                                                                                                                                                                                                                                                                                                           |
| status       |    1 | `extra-signed-update`                                                                                                                                                                                                                                                                                                                                                                                                                                                  |

Also open: real Wayland, physical IME, screen readers, system notification
delivery, matched resource figures on Windows and Linux, and helper process
lifetime. A nested numbered list shows letters where the beta shows numbers.

## Demand-driven frames, 1 January

`1579be30` lets the frame source rest on Windows and X11. 1,902 tests pass on
macOS and Clippy is clean there and on Windows.

Windows 11 x64, two runs without focus, percent of one core:

| | CPU | Memory |
| --- | --- | --- |
| New session, still scene | 0.06 to 0.10 | 78 MiB |
| Reply streaming | 5.2 to 11.1 | 81 to 82 MiB |
| Settled Session | 0.21 | 80 to 81 MiB |

The owner's beta used 0.26 percent and 374 MiB at the time. It was open with
other content, so this is no matched comparison. Before the change the native
app used 0.62 percent here.

Twelve journeys passed without focus. Not verified on Windows at this
revision: the focused journeys, the moving scene, a matched beta run, a real
touchpad and a display above 60 Hz. Copying a long reply is refused while the
window is inactive, so those journeys need focus too.

### macOS frame and preview checks, 2 January

The changes in `bfa26281` were exercised with the native cards in `900fb48c`.
The macOS headless run covered 96 cases, including the two focused reruns
after fixing test timing and release-profile bounds capture. The inputs used
scripted events. The app on the owner's Mac was unchanged.

| Isolated check | Before | After |
| --- | --- | --- |
| Cross a former heading with a 24 px wheel event during a live reply | The tracked row moved −88 px | It moved 24 px |
| Extra composer draws in the frame installing an older page | 1 | 0 |
| Instructions per 382 × 139 scene grid across five scenes | 4.37–6.58 million | 3.92–6.07 million, down 7.4–10.2% per scene |
| Sort 16,320 glyphs for a scene over a conversation | 207.48 µs | 109.36 µs |
| Sort 7,770 glyphs for reading | 87.45 µs | 65.89 µs |
| Live scheme handlers and IDs after 24 successful registrations | 24 of each | 0 of each |
| Live scheme handlers and IDs after 24 rejected registrations | 24 of each | 0 of each |

The first two checks use the same headless GPUI tests with and without the
paging fix. Advancing the clock by 480 ms can draw the composer once even
without a page. The frame assertion holds the clock still. In the earlier
1280 × 850 driver run on `50c87690`, 19 of 27 groups of five 31 px steps
moved only 83 px. Heading height depends on the content and layout.

The scene and sort figures are microbenchmarks. The grid output matched
and 1,400 comparisons preserved paint order. An already ordered screen took
52.90 µs before and 52.73 µs after. The WebKit probe registered the vendored
handler on a fresh `WKWebViewConfiguration` each time, then checked a weak
reference and the ID allocation after draining the autorelease pool.

A separate video run on the earlier driver left 12.7 MiB in helpers after
closing. Three helpers on the installed build still held about 160 MiB four
hours after launch. The small handler leak does not explain that difference.
Repeat the physical scroll, video, typing and four-Session loads in a focused
window before reporting whole-app CPU, memory, GPU or energy gains.

## Parity and designs, 1 January evening

| Check | Revision | Result |
| --- | --- | --- |
| Native tests, macOS | `e702b7c5` | 650 passed |
| Client, contracts and checkpoint tests, macOS | `e702b7c5` | All passed |
| Provider and engine suites touched by the modes, macOS | before the last review fixes | All passed |
| Clippy, warnings denied | `e702b7c5` | Clean on macOS and Windows |
| Native and client tests, Windows | `e702b7c5` | 796 passed |
| Package checks, macOS | `e702b7c5` | 45 of 45 |
| Journeys in the assembled app | | Not run on macOS. Windows and Linux are in progress, see the [plan](../plans/native-rust-desktop.md#approved-designs-1-january). |

The designs were compared as pictures of the real views from headless test
windows. No one has compared them in the running app.
