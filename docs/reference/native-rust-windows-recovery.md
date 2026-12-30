# Native Rust desktop on Windows, 2026-12-29

[GEN-410](https://linear.app/gencberke/issue/GEN-410) ·
[Recovery inputs and build command](../plans/native-rust-desktop.md#windows-recovery-point-2026-12-29)

This checkpoint describes the local `gen-410-windows-recovery` branch. It
starts with the recovered Windows test inputs at `85e5ac3c`. The original
Mac branch remains the source for its history, packaging and later changes.
All new commits stay local. Keep the recovery commit out of any later port
to the Mac branch. The installed app and its profiles were outside these runs.

## Behavior in the Windows candidate

- **Draft choices** (`9d1aa1bb`). Automatic account selection waits for an
  empty, visible new draft and a closed picker. A user-selected permission
  stays with the chosen account. A full command queue leaves the draft usable. A
  definite rejection retires only that automatic attempt. A mismatched or
  missing receipt keeps the send guard. An unavailable model picker gives
  Escape a rendered focus target.
- **Archive** (`a5e300f2`). Choosing Open while offline keeps the archive
  and selection in Settings. An accepted Restore removes the matching
  archive entry, even across
  a subscription gap. A later archive of the same Session survives a late
  receipt. The event batch or replacement snapshot refreshes the visible rows.
  Changes in the active Session count and command receipts no longer
  trigger competing reads.
- **Card profiles** (`2e519667`). On Windows the desktop and standalone
  page probe finish pending private card cleanup after the message loop.
  All cards share a five-second deadline. The browser wait is at most three seconds.
  An unconfirmed browser exit still leaves that directory alone.
- **Keyboard navigation** (`d16cf712` and `9aae09a3`). The Files tree
  combines characters typed less than 600 ms apart. Repeating an initial
  cycles through matches. Each inspector tab has a stable focus handle.
  Arrow keys move focus, Alt+Shift+Left or Right reorders the focused
  tab and Enter selects it. A held Delete cannot close the next tab.
  Palette actions use canonical Unicode decomposition and highlight
  the original label, including combining marks.
- **Remote access** (`7ddcc1fa`). New incoming and outgoing choices start
  with Read only. The beta starts with the offered scopes for an incoming
  request. This branch keeps the recovered client's narrower default.
  Operate is required for Import and for separate consent to manage
  Sessions. Turning Operate off clears both. On an existing device, change
  the management permission and choose Save or Cancel. Incomplete choices
  expire with their request, grant or account. Asking for a change on an
  existing connection starts with the previous scopes. Stop waiting hides
  the comparison locally and leaves the decision with the host. Stop access
  requires a separate confirmation. Turning connections off can preempt a
  pending request. The device controls wait for a fresh status reading.
- **Interrupted approvals** (`464af36a` and `0cb29616`). After a lost approval reply the
  host reports that the outcome is uncertain. Deny withdraws a matching
  pending local approval before it waits for a directory lease or sync.
  An existing grant stays in place. If the directory already confirmed that
  exact grant, the host points the user to Stop access. After a failed
  save the denial remains effective in memory and the next denial or
  directory refresh retries the write. A permission increase waiting on
  sync cannot commit across Disable.
- **Offline withdrawal** (`63bac4ca`). Settings includes local incoming grants
  even without a listing from the directory. These rows have no connection
  route. They can only lose permissions. A local Stop access takes effect
  immediately. The directory still has to acknowledge the removal. If the
  local write fails, Retry saving persists the current restrictions. The
  failed card action never needs to be replayed. A restart before saving
  can still restore the previous on-disk state.
- **Interrupted permission changes** (`4bdea842` and `d75903c4`). Stop managing
  sessions cuts the permission before writing the profile. Enabling
  management requires a successful write. A failed Disable also leaves a
  retry available. Quit warns about a pending or unsaved access change,
  including after Settings closes. A later attempt requires a new decision.
  Hiding the window on macOS keeps the app running. Cancel Quit and choose
  Retry saving in Remote access before restarting. Force quit and explicit
  discard can still lose the restriction.
- **Queued permission increases** (`d75903c4`). A queued request to
  enable the host, resume connections, approve a device or add management
  rights records the current connection generation before the worker
  starts. Disable invalidates older requests even if their first poll
  comes later. The initial fix rejected an increase if the host lock
  was busy. The next change removes that false rejection.
- **Current device permissions** (`720c8ad7`). Increasing an existing
  grant to allow Session management requires an online host and its
  current listing of the exact client key without suspension. The beta
  offers the choice on an Operate grant even while the host is off.
  This candidate is deliberately stricter. The client list alone cannot
  confer the permission. A local withdrawal remains available with
  connections off. The host reads its generation without a lock, takes one
  state lock for a withdrawal and retries directory removals after a failed
  profile save even when the next snapshot is identical.

## Local evidence

Run one case at a time after the [release driver build](../plans/native-rust-desktop.md#windows-recovery-point-2026-12-29).
Each case may take focus. The harness copies the binaries into a temporary
directory, uses a fresh store and a scripted provider, and checks outgoing
work. Use only the acceptance driver for these commands.

```powershell
node tests/native-rust/flow.mjs --bin target/release --case initial-provider-model
node tests/native-rust/flow.mjs --bin target/release --case panel-workspace-keys
node tests/native-rust/flow.mjs --bin target/release --case remote-offline-grant
node tests/native-rust/flow.mjs --bin target/release --case remote-offline-write-error
```

| Windows input | Evidence and limits |
| --- | --- |
| `85e5ac3c` | The recovery run passed 27 history tests, six quick checks and `tail-reply` (104 steps, six captures, one dispatch). These were not repeated for keyboard changes. |
| Before fixes | `initial-provider-checkout` failed on the recovery driver. With observation and queue controls added to that baseline, the picker switched accounts, congestion blocked the draft, a manual permission was lost, offline Open left Settings and archive refresh read three prefixes instead of two. The first picker fix also exposed a separate Escape focus failure. |
| `2e519667`, driver SHA-256 prefix `2ae73fb6e84b` | 22 focused Rust tests and 12 journeys passed (233 steps, 32 captures, 11 scripted turns). Six `initial-provider` cases cover automatic selection, typing, checkout, model, permissions and a busy queue. `archive-refresh`, `archive-offline`, `archive-restore-offline` and `activity-archive` cover archive transitions. `live-card` exited with an active browser and no private profile left behind. `idle-composer` painted zero extra frames during a five-second sample, then accepted input. |
| Windows page probe at `2e519667` | Eight stages passed through isolation, visibility and release. No TCP connections, UDP datagrams or leftover private profile were observed. This does not prove cleanup after a forced kill. |
| `d16cf712`, driver SHA-256 prefix `d25b9b6ac6c9` | 11 focused Rust tests and three journeys passed (65 steps, eight captures, two scripted turns). `palette-accents` opened General with `>gěneral`, which returned no action on `2e519667`. `panel-workspace-keys` opened `bravo.txt` with `br`, moved an inactive tab and followed two closes. `panel-button-keys` isolated the nested close control. |
| Remote logic | 20 native tests covered pairing decisions, account state, device access and navigation. Four host and peer permission tests passed. A late directory receipt reproduced the stored-consent problem. Two persistence checks passed after withdrawal. Three more checks covered an offline denial followed by Disable, startup and delayed revocation. These used temporary data. |
| `7ddcc1fa`, driver SHA-256 prefix `7030b9189870` | With the five panel review fixes in `9aae09a3`, two keyboard cases passed (63 steps, six captures, two scripted turns). The panel journey injects a held Delete before closing another tab and checks focus on the tab opened with Enter from file search. A separate seven-step observation of a disabled host with one saved grant showed only “Device list unavailable”. The screenshot and saved sample are in `before/remote-offline-grant/`. |
| `0cb29616` | Four focused host checks include a refused disk write followed by a successful retry and an old permission increase after Disable. The host tests use temporary storage and in-memory state. They do not simulate a live directory lock. |
| Offline withdrawal during development | Five focused tests included missing inventory, a changed grant and the two directions on one computer. On driver `0d46e5b97232`, the device became visible, withdrawal and cancellation worked, and the saved grant was removed. Escape failed after the last button disappeared. The next build moved focus to Settings before replacing a card. |
| `0cb29616`, retry handling | Six related checks passed, including failed saves for both Deny and Stop access. After retry and reload only the intended device had lost access. |
| `63bac4ca`, driver SHA-256 prefix `3167c3ddff87` | `remote-offline-grant` and `remote-offline-write-error` passed (72 steps, nine captures, zero provider dispatches). Both kept connections off, withdrew management, canceled a removal, revoked the device and returned to the editor with Escape. The second case blocked atomic replacement of only the sample profile. Retry saving persisted the removal after the obstacle was cleared. Each saved profile had zero grants and exactly one pending server revocation. |
| Before the additional permission checks | On `63bac4ca` a failed Disable followed by a retry still allowed automatic restore from disk. A separate test showed a queued management increase could run after Disable if it had never been polled. The expanded driver case stopped at step 17 because management stayed enabled when the write failed. The saved sample is in `controls-before/remote-offline-write-error/`. |
| `4bdea842` and `d75903c4` | 11 focused host and peer checks, then four write-failure checks after the warning change. The queued increase failed the regression test before the dispatch fix. It passed in 16 native account and access checks. Two desktop tests covered loss warnings and the scope of Quit confirmation. |
| `d75903c4`, driver SHA-256 prefix `c5ab16ff428a` | `remote-offline-write-error` passed (57 steps, six captures, zero dispatches). Two separate failures blocked the writes for management and device access. Each restriction held immediately, including after closing Settings. Each retry removed the need for a Quit prompt. The driver queried the real Quit risk collector. It did not open or press a system dialog. |
| After the last review | Before the fixes, an unchanged directory failed to persist an earlier removal and a stale host left the management form able to authorize an increase. The regression logs are `directory-removal-before.log` and `stale-listing-before.log`. |
| `720c8ad7` and `f41bd835`, driver SHA-256 prefix `212d4e3d2d74` | 12 host and peer checks passed. The first client run still listed the disconnected host’s old devices. After limiting that fallback to a live host, 11 client checks passed, including both grant directions. The two offline cases passed (91 steps, ten captures, zero dispatches). Each saved profile matched the expected public sample with all grants removed and exactly one revocation queued. The bytes were identical before and after shutdown. The write-error case also closed and reopened Settings while the retry was pending. |

Open `artifacts/gen-410/windows-recovery/index.html` in the Windows worktree
for images and raw events. Across six builds, 22 successful runs cover
17 distinct cases, 581 steps, 71 captures and 15 scripted dispatches.
Only the final two runs used `f41bd835`. The adjacent `index.json` records
the exact binary hashes. Both files stay local. Earlier runs are in `before`,
`intermediate`, `after`, `follow-up` and the permission folders below.
Each case records binary hashes, steps, events, scripted traffic and captures.

Build and focused test logs are in `target/`, including `focused-integrated.log` and
`windows-page-probe.log`. See `navigation-focused.log`, `consent-final.log`,
`remote-grant-tests.log` and the `denial-*.log` files for the earlier permission checks.
Earlier follow-up logs are `host-decision-races.log`, `offline-consent-tests.log`
and `host-restriction-retry.log`. Two earlier driver builds are recorded in
`retry-access-driver.log` and `restrictions-driver.log`. The quick checks
are in `artifacts/check/`.
The permission regressions use `disable-write-before.log`,
`controls-write-after.log`, `restrictions-final.log`,
`queue-guard-before.log`, `queue-guard-after.log` and `quit-access.log`.
The expanded write-error runs are under `controls-before` and `controls-after`.
The last review fixes use `directory-removal-after.log`, `host-listing-final.log`
and `live-listing-driver.log`, with app evidence under `host-listing`.

Two animated-scene attempts lost foreground activity and did not yield
valid CPU comparisons. The idle frame count cannot stand in for CPU.

## Review follow-up

The [plan](../plans/native-rust-desktop.md#implementation-review) records
the latest implementation review. Gemini Neon XHigh task
`41892395-47c6-4b5a-b671-f64a12461dab` reviewed `d16cf712` and found
five keyboard issues. The next review (`e54c97ca-6380-4b57-adac-77b31fe3d597`)
confirmed the keyboard corrections and flagged Remote issues on the 13
files that became `7ddcc1fa` (`target/remote-and-panel.json`, SHA-256
prefix `833b657034b9`).

The host records a failed local write and checks
the connection generation before a delayed increase. Settings warns when
Disable overtakes a permission change. It retires the previous comparison
before sending a new request, explains a still-pending request, and keeps
unavailable actions visible during unrelated work. Scope warnings share
the row inset. Returning to a window with an active background read redraws
the account controls.

Independent risk QA by ByteBite Code task `cf7bf634-299f-4708-bc42-9fe3e9981b77`
(Claude Opus, 2026-12-29) covered the 12-file draft on `7ddcc1fa` recorded
in `target/offline-withdrawal.json` (SHA-256 prefix `a4da5a0ee7ba`).
It found that a failed revocation lost the path to retry. The retry button
and disk-fault case came after that review.

A follow-up by the same reviewer (task
`99fe3f06-be3b-4b6e-a6e1-b3a561bc5d21`) covered the initial Disable and
management changes in progress on top of `63bac4ca`. The reviewer had file
access only and could not check the Git revision. Two stale messages were
identified. The host
now derives the warning from the pending write, and a fresh read retires
the old warning even when a directory refresh saved the change. That
review also noted the missing Quit warning and the possibility of reversed
worker start order. The queued-increase test reproduced the latter.

The final Neon review checked 15 file hashes before the Settings
close-and-reopen steps were added to the Windows journey. It found five
more issues. The fixes in `720c8ad7` and `f41bd835` were checked
locally and still need independent review on the integrated tree.
The Windows launcher requires a visible application for the offline
permission cases. The macOS launcher rejects background mode for them.
The Linux script compares the saved profile checked by the driver with
the one left on disk after shutdown. Its shell syntax was checked locally.
No visual match or owner acceptance has been recorded for these changes.

## Coverage limits

A full loopback phone check needs the private directory server and the
matching web client. The offline Windows gateway build stopped at
`openssl-sys` because the MSVC OpenSSL headers and libraries were unavailable
(`target/remote-directory-build.log`). The pinned Rust toolchain also lacks
the web client's WebAssembly target. No tools were installed. The local
checks leave incoming and outgoing pairing between two running devices,
binding replacement, push and the real network race open. At `f41bd835` the native
request card appeared only on the account page. The later
[functional inventory](native-rust-windows-development.md) describes the
window prompt and its separate verification limits.

## Reconcile with the Mac tree

The last available Mac review covered `7a773a41` with `tray-c.diff`.
The Windows snapshot predates the new sidebar archive tray. Its Settings
path and older sidebar popover only cover part of the same behavior.

1. Compare the original branch and pending worktrees with the local commits
   above. Port the differences only. Check for newer account selection and
   archive refresh fixes before applying any overlapping hunks.
2. In the Mac tray, validate Open and dismissal before clearing Settings,
   Extensions or Find. Require successful dismissal for Restore. Invalidate
   cached list heights when inline errors or row identities change. Exercise
   read-only Open, Restore, Undo and the 51-Session boundary together.
3. Reconcile keyboard navigation in Session menus and formatted answer
   copying with the later Mac work. Keep the Mac-only results separate from
   the recovered inputs. Preserve the later packaging and measurement code.
4. Verify one integrated revision on macOS, Windows 11, Debian, Ubuntu and
   Arch. Compare animated idle CPU with beta on matched hardware. Check
   visual parity, recovery and rollback with disposable data before any
   replacement. Advanced Remote and push evidence remains open. The
   24-hour endurance exercise is tracked separately.
