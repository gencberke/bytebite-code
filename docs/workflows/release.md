# Releasing ByteBite Code

One release uses one version and one source commit. Each OS and CPU gets
its own verified artifact. A Windows backlog can wait while macOS development
and private macOS releases continue. The [first public preview decision](../decisions.md#d-84-bytebite-code-and-the-public-preview)
still requires Windows readiness and owner approval.

## Select the candidate

1. Choose the audience and target list. Record whether each target will
   ship, be deferred or remain experimental. Run the
   [platform catch-up](platform-maintenance.md#catch-up-before-a-release)
   for the targets in scope. If only Windows fails, hold its package.
   A release promised for both platforms waits for both or an explicit
   change of scope. A shared defect holds every affected package.
2. Choose the next unused version. Use a patch increment for a corrective
   release and a minor increment for a new feature series. Keep
   [Cargo.toml](../../Cargo.toml), [desktop package.json](../../apps/desktop/package.json)
   and [tauri.conf.json](../../apps/desktop/src-tauri/tauri.conf.json) in sync.
   Include the resulting lockfile changes. Check the user-visible version
   and preserve the installed app identity.
3. Record the exact commit after the version change. Build from a clean
   checkout on each target, locally or on an approved CI runner. Confirm `git rev-parse HEAD` matches the
   candidate and `git status --porcelain` is empty. Install dependencies
   with `pnpm install --frozen-lockfile`. Keep the pin in
   [rust-toolchain.toml](../../rust-toolchain.toml).
4. Use the same candidate for all selected targets. After any source fix,
   rebuild the packages from the new commit and repeat affected checks.
   Record the commit even for local builds that share a version number.

## Build by target

| Target | Available today | Before distribution |
| --- | --- | --- |
| macOS | `pnpm package` builds and signs `target/release/bundle/macos/ByteBite Code.app` on the Mac. Use `pnpm package --identity "<name>"` when needed. | Inspect the checks in `artifacts/package/<run>/package.json`. The free preview uses `--identity -` for ad-hoc signing. Verify first launch on a clean Mac and disclose Gatekeeper warnings. Developer ID signing and notarization are separate. |
| Windows 11 x64 | Experimental unsigned per-user NSIS installer from `pnpm package`. | Resolve signing, test clean installation, upgrade and removal, and verify the WebView2 bootstrapper on Windows. |
| Linux | No release target yet. | Select supported distributions and architectures, verify runtime dependencies and test the chosen package on each supported target. |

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

## Verify each package

- Run `pnpm check --quick --all` on the candidate for each selected target.
  Reuse matching [catch-up evidence](platform-maintenance.md#catch-up-before-a-release).
  Record any omitted suites and cover the affected release behavior explicitly.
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
  files. Compute SHA-256 over the exact files users receive after signing
  and packaging. Verify the digests against `SHA256SUMS`.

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
For an approved GitHub release, point `vX.Y.Z` at the verified commit.
Attach the verified packages and `SHA256SUMS` to one release. List supported
systems, changes since each target's previous build, upgrade steps, known
limitations and omitted platforms. Verify the downloads. Repository visibility
is a separate decision.

## Signed app updates

The desktop reads public GitHub Releases from `gencberke/bytebite-code`.
No Actions, site, API token in the client or developer tools on the user's
machine are required. Until the repository and releases are public, an
anonymous check cannot see private releases. Existing builds without this
updater need a one-time manual upgrade. See [app behavior](../specs/provider-checks.md#desktop-app-updates).

1. Reuse the existing signing key for each target. For a new target only,
   generate a Tauri signing key once with `pnpm --dir apps/desktop tauri signer generate -w <absolute-key-path>`.
   Use a private directory outside the repo. Back up the key, its adjacent
   `.pub` file and any password securely. Use the same key for both channels
   of that target on every release. Losing it requires manual reinstallation.
   Use separate keys per target. Never share a private key through Git or a
   release. This signature is independent of Apple signing and notarization
   and Windows Authenticode.
2. Allocate a unique increasing numeric version even for a beta. For example,
   use 0.2.22 for a preview and 0.2.23 for the next stable. Never reuse a
   version. Build from the same clean commit on each target. Set
   `TAURI_SIGNING_PRIVATE_KEY` to the absolute key file path and supply
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` through a secure environment.
   Run `pnpm package --channel beta` or `pnpm package --channel stable`.
   Plain `pnpm package` stays local-only. Remove signing variables afterwards.
3. Check the resulting files under `artifacts/updates/<version>/<channel>/<triple>/`.
   The macOS app archive or Windows installer doubles as the update. Preserve
   each filename, its adjacent `.sig` and target checksum file. Confirm a clean
   first install and an upgrade from an earlier signed build on disposable
   data. Check relaunch, history, channel retention and a tampered download.
4. After approval create a draft GitHub Release at the verified `vX.Y.Z` tag.
   Attach the staged files for every approved target. Mark Beta as a GitHub
   prerelease and Stable as a full release. Check the flag before publishing.
   The catalog scans the latest 100 releases. Keep the current stable and
   beta for each supported target in this window. Never replace signed assets
   in place. Withdraw a bad release and ship a higher fixed version.

After publication verify an anonymous check and download. Confirm the
[app update](../specs/provider-checks.md#desktop-app-updates) on each target,
including a busy refusal and switching back to Stable without a downgrade.

## Prepare a draft with GitHub Actions

The [desktop release workflow](../../.github/workflows/desktop-release.yml)
runs only from public `gencberke/bytebite-code` on `main`. It uses standard
hosted runners without artifact storage or caching. Keep it disabled for
private repositories even when a private account has included minutes.

1. Review the exact commit, version, dependencies, build scripts and checks
   above before running a signing job. Restrict repository write access.
   Each platform uses a permanent signing key from GitHub Actions Secrets.
   Store the Tauri key file and adjacent public file as `UPDATER_MACOS_KEY`
   and `UPDATER_MACOS_PUBLIC_KEY`, or `UPDATER_WINDOWS_KEY` and
   `UPDATER_WINDOWS_PUBLIC_KEY`. These automated keys have no passphrase.
   Keep the originals in owner-only storage with an encrypted offline backup.
2. Choose Actions → Prepare desktop release → Run workflow on main. Choose
   beta or stable. The workflow prepares a draft for that commit, compiles
   on Apple silicon and Windows x64, and uploads the checked packages directly
   to the draft. It never publishes. The Apple preview uses an ad-hoc signature
   and Windows has no Authenticode signature. Warn testers about OS prompts.
3. Verify both jobs and all six assets. A failed job can leave a partial
   draft. Retry only the failed job after resolving transient failures. For
   source changes, discard the unpublished draft before a fresh run. Never
   publish a partial draft. Replace the placeholder notes and follow the
   verification and approval steps above.

## Hotfix and recovery

If a release fails, flag the affected download and stop its rollout. Identify
the last working artifact and the installed schema. Offer an earlier build
only when it can read the current store safely. Otherwise preserve the data
and prepare a forward fix. Restoring a backup can discard newer work and
requires an explicit recovery decision.

Fix the cause on the shared line, add a regression check and repeat the
affected target checks. Use a fresh patch version and tag for changed
binaries. Keep published tags and files immutable. A platform that skipped
a version resumes from its own recorded baseline.
