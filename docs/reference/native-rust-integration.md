# Native desktop integration, 30 December 2026

[Active plan](../plans/native-rust-desktop.md) ·
[Windows recovery](native-rust-windows-recovery.md) ·
[Windows development](native-rust-windows-development.md) ·
[GEN-410](https://linear.app/gencberke/issue/GEN-410)

## Inputs and decisions

The Mac base is `17ca32ce`, including menu work in `7a773a41`.
The verified 20-file archive patch became `385fd187` (tree `ccc5b69f`).
Both recovery bundles use beta.1 `8e353f04` as their prerequisite.
Exclude `85e5ac3c`, a synthetic copy of 1,029 inputs already in the Mac
history. The table follows the 54 remaining entries of `series.json`.
Repeated destination hashes group one change with its tests or a correction.

The import retained the Mac build and test routes. It kept the local
archive tray and Settings on one paged list, preserved Mac menu focus,
retained keyboard controls in the file panel and saved sidebar choices
alongside window geometry. The original Windows notes describe their
own test inputs. The seven-step plan stays current. At import completion
152 of 172 changed Windows paths matched its tip exactly. The 20 overlapping
paths retained Mac-specific behavior or documentation.

## Combined checks

Mac arm64, private release driver `7a65a2ebcf6e`, tree `b3e60a0ac83e`.
Executable SHA-256 `017793a677dc79e1f58d1d692f0a281d63b3d7c312b5beca23fd09abeaca352c`. The same source tree and
executables ran 14 focused journeys before the commits were separated and
11 on the clean revision. The checks use disposable stores and scripted
peers. See the GEN-410 record for host-local results and timing.

- `archive-restore-race` restored and archived the same Session in a second
  writer before releasing the first Restore. The original build incorrectly
  restored the replacement. The guarded build kept it archived with one
  provider Turn. Engine coverage includes repeated wall-clock times.
- `archive-tray` exercised copy during a subscription gap, retained Undo,
  focus and the unsent draft. `archive-restore-offline` exercised an already
  confirmed local action while notifications were disconnected.
- `offline-followup` and `offline-stop` checked the intended Turn, saved
  composer and scripted peer calls. A pre-admission hold does not establish
  post-admission receipt behavior. That is a separate client boundary check.
- `panel-workspace-keys` reopened a 1104 × 740 window with the sidebar
  closed. Selecting the same Session brought back the panel and file
  without another send. Menu keys, a linked worktree, account changes,
  offline permission withdrawal and pairing focus also ran.
- The Remote fixes cover a lost pairing reply, multiple client keys and
  recovery from failed permission writes. Live accounts and push delivery
  remain unverified.

These Mac driver checks leave visual matching, physical input, other
platforms, production services and owner acceptance open.

## Windows change ledger

| Order | Windows | Integrated | Change |
| ---: | --- | --- | --- |
| 1 | `9d1aa1bb` | `de29ec3d` | Protect draft choices during automatic account selection |
| 2 | `a5e300f2` | `de29ec3d` | Keep archived sessions consistent across connection gaps |
| 3 | `2e519667` | `cce39027` | Drain owned Windows card profiles before desktop exit |
| 4 | `d16cf712` | `75a7baa1` | Keep keyboard focus through file and panel navigation |
| 5 | `9aae09a3` | `75a7baa1` | Keep panel keyboard actions on the intended tab |
| 6 | `464af36a` | `3bbd7820` | Withdraw pending pairing consent before waiting for sync |
| 7 | `7ddcc1fa` | `27429999` | Bind Remote access decisions to the displayed device and grant |
| 8 | `0cb29616` | `ae4fa0d5` | Keep failed Remote revocations available for retry |
| 9 | `63bac4ca` | `ae4fa0d5` | Let owners withdraw saved Remote access offline |
| 10 | `4bdea842` | `70a0d79f` | Apply Remote restrictions before saving permission changes |
| 11 | `d75903c4` | `70a0d79f` | Warn before quitting with unsaved Remote permissions |
| 12 | `720c8ad7` | `9585dedb` | Require current host membership for Remote management |
| 13 | `f41bd835` | `9585dedb` | Check saved Remote permissions across driver shutdown |
| 14 | `c74370da` | `8bc670a6` | Record GEN-410 Windows recovery and verification gaps |
| 15 | `d0bc1e92` | `6a706391` | Publish verified pairing requests and retire forgotten routes |
| 16 | `36d7e05b` | `fd8f4521` | Search the workspace and wrap source and diff rows |
| 17 | `e1f03154` | `cfbb6871` | Filter installed extensions and resume provider sign-in |
| 18 | `93900b46` | `2513c53d` | Review pairing requests and manage remote devices |
| 19 | `f705b96a` | `2513c53d` | Exercise pairing focus and workspace file controls |
| 20 | `a5bc0e8a` | `6704658c` | Select PDF text within bounded page previews |
| 21 | `1cec6659` | `3caca525` | Isolate expanded previews and restore shortened files |
| 22 | `be4782e3` | `3caca525` | Exercise expanded preview input isolation |
| 23 | `d2078ff4` | `3caca525` | Check modal state only after the window root is mounted |
| 24 | `2a22663e` | `559af5f6` | Focus the pairing explanation before any device control |
| 25 | `954656d0` | `559af5f6` | Check the unsent new session draft after pairing |
| 26 | `76fb9c78` | `6dd0a1f7` | Refresh local worktree branches in Activity |
| 27 | `1f384abb` | `6dd0a1f7` | Exercise Activity with a temporary linked checkout |
| 28 | `09951aa3` | `6723ebc4` | Preserve sidebar choices while earlier saves are pending |
| 29 | `8508d74d` | `ef64bd6e` | Map Windows Rust functionality to evidence and open work |
| 30 | `fabe2a43` | `0fdcc5aa` | Restore the native window and project panel preferences |
| 31 | `d4d6f751` | `c179eded` | Preserve selected patch excerpts and show Git changes in Files |
| 32 | `48baf458` | `73b53719` | Color completed code and render visuals inside Markdown containers |
| 33 | `923db5af` | `1077b2eb` | Follow PDF text direction and columns during selection |
| 34 | `5db409e4` | `54d144a3` | Honor negotiated terminal mouse modes and local selection |
| 35 | `c58faa2e` | `3532ee6e` | Isolate a loopback gateway build without Web Push |
| 36 | `e0ee13e2` | `156c02e4` | Rehearse preference activation in a disposable native profile |
| 37 | `dc11bda6` | `36930c7b` | Verify offered packages offline and announce installed versions |
| 38 | `d72339dc` | `2d759a11` | Keep video playback and panel commands usable across transitions |
| 39 | `fc769243` | `f45176f6` | Restore file ranges and recover stale directory pages |
| 40 | `3cbad1e4` | `7977b772` | Edit saved passage and review notes without losing newer drafts |
| 41 | `fcd094ec` | `7977b772` | Keep copy feedback tied to the requested passage |
| 42 | `e7ea19c5` | `a9303397` | Read the imported channel in isolated profile rehearsals |
| 43 | `10fe2fbd` | `3a60297c` | Verify inactive fork targets and open archived relatives |
| 44 | `78691c0d` | `3ee374a1` | Recover unsaved queue edits without resubmitting a draft |
| 45 | `b226d902` | `2c2b57ea` | Retain Transcript edits and restore focus after reading logs |
| 46 | `d9dae4e3` | `29a9d6ed` | Keep automatic work choices reversible after a lost receipt |
| 47 | `b2158dbb` | `3189e766` | Keep setting retries scoped to the selected value |
| 48 | `2f69ea64` | `2f707f91` | Resume checked recordings without reviving retired players |
| 49 | `af772086` | `d0642d8f` | Record Windows port evidence and remaining acceptance work |
| 50 | `77e017d6` | `907dc63e` | Report browser launch failures during Google sign-in |
| 51 | `2a2039e6` | `23e1cae0` | Preserve valid notification targets across reconnects |
| 52 | `eb3e5821` | `cdee766d` | Restore the owning window and respect focused editor shortcuts |
| 53 | `ca6ae9f8` | `cfce3d71` | Prepare isolated builds and matching desktop inputs |
| 54 | `3287105d` | `0cf2475c` | Prepare the cross-platform comparison handoff |
