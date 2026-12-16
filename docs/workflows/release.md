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
| macOS | `pnpm package` builds and signs `target/release/bundle/macos/ByteBite Code.app` on the Mac. Use `pnpm package --identity "<name>"` when needed. | Inspect the checks in `artifacts/package/<run>/package.json`. For public downloads, prepare and verify the final signed, notarized distribution on a clean Mac. |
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
is a separate decision. ByteBite Code has no in-app self-updater.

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
