# Windows functional changes after recovery

[GEN-410](https://linear.app/gencberke/issue/GEN-410) · 2026-12-29 ·
[Recovery and build](../plans/native-rust-desktop.md#windows-recovery-point-2026-12-29) ·
[Earlier Windows evidence](native-rust-windows-recovery.md)

Use beta.1 at `8e353f04` as the behavior reference. The component paths
below are relative to `apps/desktop/src`. The recovery commit `85e5ac3c`
contains the Windows test inputs for `8677ebe3`. When the original Mac tree
returns, compare and port only the later local commits. Exclude the recovery
commit itself. The previous evidence index ends at `f41bd835`.

The local `artifacts/gen-410/windows-development/port/`
directory groups patches by handoff revision. Its `series.json` lists each
commit in order, its paths and the patch checksum. Compare individual changes
with the original Mac branch and pending work before porting them. Never replay
the series wholesale over newer changes.

## Start the cross-platform comparison

Pin **beta.1** to `8e353f04af16718bc9c9d6a9f10e8f950ee8b891` and the
**Windows candidate** to `ca6ae9f8` on `gen-410-windows-recovery`.
Record both HEADs, hashes, OS, display server, scale, theme and client
size. The staged beta is an acceptance build. Verify released packages
separately.

1. **Reconcile on Mac.** Preserve the original branch, pending files,
   `tray-c.diff`, private packaging inputs and the latest review. Verify
   its actual HEAD and ancestry against `8677ebe3` and the reported
   `7a773a41`. Use a clean, separate comparison tree. Extract the local
   `port/<handoff>.zip` named in Linear outside it. In the extracted folder run
   `shasum -a 256 -c SHA256SUMS`, then from the clean Mac root run
   `node "$PORT/compare.mjs" > "$REPORT"` with both paths outside the tree.
   Inspect exact file matches, intermediate versions and conflicts. Forward
   and reverse checks each use the unchanged target. Dependencies between
   patches can make both checks fail. Compare overlapping hunks with pending
   work and port only missing behavior in order. Skip `85e5ac3c`. Never
   apply the whole series to Mac or substitute the Windows snapshot for its
   history. Record the resulting integrated SHA before the platform matrix.
2. **Prepare independent inputs.** Use the saved Windows builds below
   or a clean beta checkout with its own dependencies and target.
   Run `pnpm native:build --release --stage` in that checkout.
   `artifacts/native-build/latest-stage.txt` points to the folder containing
   `identity.json` and `bin/`. Keep them together. Run all commands below
   from the candidate with `BETA_STAGE` set to that folder. Use cached
   dependencies, Rust 1.101.0, Git, Node and pnpm 12.18.0. With prepared
   dependencies set `pnpm_config_verify_deps_before_run=false` in the
   build environment to avoid automatic dependency relinking. Serialize builds
   and runs. Do not launch the executables directly. The runners create
   separate homes, stores and repositories using scripted peers.
3. **Preflight each side independently.** A missing beta stage does not
   block driver journeys or pure comparisons. A failed menu should not
   block welcome or keyboard checks. A local desktop check needs neither
   the full Remote gateway nor the browser Wasm build.

```sh
# On macOS and Linux append -p bytebite-code-runtime --bin bytebite-code-launcher
cargo build --locked --offline --release --features bytebite-code-native/driver -p bytebite-code-native --bin bytebite-code-native -p bytebite-code-codex --bin bytebite-code-scripted-codex
node tests/native-rust/flow.mjs --bin target/release --check-build
node tests/native-rust/reference.mjs "$BETA_STAGE" --check-stage
```

| Target | Prerequisites and limits |
| --- | --- |
| Windows 11 x64 | MSVC, Windows SDK, WebView2 and an unlocked desktop. Here use `$BETA_STAGE = "artifacts/gen-410/windows-platform/beta1-8e353f04"`. Substitute `artifacts/gen-410/windows-platform/ca6ae9f8/bin` for `target/release` to reuse the saved driver. |
| macOS | Xcode tools and SDK, Metal, WebKit and a logged-in graphical session. Build the launcher alongside the driver. Use visible windows for focus checks. Reserve Accessibility input for an authorized physical test. |
| Debian, Ubuntu and Arch x86_64 | See [Linux build requirements](../platforms.md#building-on-linux). Include ALSA headers, XKB, Wayland/X11 and a working graphics backend. The private X11 runner needs Bash, coreutils, procfs, Xvfb, xauth, mcookie, Git and dbus-run-session as a normal user. Web content separately needs `bytebite-code-native-page`, bubblewrap, GTK 3, WebKitGTK 4.1, libsoup3 and the relevant codecs. Xvfb cannot prove native Wayland behavior. Check laptop power and thermal safeguards before load. |

Announce visible windows first. For a short startup check run
`node tests/native-rust/reference.mjs "$BETA_STAGE" --welcome` on a
graphical desktop with embedded driver ports 4445 and 4446 free. On Windows
and Mac run `node tests/native-rust/flow.mjs --bin target/release --case welcome`.
Substitute `session-keys`, `window-commands`, `settings-retry` or `local-log`
for independent driver checks. For the later screen comparison use
`--overlays` instead of `--welcome` on beta and `--case screens` on Rust.
Match named frames in `tests/native-rust/screens.mjs`. Both sides use
`Acceptance flow`, the same stream and a new Git repository on `main`.

On Linux set `$STEPS` to a new file path outside the checkout. Use the
first printed run directory for `$RUN`. Export and replay checks can run
on another Node host with the same source. Keep the platform argument
set to the actual target.

```sh
node tests/native-rust/journey-input.mjs welcome linux --out "$STEPS"
bash tests/native-rust/linux-flow.sh target/release "$STEPS" welcome
node tests/native-rust/journey-input.mjs welcome linux --check "$RUN"
```

### Platform changes and evidence

| Source and reference | Evidence here | Still open |
| --- | --- | --- |
| `77e017d6` · Google authorization, `external_link.rs` | Both hosts share the system browser launcher. A fake opener covered failure and explicit retry without a real login. | Exercise cancellation, a stale origin, browser refusal and return on each desktop. |
| `2a2039e6` · `app/session-notifications.ts`, [notifications](../specs/notifications.md) | Seven observer and delivery tests with a recording sink cover reconnect, suppression, replacement and removal. | Check real permission, activation, badge and withdrawal behavior through each OS service. |
| `eb3e5821` · [close and Quit](../specs/window-close-and-quit.md) | Two private store tests and a Windows pipe test passed. A repeat launch signals only the locked profile. The driver bypasses production forwarding. | Exercise simultaneous launches, minimized windows, a cancelable Quit and final shutdown. Verify Mac Services, Hide, Edit, Dock reopen and Cmd+W. Verify Linux session D-Bus activation with and without a bus, under X11 and Wayland. |
| `eb3e5821` · `lib/shortcuts.ts`, `tests/composer-caret-keys.test.tsx` | Windows release driver `30797fdd3dd8`, 23 steps, one capture, three scripted sends across two threads. Ctrl+arrows moved between Sessions and kept a nonempty draft in place. | Check Cmd+arrows on Mac, IME, non-US layouts and physical focus on all targets. |
| `ca6ae9f8` · `tests/native-rust/` | Four preparation checks, Bash syntax and both Windows preflights passed. The beta host hash starts with `651be50e42db`. Eight staged binaries matched. Both welcome runs initialized a scripted peer and sent zero Turns. | Keep beta and Rust image review, broad behavior checks and platform acceptance open. |

The Windows driver, two beta captures, run logs and 18 input files are in
`artifacts/gen-410/windows-platform/ca6ae9f8/`. See `target/platform-*.log`
for the selected checks. At scale 1 the beta measured 1264 × 841 before
viewport correction. Both visible dark windows then recorded 1280 × 850
client areas and PNGs. The beta embedded driver logged a reset on Quit and
a refused cleanup connection after exit. The host and scripted peer exited,
both ports were free and the runner returned success.

Both ordinary Windows entry points passed separate offline checks.

```sh
cargo check --locked --offline -p bytebite-code-native --bin bytebite-code-native
cargo check --locked --offline -p bytebite-code-desktop --bin bytebite-code-desktop
```

Selecting both in one command requested uncached `link-section 0.19.5`. Neither
ordinary app was launched. The driver was built during integration, before
a comment-only clarification in `acceptance.rs` and runner edits. Its
hash identifies the actual executable. The recorded keyboard input matched
the final export.

**Remaining code and integration.** Resolve original Mac changes and signed
bundle identities before wiring launch, login items, notifications, migration
and updates into distributed builds. Linux still needs the Wayland blur
protocol where supported and Unicode/IME input in the isolated page helper
(`apps/native-page/src/display.rs` currently handles single-byte text).
Reconcile the launcher and helper layout in Debian/Ubuntu and Arch packages.
Test helper isolation before accepting embedded Linux content. Verify real
macOS WebKit, power assertions and window controls, Linux logind, Secret
Service, clipboard, codecs, process recovery, scaling and window placement
on target systems. The Windows build cannot establish those results.

**Pure comparison candidates.** In the later session evaluate
`erkamyaman/rust-anything` first on `updateNotes` vs `update_notes`
(fences, CRLF and heading boundaries) and `recordUpgrade` vs
`record_upgrade` (in-memory previous version, beta ordering and downgrade).
Then consider notification target selection from immutable Session snapshots.
Keep OS calls, WebViews, profile writes and screenshots outside that comparison.
No tool was installed or evaluated for these comparisons.

## Source inventory

| Reference | Windows implementation | Remaining risk and verification |
| --- | --- | --- |
| `components/remote/connection-request.tsx` | `d0bc1e92`, `93900b46`. A host watch delivers verified requests to the active window without a second client poll. Escape postpones a request for Review in Your devices. Enter has no default decision. A replacement starts with Read again. All permissions and decisions wait at least 500 ms and recheck the displayed request. | The beta offers wider initial scopes. This branch requires explicit increases, including after an interruption. Check interruption, expiration, concurrent peers, focus, consent, denial and reconnection against a real private directory. Verify the resulting grants on both devices. |
| `components/remote/device-row.tsx`, `components/remote/devices-dialog.tsx` | `d0bc1e92`, `93900b46`. Rename this or another computer, confirm removal, show transfer or terminal activity, stop the current activity and reopen Add device. A lost directory connection cannot prevent local withdrawal. The directory can still have a pending removal. | Exercise stale names, replacement keys, disconnect mid-transfer, terminal teardown and re-enrollment. Check the second device and phone, push, both grant directions, offline recovery, workspace ownership and expiry. |
| `app/use-remote-devices.ts`, `apps/desktop/src-tauri/src/launch_at_login.rs` | `93900b46`. The system setting is read back after a change. The native entry has its own name. Debug, test, acceptance and checkout runs cannot register it. | Verify startup from signed packages, a path with spaces, macOS app identity and the AppImage path. Check that the beta entry is unchanged. No OS startup setting was changed in development. |
| `components/files-panel/file-browser.tsx`, `file-code-view.tsx`, `components/changes-panel/changes-panel.tsx` | `36d7e05b`. Search from Files with /, navigate results, clear with Escape and collapse folders. Wrap lines defaults off for files and on for diffs. Row identity stays independent of visual line breaks. | Compare source, copy, comment targets, very long lines, hidden files, large trees, keyboard order, split panes and narrow layouts. The indexed picker shows at most 80 matches. |
| `screens/file-viewer-mapping.ts`, `components/files-panel/file-viewer.tsx` | `1cec6659`. Preserve the visible line before releasing a source view. Clamp a shortened file to its last line while preserving partial-line warnings. Expand text, Markdown, tables, images and documents. Suppress commands, drops, focus changes and sends behind the preview. HTML keeps the separate isolated page viewer. | Check wrapped and unwrapped scroll offsets, IME, queue edits, attachments finishing during expansion, keyboard return, split panes, system menus and native web content underneath. |
| `components/files-panel/pdf-pages.ts` | `a5bc0e8a`. The isolated PDF worker returns raster coordinates and Unicode mappings. The reader checks the packet before use. Ctrl+C or Cmd+C copies the current selection while the reader has focus. Eviction clears a selection that would outlive its pages. | Compare selection direction, multi-column copy order, page boundaries, zoom, rotation, scanned text and complex scripts. No OCR. Type 3 fonts, masks, complex clips and unmapped glyphs can be absent. Painted-over or low-contrast text can still be selected. Copy follows PDF paint order and infers spacing. This is not a redaction tool. |
| `components/extensions/extension-library.tsx` | `e1f03154`. Installed items are indexed on refresh. Project, Harness and Type filter the library while retaining the selected management target. Slash searches preserve their source context. | Test overlapping declarations, no match, refresh while filtered, return from details, scrolling and narrow Settings. Verify writes with disposable Project files. |
| `components/settings/provider-management.tsx` | `e1f03154`. Claude email prefill is optional. Starting login stays explicit. Reopening the matching active job requires a clean HTTPS URL. | Use a scripted CLI to check cancel, stale results, account replacement, no repeated open and no unsolicited work. Live login and provider allowance were outside the run. |
| `real-source/session-checkouts-source.ts`, `screens/activity-list.ts`, `screens/session-checkouts.ts` | `76fb9c78` and driver `1f384abb`. While Activity is visible, the engine reads HEAD once per local workspace on first watch, a new workspace, checkout switch, settled Turn, window activation or resync. A read in flight can queue one more pass. Cards use the branch label, including an accessible name in compact mode. Filters and navigation prefer the current local worktree flag and fall back to the Session record. | Check external branch changes, detached HEAD, removed worktrees, late reads across reconnect, compact cards, keyboard selection, remote paths with the same name and hidden-list resource use. Run the Linux mirror on a private display. |
| `real-source/sidebar-preferences-source.ts` | `09951aa3`. The Activity menu and Settings use the latest submitted sidebar value until the matching receipt and engine events arrive. A refused write removes that pending selection. Reconnecting to a new engine discards the old sequence numbers. | Verify delayed rejection and out-of-order receipt vs event delivery, concurrent card layout and grouping changes, offline reconnect and a new process. Check that a changed setting in another window is still adopted. |

## Development evidence

The selected tests ran on successive inputs. Each count belongs to its
own log. The final driver did not run all of these suites.

| Local log in `target/` | Scope |
| --- | --- |
| `win-device-access.log` | 28 host and client checks during development of `d0bc1e92`. These predate the final queued-denial adjustment. |
| `win-native-dev.log` | 35 native checks including queued denial after Disable, offline withdrawal during Forget, exact consent, activity targets, isolated login registration, email and link validation, filters, tree navigation and wrapping. These predate the last guard on scope switches. |
| `win-doc-group.log` | 13 checks for the PDF worker, transport, selection, navigation and file position. Mapped letters overlapped rasterized ink on a normal and a rotated cropped page. A short read, invalid bounds, oversized mappings and control characters were rejected. |
| `win-dev-driver.log` | The binary at `f705b96a` failed to compile because the driver snapshot exceeded the JSON macro recursion limit. The driver now builds the panel fields separately. No window result is attributed to that failed build. |
| `win-activity-filter.log` | One release regression passed for a local and a remote computer with identical paths. It covers both worktree flag overrides, hidden requests and the time at which a completed Turn becomes idle. The Linux launcher passed a Bash syntax check only. |

Opus Medium reviewed the device work in tasks `59ae5cb7` and `b877035a`.
The changes following those reviews protect the replacement window, keep
pending denials effective after Disable and prevent stale edits or errors
from following another request. Task `f67bbde6` reviewed the preview and
identified the hidden composer, keyboard and file drop paths. The combined
guard in `1cec6659` covers either pane. These were independent source
reviews. They do not establish a visual match or owner acceptance.

## Windows driver evidence

The first assembled driver at `be4782e3` (SHA-256 prefix `8829c70033ff`)
stopped while focusing the initial draft. GPUI had not installed the window
root when the new dialog guard ran. All three startup failures appear in
`target/*-dev-batch.log`. The root lifetime fix is `d2078ff4`.

| Driver revision and SHA-256 prefix | Journey | Observed in the isolated app |
| --- | --- | --- |
| `d2078ff4` · `6a6ea14a6f4a` | `panel-workspace-keys` · 79 steps, 7 captures, 1 scripted turn | Search, focus after a panel change, wrapping and expansion. New tab, Find, shortcuts and dropping two files behind the preview left the draft alone. Escape returned to the panel. |
| `d2078ff4` · `6a6ea14a6f4a` | `remote-offline-write-error` · 58 steps, 6 captures, 0 turns | Failed storage, Settings reopen and the Quit warning retained the restriction. The bytes after exit still matched the saved sample. |
| `2a22663e` · `171bbdd50cb9` | `remote-pairing-focus` · 24 steps, 3 captures, 0 turns | Enter left both the initial request and its replacement undecided. Escape and withdrawal returned focus to the editor. The new Session draft survived in memory and on disk. |
| `09951aa3` · `09eb9009dcbd` | `activity-worktree` · 20 steps, 1 capture, 1 scripted turn | The current branch was `activity-check` in the new linked workspace. While the engine queue was blocked, the view and both grouping choices changed. All three persisted in the engine projection after release. |

The first pairing run on `d2078ff4` showed that Enter dismissed an incoming
request. The first focusable control had been Close. The fix focuses the
explanation. A later failure looked for a draft in a Session that had not
been created. The steps at `954656d0` check the new Session store on the
same binary. These simulated requests cannot grant access.

The driver at `1f384abb` (SHA-256 prefix `60737c5f2f45`) ran the new
worktree case with dispatch held during the switch to Activity. The click
was recorded but Projects remained selected for the entire 3.5 s wait
(`target/activity-worktree-dev-sidebar-before.log`, step 9). The final
journey also changes both grouping flags before releasing the queue and
compares the displayed choices with the committed settings. On `09951aa3`
step 9 reached the selected Activity row and the real checkout. At step
15 both grouping options were off and the engine still showed Projects
with both defaults on. At step 18 the engine matched all three changes.
Frame 19 shows the worktree icon and truncated label. The transcript still
had a single Turn. See `target/activity-worktree-dev-sidebar-after.log`.

From the Windows worktree use the [release driver build](../plans/native-rust-desktop.md#windows-recovery-point-2026-12-29)
and replace the case name in the following command to try another row.
Each invocation opens a focused test window, uses a fresh temporary store and
exits. Use the flow script. Do not launch the driver against a live profile.

```powershell
node tests/native-rust/flow.mjs --bin target/release --case remote-pairing-focus
```

The local index at `artifacts/gen-410/windows-development/index.html`
links the steps, trace, frames and app events for the four successful runs
above (181 steps, 17 captures, two scripted dispatches).
The JSON index includes the full binary hashes. These are separate builds.
No replay on a common revision or full visual comparison is implied.

## Windows functional work after `8508d74d`

The rows below use beta.1 at `8e353f04`. Paths starting with `components/`
refer to `apps/desktop/src`. All logs are local under `target/`. Each test
count belongs to one invocation. Some tests overlap. The initial 27 selected
tests in `win-next-lib.log` predate the final pointer guards, video, host
activation and version notice. `win-next-integrated.log` covers 13 library
and 4 binary tests on the next combined input. Neither run establishes app
or visual acceptance.

| Source and reference | Behavior and focused evidence | Remaining risk and next verification |
| --- | --- | --- |
| `fabe2a43` · `components/app-shell/window-layout.ts`, `docs/specs/projects-and-sessions.md` | Store normal bounds relative to the display, Windows maximization, sidebar visibility, both preferred widths and collapsed project groups. The layout test clamps a displaced frame and retains preferred widths and groups. | Exercise DPI and monitor changes, minimization, maximum and restore, split panes and actual group and divider interactions. Linux recenters the window. Check native maximization separately on macOS and Linux. |
| `d4d6f751` · `components/session-timeline/diff-comment-selection.ts`, `components/files-panel/file-tree.tsx` | Mouse drag and Shift navigation capture the displayed excerpt. Refresh cannot retarget that quote. Draft persistence runs before editor dismissal. Pending Git reads mark files and collapsed ancestors. Tests cover reverse selection, deletion anchors, section and UTF-16 limits and recreated files. | Verify scrolling across hunks, refresh during editing, storage refusal, cancellation, large trees, renames and stale workspace changes with a real Session. |
| `48baf458` · `components/session-timeline/chat-syntax.tsx`, `docs/specs/visual-replies.md` | Highlight completed code with bounded tokenization. Complete Mermaid, math and visual fences share a budget across containers. Tests cover nested source ranges, literal copy and oversized blocks. | Compare individual languages, nested rendering, source selection, streaming transitions and unsupported input to beta.1. The tokenizer does not promise identical token classes to the web renderer. |
| `923db5af` · `components/files-panel/pdf-pages.ts` | Track the direction of the text baseline, deduplicate exact repainting and separate ordinary columns. Rotated selection, complete Unicode mappings and columns passed worker tests. | Complex scripts, skew, overlapping artwork and mixed layouts may follow author order. Compare selection and copy on a representative document set, including missing maps and scans. No OCR claim. |
| `5db409e4` · `docs/remote-access.md`, terminal mouse protocol | The isolated VT parser probe in `terminal-modes.log` recognized split mode negotiation. The UI now serializes pointer reports through the interactive terminal input path. The Vim-style negotiation test covers mode changes and Shift selection. Independent QA also identified inactive scroll and post-Shift motion, now guarded in source. | Verify real Vim and tmux, focus changes, drag outside, scrollback, selection and terminal disconnect on an authorized disposable peer. |
| `c58faa2e` · `services/remote`, `apps/remote/transport` | Default builds retain Web Push. The no-default-features gateway requires explicit loopback HTTP and its own private store. Four checks in `win-next-directory-boundary.log` cover real TCP enrollment and proof, failed authorization and origin, disabled push, unmarked data and push data. | Default MSVC build still needs OpenSSL headers and import libraries. The alternate installed Rust 1.99.1 target reached ring but lacks clang (`win-next-wasm.log`). Confirm the supported Wasm chain, full gateway, browser, relay, push, file transfer and revocation together. |
| `e0ee13e2` · `drafts/beta/profile.rs`, `docs/specs/settings-storage.md` | An acceptance-only host stages an isolated store and obtains its real exclusive lock. Publish atomically, retry the same export, validate each grant, retain newer or cleared values and remove the disposable root to roll back. Four tests in `win-next-activation.log` also cover concurrent activation refusal, interruption and no replay. | Only local settings and a disposable per-grant settings view are exercised. Check pairing separation, revocation, conflicting imports, native edits and rollback across actual versions before enabling migration. |
| `dc11bda6` · `real-source/app-updates.ts`, `app/use-app-updates.ts`, `lib/release-notes.ts` | Check caller-supplied release data and exact asset names, recheck the offer and stream to temporary storage. Verify signature and signed version before exposing bytes. The local upgrade notice records the highest installed version and opens bundled history. Tests cover errors, cancellation, byte limits, channel filtering, fenced examples and repeated launches. | No installer, release key or automatic check was activated. Check a real signed package, failed relaunch, interruptions during transfer, rollback and actual notice interactions in isolation. |
| `d72339dc` · `docs/specs/workspace-files.md`, `lib/shortcuts.ts`, `docs/specs/window-close-and-quit.md` | A deliberate Preview starts one isolated host for MP4, M4V, MOV, WebM or OGV within a 32 MiB limit. Read bounded chunks from the original workspace and revision, then use a network-free platform player. Keep a position per live tab. The Changes shortcut and palette share the selection and restore editor focus. The last tab requests a regular window close. Quit also checks parked review text and active composition. | Check larger video delivery before lifting the size limit. Verify real playback, audio handoff, seeking, interrupted reads, closing while playing, codecs and WebKit on other systems. Exercise the confirmation again with IME and both panes. |
| `fc769243` · `components/files-panel/file-browser.tsx`, `docs/specs/editor-links.md` | Linked file ranges retain their endpoints across paging and tab saves. A stale directory cursor reloads the affected branch once and leaves other branches in place. Six tests in `win-next-command-tests.log` cover positions, tab state, changed listings and bounded recovery. | Check files edited during reads, folded siblings, a second consecutive directory change and keyboard focus after Retry. |
| `3cbad1e4`, `fcd094ec` · `components/session-timeline/copy-button.tsx`, `docs/specs/turn-changes.md` | Edit or remove the exact saved draft comment. Preserve repeated excerpts, distinguish a side reply, check the original draft and leave newer contents alone. Copy feedback follows the most recent intent even across repeated clicks. Four comment, three quit and one copy test passed in the same filtered run. | Check a write refusal, a stale edit, repeated copies between blocks, Markdown formatting and screen reader feedback. Compare with the later Mac formatted-copy changes before porting. |
| `e7ea19c5` · `real-source/app-updates.ts` | Read the imported channel in a disposable rehearsal, with priority for the native choice. The driver and subsequent test targets compile this path. | Exercise both channel directions and an explicit native override in a disposable upgrade. Released package activation remains out of scope. |
| `10fe2fbd` · `app/use-session-fork.ts`, `docs/specs/session-fork.md` | Fork an inactive local Session only after a new activity read confirms the original Turn, provider and navigation context. Resolve missing relatives on explicit request. Open a verified archived relative in the existing read-only viewer. Three target and relationship tests and three branch journal tests passed. | Check a delayed response after navigation, active and deleted relatives, archive and restore, and opening a fork from a busy Session with the scripted peer. Bring back remains deferred by the original feature decision. |
| `78691c0d` · `app/composer-flow.ts`, `docs/specs/queued-messages-draft.md` | The queued edit owns Enter. The main draft waits and Stop remains accessible. Reconcile the same known queue after a lost edit response, retain text and Skills once, and warn before a possible resend. Do not mix a queued edit with an earlier unconfirmed send. Two targeted tests cover queue identity, references and files. | Exercise a lost edit receipt while the item moves, a hidden tab, IME, a refusal to save the recovered draft and a lost preceding send. Acceptance of an edit consumes the acknowledged text as in beta.1. |
| `b226d902` · `real-source/settings-source.ts`, `docs/specs/local-error-log.md` | Keep Transcript edits separate from saved values. Merge later field edits in order and retain refused changes. Focus the log reader on open, support bounded keyboard scrolling and restore the trigger on Escape or Close. Two save tests and one keyboard navigation test passed. The preceding three rows share `win-functional-queue-tests.log` (3 library and 8 binary tests). | Check screen readers, repaired logs, stale refresh, a late settings event after a refused edit and concurrent changes from a second window. |
| `d9dae4e3` · `docs/specs/settings-storage.md`, `docs/specs/limit-recovery.md` | Automatic continuation, limit recovery and macOS Keep running have separate pending values. Retry only the chosen setting. Correct an uncertain opt-in without replaying it. After an accepted write with a failed confirmation, refresh the read only. Six tests in `win-continuation-tests.log` include an opt-out before or after the settings event. | Confirm the actual countdown, cancellation, held queues, existing retry arms and macOS Hide vs Quit with a disposable scripted host. No provider work was used to exercise settings. |
| `b2158dbb` · `real-source/settings-source.ts`, `docs/specs/settings-storage.md` | Default permissions, follow-up behavior, idle compaction, file links and editor selections have their own drafts and Retry actions. A later restrictive selection supersedes the unconfirmed elevation. Provider default clears just the permission key. Nine settings tests cover these choices and the preceding receipt cases. | Check a delayed catalog replacement, simultaneous edits, tiny windows, accessibility and the actual default of each provider using a scripted host. Verify title model and first-run controls independently. |
| `2f69ea64` · `docs/specs/workspace-files.md`, `docs/specs/visual-replies.md` | Route all seven workspace audio extensions through the decoder. Inline reply players retain their MP3, WAV and M4A contract. A workspace, path or revision change invalidates the offset. Distinguish a handoff from EOF and refuse late events from an old video. Five media tests and the nine settings tests above passed together in `win-functional-choices-media.log`. | File extensions do not establish decoder support. Try FLAC, Ogg, AAC, Opus and damaged files, a changed recording, audio output switching, seeking and a competing video on each platform. No audio device was exercised. |

### What ran on Windows

Use the driver command above with the case names below. A fresh process and
private store are created for each case. The second launch inside
`panel-video` deliberately shares that case’s private store only.
[Source journeys](../../tests/native-rust/journeys.mjs) define the assertions.
The local index `artifacts/gen-410/windows-functional/index.html` links the
event streams, frames, scripts, binary hashes and checksums by run. It excludes
the user store and the generated profiles. Logs named below are under `target/`.

| Input and case | Observed result | Limit |
| --- | --- | --- |
| Integration before `d72339dc` through `e7ea19c5` · `panel-video` · `win-actions-video.log` | 42 steps, 4 captures, 1 scripted dispatch, then 2 new steps and 1 capture on relaunch. The local MP4 reported metadata. Expansion and Escape retained one preview ID. Closing released the host. The same store reopened at 960 × 700 with a hidden sidebar. A synthetic older installed-version marker advanced. | This build predates the covered-selection correction and import cleanup. The captures omit the WebView child. No assertion about audible playback, real update installation, monitor placement or visual equivalence. |
| `b226d902` · `window-commands` · `win-main-commands.log` | 42 steps, 4 captures, 1 scripted dispatch. The command palette switched Files to Changes and then closed the panel. The last-tab shortcut was blocked during intake. After release the draft had both files. | The earlier build failed on the second palette command at step 29. That failure led to separating the parked tab selection from visibility. Verify Windows system close and macOS hide separately. |
| `b226d902` · `local-log` · `win-main-log.log` | 20 steps, 1 capture, no dispatch. Open focused the reader. Escape and Close returned focus to Open log. | This exercised a private log, without a live provider or forced log damage. |
| `b226d902` · `queue-remove` · `win-main-queue.log` | 105 steps, 8 captures, 1 scripted dispatch. Edit, IME cancellation, Find, saved draft, removal, Stop and navigation passed. | The trace does not model a lost transport receipt. |
| `d9dae4e3` · `settings-retry` · `win-main-settings.log` | 30 steps, 2 captures, no dispatch. A full command lane refused both automatic choices. Retrying continuation saved that setting alone. The limit setting remained uncommitted. Reverting both left both off and no Sessions. | No real interruption or automatic work was scheduled. |
| `2f69ea64` · `settings-retry` and `panel-video` · `win-integrated-settings.log`, `win-integrated-video.log` | The combined driver passed the same 30 and 42 steps plus the two-step relaunch after the retry footer and player handoff changed. The local index distinguishes these manifests with the integrated suffix. | The other three cases above belong to their recorded builds. The checks do not constitute a platform matrix. |

The final Windows driver SHA-256 is
`24baea52c6c0a3ef2326f465d692b4ba9ef9885e031f9a9c7461f8679a79b9ae`.
Its build log is `win-functional-assembled.log`. Each of the 19 code commits
after `8508d74d` passed the staged quick checks. Their selection and output
are in `target/win-next-*-plan.log`, `target/win-next-*-quick.log` and
`artifacts/check/`. The compiler still reports the existing ts-rs attribute
and vendored Wry dead code warnings.

The independent risk checks identified volatile Diff text missing from the
Quit decision, a queued edit that could append to an unconfirmed send,
and a switch locked after loss of its receipt. All three now have source
guards. Focused source rechecks covered the queue and retry changes, including
the later permission choices. The integrated review and visual acceptance
remain outstanding.

## Integration and verification still due

Reconcile the Mac branch, enrollment, packaging and profile activation
before final verification. Keep the Mac changes, the Windows port and the
eventual combined revision distinct. Link each comparison to the exact
builds on both sides.

| Area and reference | Current evidence and risk | Work for the verification session |
| --- | --- | --- |
| Earlier Windows changes through `f41bd835` | The [recovery index](native-rust-windows-recovery.md) records draft choice, archive, card cleanup, keyboard and permission checks separately for each build. A different revision can reopen lost-input, duplicate-send and stale-listing failures. | Compare the same private scenarios with beta.1. Cover launch, reconnect, cancellation, opening and restoring archived Sessions, retry after a failed write and keyboard focus after an asynchronous refresh. |
| Original Mac work at `7a773a41` and `tray-c.diff` | Only a partial history and a test archive were available. The later Mac report covers formatted copy, Undo and 51 Sessions. The report does not establish which changes are present here. | Recover the original commits, outstanding changes and packaging first. Compare overlapping hunks. Recheck the tray dismissal, Restore and stale-height findings, then formatted copy, Undo, paging and platform-specific Quit versus Hide on the integrated tree. |
| Legacy identities, `app/use-remote-devices.ts` and `services/remote/src/devices.rs` | As of `09951aa3` the native client keeps separate device IDs. Beta's `needsJoining` may re-enroll a companion automatically. A conflicting same-role key can be invalidated. | Resolve the enrollment decision before implementing automatic changes. Prove preservation of both active keys, replacement, cancellation, interrupted writes and old device access using a disposable directory. |
| Signed app updates and relaunch, `apps/desktop/src-tauri/src/app_updates.rs` | The checkout can validate supplied releases and show local notes. It has no verified native package or update destination. A beta installer could replace the wrong app. | Reconcile the original build and signing inputs. Connect the verified transfer to the packaged runtime and exercise the once-per-upgrade What's New prompt (`lib/release-notes.ts`, `app/use-app-updates.ts`). Check selection, rejected signatures, interrupted downloads and relaunch with disposable packages. Do not enable the checkout updater. |
| Desktop and browser Remote, `docs/remote-access.md` | Only the private loopback build without Web Push ran here. The default gateway needs MSVC OpenSSL. The installed alternative WebAssembly target could not build ring without clang. The simulated request list cannot create grants. | Use an equipped test host and a private gateway. Check paired desktops, the browser and phone, transfers, push, rekey, offline revocation, stale directory results, stop, import and terminal disconnect. Record the exact service and client revisions. |
| Behavior and appearance, `docs/design/surfaces.md`, `docs/specs/` | Code coverage and a few driver captures leave design, accessibility, IME, platform shortcuts and interaction parity open. | Inventory each state against beta.1 and the approved references. Evaluate whether `erkamyaman/rust-anything` is suitable for comparing **pure TypeScript and Rust behavior**. No installation or evaluation was done here. Run one integrated Neon review when the source is assembled. Record mismatches and owner acceptance separately. |
| Resource use and platforms, GEN-395 and the migration plan | Earlier idle frame observations say nothing about CPU in animated scenes. New PDF extraction adds work inside the preview process. Web helper lifetime, high memory use and repeated work remain risks. | Compare CPU, memory, latency, power and helper lifetime against the pinned beta. Use one revision on macOS, Windows 11, Debian, Ubuntu and Arch. Run endurance at final stabilization. Include cancellation, failed documents and active and hidden windows. |
| Transfer and rollback, migration plan §4 | The acceptance host can publish a disposable store with imported local preferences. A per-grant projection still needs real paired-client validation. No live profile transfer ran. A partial migration can lose drafts or replay work. | Wire the verified transfer into the packaged successor without overwriting newer choices. On disposable profiles rehearse interruption, retry, downgrade and rollback. Check local and per-grant drafts, attachments, comments, skills, identifiers, settings, update channel, history and revoked access. Never open one writable store in both apps. |

No release, installation, profile migration, broad cross-platform acceptance or
second conversation was initiated from this checkpoint.
