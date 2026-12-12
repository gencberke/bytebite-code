> Historical snapshot preserved on 2026-12-12. Original links, assignments,
> permissions and observations refer to their original checkout and date.
> Start with [current status](../status.md) and the [map](../README.md).

# Release 0.1.0 as ByteBite Code

Status: active

The owner asked on 2026-11-21 for a clean repository, a package whose contents
are decided item by item, and version 0.1.0 as the first installable release,
under the name ByteBite Code
([D-58](../decisions.md#d-58-the-app-ships-as-bytebite-code-first-release-010)).
This plan holds the cleanup record, the package contents and the order.
The owner settled the choices on 2026-11-21 (see "Owner's choices" at the end)
and asked for a first-run onboarding before the package. Packaging is
[GEN-28](https://linear.app/gencberke/issue/GEN-28), the rename
[GEN-124](https://linear.app/gencberke/issue/GEN-124), acceptance
[GEN-29](https://linear.app/gencberke/issue/GEN-29). The lead session is the
completion owner.

## Outcome

ByteBite Code 0.1.0 is installed on the owner's Mac from a signed bundle built
from a clean, pushed, tagged `main`. The bundle contains the app, its runtime
launcher and its icon, and nothing that exists for tests, measurement or
design previews. The repository holds nothing that no longer serves a purpose.

## Cleanup

### Done on 2026-11-21

- `main` pushed to `origin` at `0376d84` (221 commits).
- All 40 extra worktrees removed: 34 under `/private/tmp`, four beside the
  repository, two under `.claude/worktrees`. Before removal every uncommitted
  file was compared with the contents in `main`'s history. Drafts whose exact
  content is not there (55 paths in 17 worktrees, earlier versions of files
  that landed) were saved as patches in
  `artifacts/recovery/2026-11-21-worktrees/` with a manifest. The measurement
  worktree's local evidence is kept there too.
- Five local branches deleted. Three were merged or patch-identical to `main`;
  `codex/gen-135` and `codex/gen-136` held an earlier draft of `e6597ee`,
  saved as a patch in the same folder.
- About 4 GB of this project's scratch files in the temporary folder removed.
- Three tracked files nothing uses removed: `scripts/change-manifest.mjs`,
  `scripts/native-smoke.mjs`, `apps/desktop/src/components/ui/toggle.tsx`.
- An audit of every tracked file found no other dead code: every Rust module,
  binary, script, test, fixture and configuration entry is reached.
- Dependencies reinstalled from the lockfile. The checkout's hoisted package
  links pointed into one of the removed worktrees, which broke the UI
  typecheck, and `apps/desktop` carried a stale second package store
  (351 MB). After the reinstall `pnpm check --quick` passes 15 of 15
  (`artifacts/check/2026-11-21T15-38-51.285Z`).

- The 17 remote branches deleted at the owner's word: 14 merged into `main`,
  and three paging checkpoints from 2026-11-14 that `main` rebuilt since,
  saved first as `artifacts/recovery/2026-11-21-remote-branches/r5-paging.bundle`.

### Open on 2026-11-21

| What | Size | Proposal |
| --- | --- | --- |
| `target/` build cache | 43 GB (39 GB debug) | Clear it once the release changes land; it rebuilds |
| `artifacts/native` | 7.4 GB, all from 2026-11-20 and 2026-11-21 | Keep until M1 acceptance: open issues cite these runs. Then delete everything but the acceptance run |
| Other `artifacts/` folders | 1.3 GB | Keep `measure`, `check` and `recovery`; delete the per-topic folders of closed work after acceptance |
| `docs/plans/structure-revision.md` | 859 lines, `active` | Archive when GEN-148 and GEN-187 close; its open items already live in their issues |
| [Paged history delivery brief](../archive/paged-history-brief.md) | Draft for built work at the time | Archived on 2026-11-28; the two paging specs carry the contract |
| `docs/journeys.md` | 2,765 lines, 153 links to evidence that no longer exists | Move to `docs/archive/` as closed history |
| Fixture copy that still says "mock" and shows a made-up `Application Support/Sphyrna` path | a few lines | Fix with the rename |
| `apps/desktop/dist` on disk | 14 MB | It is an acceptance build with test hooks. The package script never reuses it |

## What the package contains

Read from source at `0376d84`. Since then `pnpm package` (`scripts/package.mjs`,
`apps/desktop/src-tauri/tauri.package.conf.json`) builds the bundle and checks
it against this table; the bundle's executable is named `ByteBite Code` and the
launcher sits beside it as an external binary.

| Item | Today | In 0.1.0 |
| --- | --- | --- |
| The app executable | Built; bundling is off (`tauri.conf.json:31`) | Yes, bundled through a packaging-only configuration |
| The runtime launcher | Not in any bundle. The host looks beside its executable (`crates/sphyrna-runtime/src/lib.rs:495`); without it no provider starts | Yes, built in release and staged as an external binary |
| App icon (`AppIcon.icns`, `Assets.car`, icon keys) | Configured for macOS (`tauri.macos.conf.json`) | Yes |
| The app page (`index.html`) | Built | Yes |
| The fixture gallery (`fixtures.html`, every `*.fixture.tsx`) | Built and embedded with the app page (`vite.config.ts:30`) | No. Production builds take the app page only |
| Front-end test hooks (`__SPHYRNA_*`) | Present whenever `VITE_SPHYRNA_ACCEPTANCE` is set, as in today's `dist` | No. The package script clears the variable and fails if the output contains them |
| `acceptance` feature: WebDriver plugin, test-only quit command, scripted providers, `SPHYRNA_*` switches | Not compiled into a default build (`apps/desktop/src-tauri/Cargo.toml:7`) | No. The script passes no features and fails if the binary contains the WebDriver plugin |
| `measure` and `diagnostics` features | Not compiled into a default build | No |
| Scripted and fake providers, contract generator, measure-store tool | Separate binaries; a bundle build does not build them | No |
| Developer tools in the web view | Off in release | Off |
| Third-party notices | Not bundled; the Geist font ships but is not listed in `THIRD_PARTY_NOTICES.md` | Add Geist to the notices. Bundling them is the owner's choice |
| Sandbox, entitlements | None; the app starts provider processes and cannot be sandboxed | None |

The package script checks the result against this table: the bundle's file
list matches an allowlist, the JavaScript contains neither test hooks nor
fixtures, the executable contains no WebDriver plugin, and the signature
verifies.

## The rename

Nothing is installed today. The only store is the development one
(`~/Library/Application Support/dev.sphyrna.desktop`, 264 KB), so no migration
is owed. Names that reach a user's disk are free to change now and costly
after the first install.

| Where the name appears | Examples | Proposal for 0.1.0 |
| --- | --- | --- |
| Seen in the app | Bundle and menu name, window and page title, nine UI texts, five engine and host error texts | ByteBite Code everywhere |
| The app's identity on disk | Bundle identifier and with it the data, cache and preference folders | New identifier; the development run gets its own so the two never share a store |
| System names an installed app leaves | Launcher file name, launchd label `dev.sphyrna.runtime.*`, temporary folder prefixes, hidden Git refs `refs/sphyrna/checkpoints/*` in the user's repositories, the settings key `sphyrna.providerProfiles` | Rename now; later it needs compatibility code for data already written |
| Sent to the provider | Codex client name and title (`crates/sphyrna-codex/src/runtime.rs:140`) | ByteBite Code, version from the build |
| Internal only | Ten crate names, development and test binaries, about 80 `SPHYRNA_*` variables, test names, the repository, about 500 mentions in documents | Keep as the code name for now; GEN-124 stays open for the repository and documents |

Three tests and two fixtures match the old name and change with it
(`tests/native/macos-quit.swift:19`, two app tests, a stored launchd label in
`tests/fixtures/paged-history/submitted-v6.sql`).

## Order

1. **Finish the cleanup** the owner agrees to from the table above.
2. **Rename** (GEN-124): visible texts, identifier, system names, the tests
   that match them. One change, quick check and the affected native cases.
3. **Package path** (GEN-28): a packaging-only Tauri configuration, a package
   script that builds and stages the launcher and runs the checks above,
   production Vite inputs without the gallery, a separate identifier for the
   development run, editor lookup through the discovered path
   (`apps/desktop/src-tauri/src/editor.rs:39`), and version 0.1.0 in its four
   places with the Codex client version taken from the build.
4. **Evidence on that revision** (GEN-148): the full native run and the
   release measurements, with the owner's word (D-48).
5. **Build, sign, install.** Check on the installed app what could not be read
   from source: the store location, provider discovery when started from
   Finder, Quit and window close, folder consent after a rebuild, the layered
   icon, the transparent window, and whether the launcher carries the
   signature.
6. **Acceptance** (GEN-29) in the installed app on both providers, with the
   owner's waiting reviews. Then tag `v0.1.0` and push it, at the owner's
   word.

State on 2026-11-21: steps 1–4 are done. The full native run and the
release measurements on `5b75a44` are recorded in the
[structure revision](structure-revision.md#implementation-review). The package
built from `5b75a44` passed its checks and is installed as
`/Applications/ByteBite Code.app`, not yet launched, so the owner's first
launch opens the first run on an empty store. The installed-app checks of
step 5 and acceptance wait for that launch.

Steps 2 and 3 touch different files and may run side by side; `tests/native`
and `scripts/` have one writer at a time.

## Acceptance and checks

- The bundle passes the package script's checks and matches the contents
  table.
- A person sees "ByteBite Code" wherever the app names itself, and no
  "Sphyrna" in the app or in what it writes to disk, if the owner chooses the
  system rename.
- The installed-app checks of step 5 are recorded on GEN-28.
- Per change: `pnpm check --quick` and the native cases of the changed flow,
  announced first. The full native run needs the owner's word.
- `main` is clean and pushed, and `v0.1.0` points at the revision that was
  installed.

## Owner's choices

Settled on 2026-11-21:

1. Bundle identifier `dev.bytebite.code`; the development run uses
   `dev.bytebite.code.dev` (the base `tauri.conf.json`), the acceptance build
   keeps its own data folder.
2. The rename reaches everything a person or their system sees: visible texts,
   the launcher (`bytebite-code-launcher`), the launchd label
   `dev.bytebite.code.runtime.*`, temporary folders `bytebite-code-*`, the
   hidden Git refs `refs/bytebite-code/checkpoints/*` and the settings key
   `bytebite-code.providerProfiles`. Crates, test variables, the repository and
   the documents keep the code name.
3. The installed app starts like a first install: an empty store, nothing
   preset, no development history.
4. An `.app` only, signed with the owner's own identity.
5. The notices go inside the bundle: the Geist font's license asks for its
   text to travel with the font.
6. The 17 old remote branches are deleted; the three unmerged paging
   checkpoints are kept as a bundle in
   `artifacts/recovery/2026-11-21-remote-branches/`.
7. A first-run onboarding (welcome, provider setup, a few basic settings)
   is designed, approved and connected before the package is built. The
   owner approved the design on 2026-11-21; it is connected and covered by
   the native `first-run` case
   ([GEN-82](https://linear.app/gencberke/issue/GEN-82)).

## Implementation review

- **State:** `not reviewed` as a separate packaging change.
- **Last review:** see the [assembled release review](structure-revision.md#implementation-review)
  for the reviewed source and package evidence.
- **Open findings:** follow [GEN-28](https://linear.app/gencberke/issue/GEN-28)
  for packaging checks and [GEN-29](https://linear.app/gencberke/issue/GEN-29)
  for installed-app acceptance.
