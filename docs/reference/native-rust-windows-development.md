# Windows functional changes after recovery

[GEN-410](https://linear.app/gencberke/issue/GEN-410) · 2026-12-29 ·
[Recovery and build](../plans/native-rust-desktop.md#windows-recovery-point-2026-12-29) ·
[Earlier Windows evidence](native-rust-windows-recovery.md)

Use beta.1 at `8e353f04` as the behavior reference. The component paths
below are relative to `apps/desktop/src`. The recovery commit `85e5ac3c`
contains the Windows test inputs for `8677ebe3`. When the original Mac tree
returns, compare and port only the later local commits. Exclude the recovery
commit itself. The previous evidence index ends at `f41bd835`.

For the next handoff, start with the source inventory and the outstanding
integration dependencies below. The local `artifacts/gen-410/windows-development/port/`
directory groups patches by handoff revision. Its `series.json` lists each
commit in order, its paths and the patch checksum. Compare individual changes
with the original Mac branch and pending work before porting them. Never replay
the series wholesale over newer changes.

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
| Signed app updates and relaunch, `apps/desktop/src-tauri/src/app_updates.rs` | The checkout supports channel storage and local release notes. It has no verified native package or update destination. A beta installer could replace the wrong app. | Reconcile the original build and signing inputs. Complete the native update flow and the once-per-upgrade What's New prompt (`lib/release-notes.ts`, `app/use-app-updates.ts`). Check selection, rejected signatures, interrupted downloads and relaunch with disposable packages. Do not enable the checkout updater. |
| Desktop and browser Remote, `docs/remote-access.md` | The private gateway could not be built on this host without the MSVC OpenSSL development files. The pinned toolchain lacks the web client's WebAssembly target. The simulated request list cannot create grants. | Use an equipped test host and a private gateway. Check paired desktops, the browser and phone, transfers, push, rekey, offline revocation, stale directory results, stop, import and terminal disconnect. Record the exact service and client revisions. |
| Behavior and appearance, `docs/design/surfaces.md`, `docs/specs/` | Code coverage and a few driver captures leave design, accessibility, IME, platform shortcuts and interaction parity open. | Inventory each state against beta.1 and the approved references. Evaluate whether `erkamyaman/rust-anything` is suitable for comparing **pure TypeScript and Rust behavior**. No installation or evaluation was done here. Run one integrated Neon review when the source is assembled. Record mismatches and owner acceptance separately. |
| Resource use and platforms, GEN-395 and the migration plan | Earlier idle frame observations say nothing about CPU in animated scenes. New PDF extraction adds work inside the preview process. Web helper lifetime, high memory use and repeated work remain risks. | Compare CPU, memory, latency, power and helper lifetime against the pinned beta. Use one revision on macOS, Windows 11, Debian, Ubuntu and Arch. Run endurance at final stabilization. Include cancellation, failed documents and active and hidden windows. |
| Transfer and rollback, migration plan §4 | The isolated importer archives preferences (`apps/native/src/drafts/beta/profile.rs`). Reading an archived value does not activate it. No live profile transfer ran. A partial migration can lose drafts or replay work. | Wire the verified transfer into the packaged successor without overwriting newer choices. On disposable profiles rehearse interruption, retry, downgrade and rollback. Check local and per-grant drafts, attachments, comments, skills, identifiers, settings, update channel, history and revoked access. Never open one writable store in both apps. |

No release, installation, profile migration, broad cross-platform acceptance or
second conversation was initiated from this checkpoint.
