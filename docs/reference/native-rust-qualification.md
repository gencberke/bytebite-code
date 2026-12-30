# Local desktop comparison, step 5

GEN-410 remains open. The owner requested a whole-window comparison on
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
