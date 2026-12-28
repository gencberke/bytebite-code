# Native Rust desktop checkpoint, 28 December 2026

[GEN-410](https://linear.app/gencberke/issue/GEN-410) · [Migration plan](../plans/native-rust-desktop.md) · [Measurement procedure](../../tests/native-rust/README.md)

**Paused by the owner. Resume only on a new instruction.** This records the
run from 03:16 to the evening stop on 28 December, Istanbul time (UTC+3).
The owner replaced the overnight deadline with a code and feature checkpoint.
The private branch is `gen-410-native-rust` in `../sphyrna-gen-410`, based
on `2a118d87`. The last code commit is `2b125ca4`. The documentation commit
immediately following it is the handoff. Keep both on this branch.

The candidate runs a GPUI desktop and the existing Rust engine together.
Provider runtimes remain separate. Native rendering covers the main workspace.
Embedded HTML uses a platform child on demand, with a separate helper on Linux.
The existing desktop, browser client, installed beta and live profiles remain in
place. No public push, publication, replacement, owner acceptance or current
test distribution is included.

## Start here after authorization

1. Open the candidate worktree, read this record and the latest GEN-410 comment,
   then check `git status --short --branch`, `git log -3 --oneline` and
   `git worktree list`. The shared checkout on `main` is a different tree.
2. Read the top of `artifacts/gen-410/RESUME.md` there. Its older timestamps
   and artifact names use UTC. The saved inputs, review reports and captures
   are private, ignored files. Verify the checksums in
   `artifacts/gen-410/stop-20261228/` before restoring any draft. Never
   overlay an entire earlier worktree or apply a saved patch to the new tip.
3. Start with the first open control and recovery checks in the priority list
   below. Keep one build or test running at a time. Use separate stores and a
   scripted provider. Check disk, power and temperature monitoring before any
   device work. No watcher or scheduled retry will resume this run.

## Feature status on the private branch

“App” below means an exercised path in an assembled candidate with an isolated
store, generally using injected input and a scripted peer. “Source” identifies
implemented behavior with narrower proof. “Draft” means excluded work. A
functional pass, an image capture and a visual match are separate claims.
The platform table identifies which versions ran. Earlier checks do not
establish results on the last code commit.

| Area | Code and behavior exercised | Open work and evidence limits |
| --- | --- | --- |
| Host, window and profiles | **App.** Private data directory, single writer, diagnostics, scene, resize, window controls and Quit guards. Invalid Mac store produced an actionable failure, exit 1 and the same file hash. Linux setgid parent creation and unsafe existing paths have store tests. | Startup and quit recovery with active providers and unsaved work, notifications, sleep, accessibility and OS integration need target checks. No transfer from a live beta store. |
| Workspace and launch | **App.** Projects and Activity, session switching, drafts, tabs, split, history navigation, project and workspace pickers, permission changes, branch filtering and worktree base. Narrow and keyboard routes were exercised. | Split and multi-window focus, all project actions, mixed local and remote lists, touch and platform shortcuts remain partial. |
| Send, queue, Stop and reconnect | **App.** Stream, edit and delete queued messages, exact-turn Stop, independent side chat, Undo, offline first Stop, failed reads, subscription gaps and delayed receipts. **Source.** Engine guards check session, epoch, runtime and queue contents at admission. | Rehearse interrupted writes, provider replacement, real IMEs and sustained load on one revision. Already admitted engine commands cannot be recalled by dropping their UI receipt. |
| Drafts, files, retry and recall | **App.** Import, drop, paste, owned copies, recall with Up, retry after switching tabs, pending branch and intervening edits. Missing source files were exercised. **Source.** Receipts and editor recovery share a transaction. | Physical file gestures and system pasteboards on every OS, mixed pending sends at restart, cross-version migration and rollback. Up recall has a 2 MiB limit and retry reads up to 16 MiB. Treat this as a parity gap. |
| Conversation, history and tools | **App.** Bounded history, large commands and diffs, long replies, full-copy digests, question navigation, pending answers, main and side controls, Find and menu focus. Native diagram, formula, table and expansion paths were exercised on Mac. | **Draft.** Retaining the last partial page through another append, a read error and Retry. Check selection, scroll position, closed cards, deleted editor and platform clipboard behavior. Long-session cost and every rich-content variant remain open. |
| Archive and Activity | **App on Ubuntu at closure.** Context menu, quick archive from another draft, timed Undo, reopening after Find, preservation of a newer draft, missed archive during a gap, opening read-only history, another gap, Restore and six output pages. **Source.** Exact-transition Undo rejects stale commands. | Broader multi-session races, save failures, attachment intake during close, task-related refusals, device clocks and direct device input. The pending archive-after-tasks request is intentionally volatile. |
| Imports, remote access and devices | **App.** Local read-only and continuable imports from a recording used zero provider starts. **Source.** Remote grants, import expiry, stale reads, transfers, task paging, sign-out and quit guards. | **Draft.** Remote read state, older pages, reconnect retries and shared clocks. Pairing, phone input, transfer interruption, push, terminal disconnect, revocation and browser compatibility need end-to-end proof. |
| Inspector, Settings, providers and Extensions | **App.** Inspector, Settings routing, menus, provider and usage surfaces and export have partial route evidence. Eleven Settings destinations were reached early in the run. | **Draft.** Pooled quota display, provider marks, off-state switches, local release notes and Extensions navigation. Verify settings mutations, per-pane inspector, Files, terminal, delegation, themes and every error state. The test build keeps updates disabled. |
| Embedded HTML | **App on selected hosts.** Inline state, expand, return and teardown exercised on Mac, Windows and a Debian VM. Ordinary paths sampled without web views. | Isolation and child lifetime require separate OS evidence. Keep a file action where isolation fails. No blanket Linux embed approval. |
| Packaging and updates | **Earlier preflight.** Four package formats built from older release inputs. Installer failure cases and the Arch dependency fix were exercised separately. | No fresh packages at this checkpoint. Signing, updater, installation, rollback, migration and owner acceptance remain outstanding. |

### Visual comparison

The reference is the released `0.4.1-beta.1` and its pinned source
`8e353f04af16718bc9c9d6a9f10e8f950ee8b891` in
`../sphyrna-gen-410-reference`. The four release archives and their signature
files matched the published checksum list. The unpacked Mac Contents matched
the installed app byte for byte. This does not verify signatures or installation
on the other targets. No fixture was used to establish a match.

* **Limited matches.** The workspace control was compared with the pinned
  picker. In the reviewed Mac narrow state the layout fit without clipping.
  These are control and layout observations. No full screen has all states,
  platforms and owner approval recorded as matched.
* **Compared with differences.** The later Mac set has 31 paired views.
  Astra reviewed the set and Opus inspected five pairs. Heading weight and
  spacing, welcome pattern, detail panel shadow and alignment, Activity fade,
  quota cards, inactive switches, release notes, Extensions tabs and inspector
  details still differ. A GPUI screenshot alone misses the native web child.
* **Unverified.** Early menus sometimes captured the wrong picker or a closed
  menu. The replacement reference is under
  `artifacts/native-rust/reference/2026-12-28T09-22-35.763Z`. Use
  `screens-mac71c`, `review-visual-71c.txt` and the private comparison copies
  under the main checkout's `artifacts/gen-410/visual-71c/`.
  `coverage-54/coverage-57d.csv` indexes 338 states across five targets.
  Its 1,690 rows include incomplete and mixed-version evidence. Reconcile the
  inventory against actual beta states before calculating coverage.

## Run history and recovery

Times here are on 28 December in Istanbul. Code IDs are local Git commits.
Short driver hashes and names such as `src48c` identify particular saved
inputs or runs. Times group related work. Some tests preceded the commits
that recorded the same changes.

| Time | Result, intervention and retest |
| --- | --- |
| 03:16–04:28 | Isolated the integration tree and eight worker trees for host, drafts, HTML, theme, packaging, scene, activity and timeline. Pinned the beta and verified Mac identity. The GPUI macro dependency failed on Rust 1.99.1, so the candidate pins 1.101.0. The first Mac engine run streamed, stopped the correct turn and reopened in split. Windows built and passed 84 library tests. |
| 04:28–06:21 | Real GPUI launch, Stop, split, Settings, search and resize passed 35 actions on Mac and Ubuntu. Early review found delivery and project routing, child controls, panes and history gaps. Fixed process accounting for a same-name executable and the launchd peer. Reject the old samples and all four occluded diagnostics. |
| 06:21–08:39 | Confirmed private-store paths, native diagram and formula controls and two foreground measurement pairs. The result justified further work on the isolated candidate. Idle CPU and toggle duration remained adverse. |
| 08:39–10:01 | Windows SSH launched into a headless desktop. Moved UI checks to the interactive user session. Nested WebView2 creation and inspector stack exhaustion caused failures. Deferred child creation beyond GPUI drawing, rechecked ownership and reserved an 8 MiB Windows UI stack. Windows passed card, side Undo and history-unavailable Stop, then 122 steps and 30 captures on both Windows and Mac. Debian VM ran the assembled card. |
| 10:01–11:05 | `9f2cb715`, `bf1ed3e8`, `ba06baa4` and `41a4edd3` preserved draft-owned attachments, the integrated client and test tools. Mac `src48c` passed 316 tests and 125 steps. `a766a0f6` made startup refusal visible. The reported “couldn’t start” window coincided with the deliberate invalid-store probe. Exit 1 and an unchanged store were verified in `early-error-49e`. Rechecked remote scans, transactional delivery and final Quit in `ae7bf6ac`, `9d67919f` and `bbaa4068`. |
| 11:05–11:20 | Owner-requested pause at `6177c384`. Saved 11 modified and eight new files under `pause-20261228T0804Z`, reconstructed them separately, checked hashes and resumed on instruction. `3616e03f` bounded the history window. Mac `src50a` passed 330 tests and 125 actions. |
| 11:20–12:28 | A recording reviewed as read-only could become continuable after duplicate removal. `09855a53`, `24abee2d` and `961163b1` bind access mode, cancellation and removal. Eighteen registry tests passed. Both Mac import routes took 25 actions with zero provider starts. Engine admission and history fixes `04cd853d` through `e88dc4ab` preserved steering and Stop under overflow. Retry `bfa04599` passed three Mac cases after a tab switch and file removal. |
| 12:28–13:12 | Protected cancelled history writes, remote Activity grants, export, late task state and picker ownership. `300c5513` separated project and workspace pickers. `bd31fe5f` retained pending branches through permission edits. The 52-step Mac branch case left HEAD unchanged and started no provider. Windows hit targets followed painted controls instead of Mac pixels. |
| 13:12–14:14 | Built private package inputs at `903e0ebb`. Fixed Linux setgid creation and Windows upgrade rollback. Reproduced history over-eviction and stale queue operations. `8af3e7a2`, `3ddfbf66` and `f7e4b63a` tightened accounting, queue ownership and Quit. Windows passed 375 tests plus 236 steps. Sign-out, slow first reads and paused transfers were addressed through `3ce5b28a`. |
| 14:14–15:36 | A late Back stole the editor after typing, Forward returned a blank draft, and an offline Stop could be obscured or lost. `03f1582e` through `6b467a57` protected attachment receipts and editor identity. `0f233369` through `5dc86a19` restored the first offline Stop, second completed Turn, idle reconnect and deferred selection. Windows passed 382 then 386 native tests at those stages. Fixed the Arch OpenSSL dependency in `e9440105`. |
| 15:36–17:16 | Esc in queue edits or repeated keydowns could interrupt work. `4d134d56`, `299a3720` and `df48bcde` scoped confirmation to two separate presses on the focused turn. Long questions at 800 × 600, recall with missing source files and retry cancellation were corrected. `0f7533c9` passed 389 Windows tests. `547eaef2` focused the verified Xvfb window. `e8bea176` waited for both provider streams before testing side Stop. |
| 17:16–18:13 | Reran the same 16 journeys on three Linux systems. Arch SSH dropped after seven. Confirmed the worker had exited, discarded the partial attempt and completed nine with the thermal guard. `eb3b25ea` through `a1369268` fixed streaming budgets, copy order and page validity. Ubuntu passed 307 library tests. A missing-external-editor assertion failed in emulation and passed with the identical test binary on physical Debian. Keep the discrepancy open. |
| 18:13–19:06 | `e0ad1347` removed repeated project scans. `dc33ac92` kept page 2 of 42 at settlement. `ec0af318` paged replies that started empty and grew past 512 KiB. `03ec7b01` stopped a delayed copy overwriting editor Cut or Copy. `98f64761` and `0455a3e5` addressed read-mark expiry, full copy and Find. Ubuntu confirmed the 2 MiB + 4 byte digest and 42-delta flow. Mac completed five journeys. |
| 19:06–checkpoint | `951d8ad8`, `2d2c0f64` and `768ac0ba` fixed composition, late Find results and stale Undo. Ubuntu passed 11 journeys, 512 actions, 74 captures and 12 focused tests before the final integration. Three Mac engine tests verified archive durability, session and epoch binding and the same-millisecond race. The closure checks below cover the final changes. |

**Other interruptions.** The owner reported a `Codex pipe write timed out`
incident with roughly 53 minutes of unresponsiveness. Its exact start, end
and root cause were not established. Subsequent recovery relied on local
commits, source hashes, signed Linear comments and the private resume file.
Queued worker completion notices were reconciled against actual files.
Windows later stopped resolving through the recorded SSH alias. No new
Windows run or public CI was required for this stop.

## Reviews that changed the implementation

| Review and reproduction | Correction and evidence |
| --- | --- |
| Astra QA found loss of remote edits when grants changed, incomplete task scans, late sends and Quit races. A delayed receipt could replace typed text or discard newer files. | Preserve edits across a feature-only permission change, recheck the destination under the engine lock, settle the editor transactionally and recheck Quit. The corrected Windows Back and Forward paths passed six real journeys, 189 actions and 31 captures. Eighteen attachment tests passed. Remote cross-device recovery still needs proof. |
| DeepSeek max and Astra exposed delayed Stop across two steers, changed queue contents and control loss after 1,025 fragments. Opus reviewed the bounded guard. | Bind the observed target and queue revision under admission, preserve control events and track the provider runtime. The focused engine checks progressed from failing reproductions to 38 passes. Windows queue removal had one start, no steer and one intended Stop. |
| Neon challenged cancellation and reconnect behavior. An import still wrote after timeout. A disconnected app could stay idle for 15 seconds or lose a selection after 32 changes. | Invalidate the reviewed operation before its late commit. Retry subscription after 2–30 seconds without provider replay. Restore incomplete reads and coalesce the latest unsent selection. The registry cases, offline Stop and selection probes passed. |
| Astra, Neon, DeepSeek and Opus examined the history budget and clipboard. Replacements dropped a row early. Live output shifted 64 bytes at a boundary. Late reads won over newer copies. | Charge retained bytes, distinguish append from replacement, pin reads to a revision and cancel superseded ownership. The corrected Ubuntu history set passed 11 journeys, 566 steps and 86 captures. Editor-menu and NUL regressions went from failure to pass. Row release and disconnect invalidate pending reads. |
| Opus and Neon highlighted lost Undo on a full lane, an orphan tab after a gap and stale focus. Astra reproduced the selection and repeated archive notification risks. | Preserve the original eight-second deadline when dispatch refuses submission, restore only the exact archive transition, close previously listed missing tabs through the guarded close path and retain deliberately opened archives. The independent follow-up by `arsivi_incele` cleared its four source findings on `src74c`. The stronger app checks are listed below. |
| DeepSeek suggested restoring archive-after-tasks on restart. | Rejected after checking [the delegated task contract](../specs/session-delegation.md#stop-quit-restart-archive-and-delete) and `history_store::saved_summary`. The summary explicitly strips that live-only request. Restoring it would change behavior. |

Remaining reviews are open. The last supplemental DeepSeek cost review was
stopped at the owner's cutoff without a verdict. Prior reports remain under
`review-*.txt`. The assembled final change has a targeted Astra follow-up.
A complete independent review across all requested models and owner acceptance
remain outstanding.

## Platform evidence

Paths below are relative to `artifacts/gen-410/` unless they start with
`artifacts/`. They identify local evidence on the candidate machine.
Run folders hold the step list, event stream, images and, where recorded,
provider trace and executable hashes. A driver pass checks the path shown.
It does not certify all product states, signing or native hardware input.

| Target | Strongest relevant evidence from the run | Remaining boundary |
| --- | --- | --- |
| macOS arm64 | Real isolated reference and candidate. `0455a3e5` driver `505d47f9`, five `*-mac71c` journeys, 214 actions and 43 images. Earlier manual WKWebView checks, `web-app-39`, `web-process-39.processes.jsonl` and `probe-run-7.log`. | No web helpers before the sampled need. WebContent and Networking went away on leave. The GPU helper remained about 60 s, with 10.05 MiB measured near exit. Check caching, hidden idle, native focus and the latest code. |
| Windows 11 x64 | Interactive user session, `win-flow-32`, `win-live-41`, `win-probe-41.txt`, `win-*-68b` and the later main and side Stop traces. Driver `ad22023b` at the retry checkpoint passed 389 tests and seven journeys, 305 actions and 31 images. | Session 0 only supports non-UI evidence. The later DNS failure leaves this code revision untested. Reconfirm interactive focus, WebView2 shutdown, file locks and system clipboard. |
| Ubuntu 24.04 x64 | Mac-hosted container, private authenticated Xvfb and software rendering. Earlier 16 journeys, 694 actions and 92 images on `5d847916`. Final targeted evidence below. | Container restrictions prevented nested isolation proof. Require the safe file route on failure. Native GPU, Wayland, embedded card isolation and Ubuntu 26.04 remain unverified. |
| Debian 13 x64 | Private Xvfb, `trixie-*-68b` and `trixie-*-68c`, 16 journeys, 694 actions and 92 images. In a separate network-free VM, three helper isolation tests and `card-app-05` passed 31 actions with seven captures. A click incremented state, expansion retained it, leaving destroyed it, revisit reset it. | The VM tested WebKitGTK, namespaces and denied network, file, storage and app-bridge access. Repeat real desktop lifecycle and packaging on current code. The physical machine was used for selected checks only. |
| Arch Linux x64 | Isolated Arch userland on the guarded Linux machine. `arch-*-68cb` and `arch-*-68cr` together passed 16 journeys, 694 actions and 92 images on the same Linux driver. `arch-installed-64a` records an earlier private-root install. | Userland and Xvfb have narrower coverage than a full hardware desktop. Recheck rolling dependencies, Wayland and real HTML isolation before claiming parity. |

The three Linux results share a driver. Each run checked a different runtime environment. The laptop's temporary
guard reported a peak of 65 °C CPU and 31.5 °C battery for the last monitored
interval. No load was left on it. The transient monitor stopped with the run.
Start a fresh guard before using that host again.

**Package boundary.** `deliveries/903e0ebb/` contains earlier private
Mac app archive, Windows NSIS installer, Debian package for Debian and Ubuntu
and Arch package with hashes and build records. Preflight passed 45 checks on
Mac, 27 on Windows and 74 for Linux. The Windows installer probes used a
disposable identity, including upgrade failure and locked-file rollback.
Arch then exposed an OpenSSL 4 versus 3 ABI mismatch. The `e9440105`
dependency correction resolved all 20 installed files in the private root
using older driver-free binaries. Treat the earlier bundle as historical.

### What the measurement established

**Worth continuing the isolated prototype.** The 08:39 decision used two
alternating foreground release pairs on the same M2 Mac, AC, 1280 × 850 at
2×, dark appearance, motion enabled and the same 200-session store. The
reference had measurement support at `8e353f04`. The native binary
`3c55d62d` predates the integrated client. Both stopped the scripted Turn.
The table gives beta → native, with native minus beta in parentheses. App
figures include attributed helpers and exclude the scripted provider.

| Metric | Pair 1 | Pair 2 |
| --- | --- | --- |
| Peak memory, MiB | 416.07 → 112.28 (−303.78) | 453.18 → 106.36 (−346.82) |
| 30 s after Stop, MiB | 179.71 → 106.30 (−73.41) | 206.10 → 105.67 (−100.42) |
| 60 s after Stop, MiB | 178.55 → 106.27 (−72.28) | 203.72 → 105.67 (−98.05) |
| Streaming CPU, % | 29.01 → 13.45 (−15.56 pp) | 27.02 → 12.92 (−14.10 pp) |
| Launch scene idle CPU, % | 6.76 → 12.06 (+5.30 pp) | 5.27 → 19.44 (+14.16 pp) |
| Post-Stop CPU, % | 0.31 → 1.40 (+1.09 pp) | 0.21 → 1.38 (+1.17 pp) |

Differences use the raw values before rounding. In both ordinary native
runs there were zero attributed web helpers. The beta showed WebContent,
GPU and Networking. Memory and streaming CPU improved in these two pairs.
Idle CPU regressed and the native toggle series took longer. Drivers and
frame waits differ. There is no supported app-wide speedup, final build
comparison, input latency result or 24-hour stability claim. A separate
5,000-session, 200-project grouping check reduced the median from 3.54 ms
to 0.42 ms with equivalent results in 40 cases. It measures grouping alone.

See `measure-v1/`, `beta-identity/` and
`artifacts/native-rust/2026-12-28T05-31-52.040Z/summary-verified.json`
with its four raw runs. The recomputation removed a stale half-pair exclusion.
The earlier occluded samples and incorrect PID accounting remain excluded.

## Last code checkpoint

`768ac0ba` committed the engine guard. `2b125ca4` committed the native UI,
recovery, clipboard, keyboard handling and associated journeys. The latter
has 19 changed files. The earlier 75 commits and this one are local to the
candidate branch. Quick checks ran on staged paths before each closing commit.

| Evidence | Result |
| --- | --- |
| `engine-retry-74-*.log` | All three selected engine tests passed. The first runner invocation looked for support binaries in the default target directory. No test ran on that attempt. The isolated build was staged at the expected path for the retry and the temporary link was removed. |
| `noble-queue-remove-74red`, `noble-long-reply-74red` | Reproduced a held Esc dismissing the model picker after composition and focus failing to return to Find. Both passed after shared picker dismissal and focus restoration. |
| `src74a`, driver `b189f50d` | Ten validated paths, 497 actions and 74 captures. The eleventh stopped at a driver assumption that only the selected row could be hovered. The revised check verifies session and turn identities on the two selected frames and the empty draft on the third. |
| `src74c` and `src74d`, driver `10cd52dc` | Seven app paths, 393 actions and 34 captures, each with one scripted start. Settings initially timed out after reconnect. The revised journey verifies the newly mounted editor and empty saved draft before invoking Settings. It then checks the original draft in the archive and after Restore. The driver binary was unchanged. Keep immediate post-reconnect keyboard dispatch on the manual checklist. |
| `src74e`, code at `2b125ca4` | 908 source manifest entries matched. The sole change since `src74d` was a test-only import list to avoid a recursive GPUI test macro. **37 focused Rust tests passed** (13 library and 24 desktop), including eight archive Undo tests and the clipboard release case. Four staged quick checks passed. No full suite or five-target rerun at this revision. |

The seven successful run folders are `noble-{activity-archive,archive-undo,offline-selection,offline-stop,queue-remove,long-reply}-74c` and
`noble-archive-session-74d`. Each has a `run.json`, driver events, step inputs,
captures and trace. The unsuccessful `noble-archive-session-74c` is retained
separately. The Linux driver SHA-256 is
`10cd52dcd2c4af808a2c1dbe6768754fad25d08c0fa8b78b721c5eec092569a8`.
See `stop-20261228/test-74e.log` and
`artifacts/check/2026-12-28T17-01-54.601Z/`.

## Excluded drafts and preservation

The integration branch has the finished source changes. The directories
below remain private working copies. They are **uncompiled proposals** at
this checkpoint, including their proposed regression tests.

| Draft | How to recover it without replacing newer code |
| --- | --- |
| Large streamed reply | Compare `tail-75` with `tail-retry-75` for a last successful partial page while a read is pending or failed. Compare `tail-proof-75` with its own `base/` for the held-read driver and `tail-reply` scenario. Port the delta onto the current test files. The abandoned `joint-74b` scratch merge has an unresolved runner overlap and is excluded. |
| Remote read state and timers | Read `peer-clock-72`, `peer-stale-73`, `peer-read-74`, `peer-safe-75`, then `clocks-75` in that order. Later folders contain selected full files. Reconcile changes to chrome, sidebar, navigation, surfaces and peer rendering with current source. Preserve Find, clipboard and archive fixes. |
| Design follow-ups | Compare `limits-74` then `limits-pool-75`, `switches-74`, `whats-new-75` and `extensions-75` against `2d2c0f64`. Check release-note build inputs and package manifests. Do not enable update downloads in the test profile. |

`stop-20261228/candidate-work.tar.gz` preserves draft inputs and the earlier
resume file. `worker-worktrees.tar.gz` preserves the eight early worker trees'
untracked files, base commits, statuses and any Git deltas. Both archives
have per-file manifests. Originals remain in place. Some early files are
superseded duplicates. Treat the integration branch as the authority.

## Remaining work in dependency order

| Priority | Dependency and next action | Acceptance criterion |
| --- | --- | --- |
| P0 · Preserve work and control | Start from the code checkpoint. Recheck immediate post-reconnect input, blocked close during intake or failed save, late Back and pending selection, background archive, concurrent Restore and Undo expiry. Repeat the remaining independent reviews of the integrated fixes. | Only the intended Turn stops. Each accepted send appears once. A refused or ambiguous action retains the draft and a recovery path. No focus takeover, lost file, stale copy or stale Undo. Reproduce failures before repairing them. |
| P0 · Long turns | After the controls above, isolate the `tail-proof-75` change and prove failure on the existing client before integrating the partial-page fix. Use the same controlled read delay, append sequence and failed read on both versions. | Page 33 stays readable through two appends and Retry. Selection and scroll survive when the identity is valid. An unrelated revision clears old content. Final Copy matches the full payload. Read concurrency, memory and work remain bounded. |
| P0 · Platform boundary | With the guard re-established on the old host and interactive Windows available, freeze one revision. Check normal launch, card isolation, teardown, Stop, recovery, OS clipboard, IME and close on all five targets. | No ordinary web context. Denied storage, files, bridge and network remain inaccessible. Fail closed where isolation is unavailable. Explain or fix every surviving helper. Distinguish physical, VM, X11, Wayland and container evidence. |
| P1 · Remote and surfaces | Rebase the remote drafts after the control checks. Test old pages, stale grants, retention, reconnect, phone, terminal and transfers. Then reconcile the visual drafts with the real beta and update the per-state inventory. | Read state advances only on verified content. Hidden lists stop scheduling work. No grant leaks or lost edits. Each required state has a paired capture and a recorded decision on every target. |
| P1 · Performance and endurance | After workloads are feature-equivalent, repeat foreground pairs in alternating order and a 24-hour scripted run with interruptions, large histories, two panes, multiple agents and card cycles. | Report raw values, spread, process ownership, memory retention, idle and streaming CPU, p95 frame interval, input and Stop latency. No runaway tasks, unexpected dispatches, lost work or unexplained idle regression. |
| P2 · Distribution and decision | After parity, isolation and stability gates, rehearse migration and rollback in disposable copies. Regenerate and verify all four formats from the same driver-free revision. | Recover pending work after interrupted transfer and rollback. Verify upgrades, uninstall, signatures and launch on every target. Obtain explicit owner acceptance before replacement or publication. |

**Open decisions.** The owner has not accepted any visual deviations,
the recall limit, a platform-specific HTML fallback as full parity, the
cost of maintaining two clients, or release. Keep the current beta as the
working product. Wait for the owner to resume work.
