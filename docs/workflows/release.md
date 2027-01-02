# Releasing ByteBite Code

The signed workflows below package the Tauri desktop in `apps/desktop`.
The [Rust candidate](../platforms.md#rust-desktop-candidate) on `rust`
uses a separate test identity and manual updates. Its `0.5.0` version
does not select a release channel. Before replacing the public app,
complete [upgrade, rollback and acceptance](../plans/native-rust-desktop.md#7-prove-upgrades-and-obtain-acceptance)
and verify the release workflow builds the approved executable.

Maintain [three desktop platforms](platform-maintenance.md). The signed
Stable and Beta workflows package macOS arm64, Windows x64 and Linux x86_64
(Debian, Ubuntu and Arch). [Local packages](../platforms.md#local-linux-packages)
and development builds use manual updates.

**Start a signed release from macOS or Windows.** Both channels require an explicit
request. Ordinary pushes never start a release. Only **Publish release** after
review makes a draft visible to users.

| Version format | Channel | GitHub release | Who gets the update |
| --- | --- | --- | --- |
| `X.Y.Z-beta.N` (`N >= 1`) | `beta` | Prerelease | Beta users |
| `X.Y.Z` | `stable` | Full release | Stable and Beta users |

Beta and Stable progress independently. For example, while Stable stays on
`0.2.22`, Beta can iterate through `0.2.23-beta.1`, `0.2.23-beta.2`, and so on
without inflating the Stable version. When ready to update Stable to Beta's
current state, run `pnpm release stable` to prepare `0.2.23` and build a fresh
Stable draft. In SemVer, `0.2.23 > 0.2.23-beta.N > 0.2.22`, so both Stable and
Beta users upgrade cleanly, and new Stable installs keep the Stable default
channel. Changing the prerelease checkbox on an old Beta release is not used.

## Authority and pending reviews

A request to **publish** a named channel and candidate includes its necessary
push, workflow dispatch and publication once checks and decisions are complete.
Do not ask twice for the same scope. A preparation request alone permits
local preparation. Push or dispatch only if authorized, and stop at the draft
unless publication is explicit. Pause on a failed check, changed scope or
new risk. Focused CI, installation, live usage, credentials, deleting a draft
and public replies each need their own authority.

Match the candidate diff to [pending owner decisions](tracking.md#issues-with-visible-ui).
Beta may ship before final visual acceptance. Before Stable, show only affected
open reviews with the build, what to try, comparable images when relevant
and the exact decision. Hold Stable for unresolved choices. A single answer
may cover an explicit list. Record the scope and leave missing technical proof
open. Publishing a version never accepts unrelated work.

## What's New

Before preparing a release, run the preparation dry run to learn the next
version. Commit `apps/desktop/releases/<version>.md` with the user-facing
changes since the prior build. Use short Markdown headings and bullets.
The draft and offline history use this file. Keep downloads, platform caveats
and installation steps below `### Install or update` on GitHub. The app
displays only the preceding text and never loads external media or links.

## Manual release checklist

Use a clean `main` synced with GitHub, an authenticated GitHub CLI with
write access, and the usual development tools (including the Cargo dependencies
for the offline lock refresh). Review changes and target gaps since each
[platform baseline](platform-maintenance.md#catch-up-before-a-release) first.

1. Preview with `pnpm release:prepare stable` or `pnpm release:prepare beta`.
2. With push approval, run **`pnpm release:prepare stable --push`** (or
   `beta --push`). It stages only the version files, checks and commits them,
   pushes and requests a draft for that exact commit. No local signing keys
   or second machine are needed. If interrupted, inspect the local diff,
   commit, remote main, Actions runs and drafts before retrying. If already
   pushed but never dispatched, use **Run workflow** for that commit.
3. Wait for **all** [Actions jobs](https://github.com/gencberke/bytebite-code/actions/workflows/desktop-release.yml).
   The macOS and Windows jobs run the non-window checks and updater selection
   tests separately from packaging. Linux tests update selection and installation in a parallel job.
   Once checks and packages pass, verification downloads the twelve
   files and checks the channel, commit, hashes, pinned update keys and signed
   versions. A draft may exist even if a check failed. Hold it on any failure.
4. On the candidate commit, `pnpm release:verify --draft` repeats the download
   check if needed. Complete the [remaining package checks](#verify-each-package),
   review notes and confirm [authority and decisions](#authority-and-pending-reviews).
5. After [publication](#publish-and-record), run `pnpm release:verify --public`
   from the same commit. It checks the anonymous app catalog, tag and downloads.
   Test **Update & restart** on an older signed installation of each OS.
   On a first release a signed earlier Beta can receive Stable. A local-only
   install needs a one-time manual install. Record the before/after versions,
   channel, restart and retained history. Download checks do not exercise installation.

### Individual steps for a custom version

1. [Select the candidate](#select-the-candidate). Run `pnpm release beta` or
   `pnpm release stable` (with an optional `patch`, `minor`, `major` or explicit
   base version) to update all version files and `Cargo.lock`, check the diff,
   run `pnpm check --quick`, commit and—with owner approval—push to `main`.
2. [Run the workflow](#prepare-a-draft-with-github-actions). The workflow derives
   the channel from the version (`-beta.N` → Beta, `X.Y.Z` → Stable) and builds
   Apple silicon, Windows x64 and Linux x86_64 into a draft.
   Full checks are the default. When the owner requests targeted verification
   after local testing, dispatch with `-f candidate=<full-main-sha> -F focused=true`.
   Record local coverage and omissions. The focused jobs check platform boundaries,
   the Windows worktree cancellation regression, desktop updates and applicable
   Mac relaunch and preview tests. All package launches and signed download
   verification still run. Wait for all selected jobs before publishing.
3. [Verify each package](#verify-each-package) against the same commit.
   **Stop here** when preparing a preview for review.
4. [Publish the reviewed draft](#publish-and-record) only with owner approval.
   Confirm delivery from an installed release build.

The [first public preview decision](../decisions.md#d-84-bytebite-code-and-the-public-preview)
requires Windows readiness and owner approval. Private Mac builds can continue
while Windows work is pending.

## Select the candidate

1. Choose the audience and target list. Record whether each target will
   ship, be deferred or remain experimental. Run the
   [platform catch-up](platform-maintenance.md#catch-up-before-a-release)
   for the targets in scope. If only Windows fails, hold its package.
   A release promised for multiple platforms waits for all of them or an explicit
   change of scope. A shared defect holds every affected package.
2. Check [Releases](https://github.com/gencberke/bytebite-code/releases)
   including drafts, [tags](https://github.com/gencberke/bytebite-code/tags)
   and versions already given to testers.
   Run `pnpm release beta` (or `pnpm release beta minor` / `pnpm release beta 0.3.0`)
   for a Beta prerelease (`X.Y.Z-beta.N`), or `pnpm release stable` (which
   promotes a current `X.Y.Z-beta.N` to `X.Y.Z`, or bumps the patch from a
   Stable version). Add `--dry-run` to preview first. The command keeps
   [Cargo.toml](../../Cargo.toml), [desktop package.json](../../apps/desktop/package.json),
   [tauri.conf.json](../../apps/desktop/src-tauri/tauri.conf.json) and
   [Cargo.lock](../../Cargo.lock) in sync. The tag will be `v<version>`.
   Stage the version files and lockfile together, review the diff, run
   `pnpm check --quick` and commit. Check the displayed version and app identity.
3. Record the exact commit after the version change. Build from a clean
   checkout on each target, locally or on an approved CI runner. Confirm
   `git rev-parse HEAD` matches the candidate and `git status --porcelain`
   is empty. Install dependencies
   with `pnpm install --frozen-lockfile`. Keep the pin in
   [rust-toolchain.toml](../../rust-toolchain.toml).
4. Use the same candidate for all selected targets. After any source fix,
   rebuild the packages from the new commit and repeat affected checks.
   Record the commit even for local builds that share a version number.

## Prepare a draft with GitHub Actions

The [workflow](../../.github/workflows/desktop-release.yml) requires public
`gencberke/bytebite-code` and the current remote `main` tip. It uses standard
hosted runners and uploads directly to the draft without Actions artifact
storage. Keep the public-only guard and standard runners.

After the draft is reserved, [full checks](../../scripts/release-checks.mjs)
run alongside packaging. Engine tests use three macOS and five Windows
jobs. Each builds the same regular test targets, lists their cases and
runs its share serially. The first shard also runs measurement targets and
doc tests. Windows runs UI component tests separately. macOS keeps them
with the other checks to leave a runner available for packaging.
Retry only failed jobs on the same commit. Every shard and Linux update job
must pass before final verification.

Checks and packaging keep separate caches of compiled Rust dependencies
across version bumps. Engine shards share one cache per platform with
the first shard as its only writer. Each cache requires the same OS, architecture, hosted image,
toolchain, build profile and local Wry patch. The [dependency key](../../scripts/release-cache.mjs)
tracks the manifest inputs and locked graph. A partial hit reuses external
crates from that runner family. Cargo checks fingerprints and rebuilds changed
inputs under the lockfile. The new graph gets its own key. Development and
signed builds share only external dependencies. Each job reports the cache
state and the build or check time in its summary. After checks or upload, exclude local and patched crates
before saving Cargo dependencies. No release bundle, installer or signing
key belongs in the cache. A miss builds from scratch. A cache hit never
skips package creation, launch checks or download verification. If results
suggest a stale cache, select **Rebuild Rust dependencies** (`-F cold=true`) on a fresh draft
before proceeding. This bypasses cache reads and writes on all platforms.

1. Review the commit, dependencies and build scripts before granting a signing
   job access to the [signing keys](#signing-keys). Confirm the local and
   remote commit IDs match. Unpushed changes will be missing.

   ```sh
   git rev-parse HEAD
   git ls-remote origin refs/heads/main
   ```

2. Open [Actions → Prepare desktop release](https://github.com/gencberke/bytebite-code/actions/workflows/desktop-release.yml).
   Choose **Run workflow**, branch **main**, and confirm once. The workflow
   reads the synced desktop version, derives `beta` (`X.Y.Z-beta.N`) or `stable`
   (`X.Y.Z`), reserves a draft and builds all three targets. It never bumps the
   version, publishes the release or requires a separate tag push.
3. Wait for the draft, checks, package and verification jobs to pass. Open the draft in
   [Releases](https://github.com/gencberke/bytebite-code/releases). Compare
   the candidate SHA with the workflow run and the intended commit. For a
   read-only check from an authenticated terminal, substitute the actual tag.

   ```sh
   gh release view v<version> -R gencberke/bytebite-code \
     --json tagName,targetCommitish,isDraft,isPrerelease,assets \
     --jq '{tagName,targetCommitish,isDraft,isPrerelease,files:[.assets[].name]}'
   ```

A failed job can leave a partial draft. If no files from that job were
uploaded and the failure was transient, retry the failed job. Otherwise
inspect the draft before retrying. Never mix commits, overwrite published
files or publish a partial draft. If the source or channel changed, prepare
a new candidate. Discard an obsolete draft only with approval.

## Verify each package

Expect twelve files for four packages on three platforms. Each package
needs its signature and checksum file. Append `.sig` for Mac, Windows and
Debian. Append `.updater.sig` for Arch to keep pacman’s OpenPGP namespace
separate. Keep the exact filenames.

| Target | Installer or update | Checksums |
| --- | --- | --- |
| Apple silicon | `ByteBite-Code-macos-arm64.app.tar.gz` | `SHA256SUMS-aarch64-apple-darwin` |
| Windows x64 | `ByteBite-Code-windows-x64-setup.exe` | `SHA256SUMS-x86_64-pc-windows-msvc` |
| Debian / Ubuntu x86_64 | `ByteBite-Code-linux-x64.deb` | `SHA256SUMS-x86_64-unknown-linux-gnu` |
| Arch x86_64 | `ByteBite-Code-linux-x64.pkg.tar.zst` | `SHA256SUMS-x86_64-unknown-linux-gnu-arch` |

The workflow checks package contents. Record these additional checks separately.

- The standard preparation command dispatches full non-window checks
  (`pnpm check --quick --all`). Use those per-target results once. If the owner
  requests [focused verification](#individual-steps-for-a-custom-version),
  map matching local evidence to the exact candidate, platform and affected
  risks before dispatch. Record omissions. If coverage is insufficient, use the
  standard route. Packaging, signed downloads and installed upgrades each
  prove different things. [Catch-up](platform-maintenance.md#catch-up-before-a-release)
  still applies.
- With installation authorized, use disposable data to test a clean install
  and an upgrade from the last version shipped on that platform. Verify
  start, provider discovery, a scripted session, Stop, quit, restart and
  recovery of history, settings and attachments. Test changed native flows
  on that OS. Follow the [test rules](../../AGENTS.md#core-rules) for
  windows, full runs and live providers.
- For a [store migration](../specs/durable-history.md), test a copy of the
  previous store and a failed upgrade. Preserve the original. Record the
  old and new schema versions and whether the old app can read the new store.
- Check the final download's version, architecture, signature and bundled
  files. Verify SHA-256 for both the downloaded package and its signature
  against the corresponding checksum file. Confirm the updater accepts the
  signed version and rejects a modified download. Check channel retention,
  history and relaunch. A draft is invisible to the public updater, so record
  any use of a test feed and repeat the live check after publication.

For a skipped target, say which version users should stay on and keep its
open issues for the next catch-up. If the target has never shipped, mark it
as experimental and omit the download.

## Publish and record

Use the existing release issue or delivery record for the following evidence.
Keep private paths and logs out of public notes.

| Version and candidate SHA | OS and CPU | Last verified SHA | Checks and known gaps | Artifact and SHA-256 | Decision |
| --- | --- | --- | --- | --- | --- |
| Fill per target | Include OS version | Carry forward if skipped | Include upgrade result | Omit for a skipped build | Ship or defer |

Push, tag, install or publish only with the [owner's authorization](../working-agreement.md#git).

1. Edit the verified draft. Confirm `v<version>` targets the tested commit.
   Keep **Set as a pre-release** checked for Beta and clear for Stable.
   If the channel is wrong, rebuild for the intended channel.
2. Check that the draft starts with the bundled changes for this version.
   Append a `### Install or update` heading, supported systems, [installation and update steps](#signed-app-updates),
   known limitations and omitted platforms.
   Mention possible Gatekeeper or SmartScreen prompts. The preview uses
   ad-hoc macOS signing and lacks Windows Authenticode.
3. With approval, choose **Publish release** on that draft. Confirm the
   release and files are accessible without signing in. Verify the published
   tag points to the tested commit.
4. From an older signed installation on each target, check the expected
   channel offer and refusal while work is active. Confirm **Update & restart**
   succeeds when idle. Switching back to Stable must never downgrade.
   Record results and any gaps in the release issue.
5. Update **Try** on included open reviews with the available channel and
   build. Close only explicitly accepted and verified items. Follow the
   [public reports](tracking.md#from-github-to-release) through delivery.
   Record a pending reply when posting is not authorized.

## Signed app updates

The desktop reads the latest 100 public GitHub Releases without credentials.
Keep a current release for each supported target and channel in this window.
Users with a local-only build install a signed distribution package once.
On macOS extract the archive and move the app to Applications. On Windows
quit the app and run the installer. On Debian 13 or Ubuntu 24.04 and newer,
quit and run `sudo apt install ./ByteBite-Code-linux-x64.deb`. On Arch Linux
run `sudo pacman -U ./ByteBite-Code-linux-x64.pkg.tar.zst`. System updates
require a graphical polkit agent and `pkexec`. The updater authenticates the
final package bytes and version before invoking the owning package manager.
See [Linux updates](../platforms.md#signed-linux-updates) for restrictions.

**Settings → General → App updates** selects the channel. The app checks at
launch and every six hours. Users can also check manually in the updates
menu. **Update & restart** downloads and installs the app. Provider updates
run separately. See [app behavior](../specs/provider-checks.md#desktop-app-updates).

## Signing keys

Restrict repository write access. Each platform uses a permanent Tauri key
across both channels. The workflow reads the private key and adjacent `.pub`
file from GitHub Actions Secrets as `UPDATER_MACOS_KEY` and
`UPDATER_MACOS_PUBLIC_KEY`, `UPDATER_WINDOWS_KEY` and
`UPDATER_WINDOWS_PUBLIC_KEY`, or `UPDATER_LINUX_KEY` and `UPDATER_LINUX_PUBLIC_KEY`. These automated keys have no passphrase.
Keep originals in owner-only storage with an encrypted offline backup.
Losing a key can require users to reinstall manually.

Only for a new target, generate a key once with
`pnpm --dir apps/desktop tauri signer generate -w <absolute-key-path>` outside
the checkout. Never commit or upload private keys as assets. The updater
signature is independent of Apple signing, notarization and Authenticode.

## Build by target

| Target | Available today | Before distribution |
| --- | --- | --- |
| macOS | `pnpm package` builds and signs `target/release/bundle/macos/ByteBite Code.app` on the Mac. Use `pnpm package --identity "<name>"` when needed. | Inspect the checks in `artifacts/package/<run>/package.json`. The free preview uses `--identity -` for ad-hoc signing. Verify first launch on a clean Mac and disclose Gatekeeper warnings. Developer ID signing and notarization are separate. |
| Windows 11 x64 | Experimental unsigned per-user NSIS installer from `pnpm package`. | Resolve signing, test clean installation, upgrade and removal, and verify the WebView2 bootstrapper on Windows. |
| Linux x86_64 | Signed Debian and Arch packages from the same verified binaries. | Check dependency resolution, the installed desktop and launcher, update authorization and restart. |

The [packaging script](../../scripts/package.mjs) checks the license, notices,
absence of acceptance hooks, metadata and signatures. Reject a dirty build
even if it only warns.

On Windows, run from the x64 MSVC host. Check the installer and `SHA256SUMS`
in `target/release/bundle/nsis/` against `artifacts/package/<run>/package.json`.
The Start menu shortcut launches `ByteBite Code.exe` directly. Windows uses
Job Objects for provider processes and ships no macOS launcher. Verify that
the shortcut has the `dev.bytebite.code` identity, notification clicks open
the right Session and Quit clears notifications. Check a standard user can
install without elevation. Installing without WebView2 needs a network
connection for the bootstrapper.

A successful development build or cross-check does not produce a release.
Keep signing credentials on approved machines and out of logs and artifacts.

### Local alternative to Actions

Plain `pnpm package` creates a local-only build. To prepare update assets
locally, use the same clean candidate on each target. Set
`TAURI_SIGNING_PRIVATE_KEY` to the absolute key file path and supply
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD` through a secure environment.
Run `pnpm package --channel beta` or `pnpm package --channel stable`.
For Linux, install `pacman-package-manager`, `makepkg`, `libarchive-tools`,
`fakeroot` and `zstd` on the Ubuntu builder. The signed Linux command builds
both formats from one checked Debian payload and verifies each before signing.
Remove signing variables afterwards.

Create one draft targeting the verified commit and attach the files from
`artifacts/updates/<version>/<channel>/<triple>/` for each approved target.
Follow the same [verification](#verify-each-package) and
[publication](#publish-and-record) steps.

## Hotfix and recovery

If a release fails, follow the [user recovery steps](../../README.md#give-feedback), flag the affected download and stop its rollout. Identify
the last working artifact and the installed schema. Offer an earlier build
only when it can read the current store safely. Otherwise preserve the data
and prepare a forward fix. Restoring a backup can discard newer work and
requires an explicit recovery decision.

Fix the cause on the shared line, add a regression check and repeat the
affected target checks. Use a fresh patch version and tag for changed
binaries. Keep published tags and files immutable. A platform that skipped
a version resumes from its own recorded baseline.

## Download a development build without a version bump

On GitHub open **Actions → Download desktop development builds → Run workflow**
on main. Open the run and download the macOS arm64, Windows x64 or Linux x64 artifact
while signed in (14 days). Extract the zip. Check BUILD.txt and SHA256SUMS
against the run summary. The commit identifies the build even when two
downloads show the same version. On Mac unpack the inner tarball to preserve
the app bundle. Windows uses the per-user setup executable. Linux provides a Debian package.

These are manual test downloads with the regular app identity and data store.
Quit the existing app first and back up its store before trying schema changes.
Use an isolated OS account to keep test data separate. macOS uses ad hoc
signing and Windows has no publisher signature. OS protections may block a
download. These builds have no in-app updates. Reinstall a signed release to
return to Stable or Beta after checking schema compatibility. The workflow
runs package checks, creates no release or tag and uses no release secrets.
