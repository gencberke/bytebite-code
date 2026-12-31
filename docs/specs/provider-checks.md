# Passive provider checks

Status: agreed

## Purpose

Report whether a configured provider can be used without sending a conversation prompt. Keep results tied to the instance checked.

Built-in and named Codex and Claude
instances check at startup and on relevant settings changes, with explanations
and Retry.

Sources:
[D-39](../decisions.md#d-39-m1-mock-coverage-and-owner-refinements), the
[Codex spec](codex.md), [provider registry](provider-registry.md), and the
[J01 research dossier](../reference/journey-j01-providers-findings.md).
Upstream reference: T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`,
studied from source.

## Startup and results

After the host opens the engine, it starts one passive check for every registered
instance whose current adapter declares that setup is required. Other instances
remain explicitly unchecked; no check is invented for an unsupported adapter.
A prior explicit check or valid workspace configuration is not repeated by the
startup trigger. A check has an instance ID, provider name, the adapter's declared
capabilities, whether it is required, checking state, current availability and an
error. A separate, transient last-successful catalog contains its version and
models. Both are scoped to that instance; a fresh application run starts with no
catalog. Availability checks are triggered by startup, settings changes or an
explicit retry. When the window regains focus, the desktop rechecks each
checkable instance that cannot start work (not installed, signed out, failed or a
blocked version), at most once every ten seconds, so an account signed in or
installed from a terminal turns ready without pressing Check (GEN-245). Provider lists keep instance order as results arrive. Installer
release lookups use their own schedule and preference.

Ready describes the passive checks. Model access is established on a
request. A confirmed Claude authentication failure on a root prompt
withdraws that account's availability and leaves its last catalog stale.
The same Turn cannot replace a newer check. Show Authentication failed,
Check again and Sign in. Returning focus alone does not clear this result:
the CLI can still report an active login. A new explicit check, sign-in
or restart can establish passive readiness again without repeating a prompt.

Without a workspace, OpenCode checks reuse the usage reader’s neutral directory
so that OpenCode registers at most one project across checks and restarts.
Other providers use a fresh disposable directory. The engine
removes it after the provider runtime exits and leaves the workspace draft empty.
If the host crashes, runtime recovery can reap the process but does not yet track
or remove that disposable check directory.
Switching the New session draft between providers or valid workspaces reuses the
cached instance check instead of spawning a fresh CLI inspection; explicit
`RecheckProvider`, startup and provider-profile edits refresh the check, while
turn admission preflight verifies workspace and provider compatibility on send.
A draft that switches to an instance, or moves to another folder, while that
instance's check runs waits for that check and takes its answer when it
settles; its folder is read again off the engine lock first, and a folder that
no longer exists answers "Choose an existing workspace directory" instead.
A provider check cannot make an invalid workspace valid. Startup waits for
owned-runtime recovery before launching checks. A failed store or failed recovery
is explained instead of silently starting unowned work.
For the Codex passive path, the version probe and app-server use the same chosen
or disposable directory. The probe runs in an owned runtime with a durable recovery
record; cancellation, supersession, timeout and application shutdown reap its
descendants before cleanup is acknowledged. Restart recovery uses the same record
after a host crash. Version output remains bounded and a nonzero exit is failure.

`RecheckProvider` is an instance-scoped retry and invalidation seam. It rejects
unknown instances and adapters without a passive check; duplicate command IDs do
not start another check. Checks for one instance do not change another's results.
The latest check supersedes an older one; a late completion cannot replace newer
state. Cancelled checks remain owned until their cleanup has finished, including
during shutdown. Running Turns keep their bound provider and selection. If a
Turn observes a different provider version while its instance's check is in
flight, that older check cannot present its catalog as current.

The direct and queued admission paths also check the version, in the selected
workspace and using the owned runtime and durable recovery record. They reuse a
version already read in this app run while the program is the same: the same
resolved path and provider home, and a file unchanged in identity, size and
times. Only a native program that is itself the harness qualifies; a script,
shim or version-manager dispatcher can start another release without changing, so
it is probed on every send. A failed probe is never kept. A failed launch or
initialization of any runtime, a passive check, an explicit recheck and an
update's verification all probe again. A native CLI that stopped working without
its file changing therefore fails when the Turn launches it, as a failed Turn
with its message preserved, and the next send probes. A failed first-send probe is
refused; a failed queued probe leaves the head queued and pauses dispatch. After
confirmed cleanup, a completed probe failure for an otherwise valid explicit
follow-up is recorded as a failed Turn with its message preserved; it does not
start or resume provider work. This includes a timed-out probe after cleanup.
Cancellation, failed cleanup or recovery, storage failure and stale setup refuse
the follow-up without a Turn. A blocked release is refused before storing a
message. An obsolete queued
admission stays owned until cleanup completes, and shutdown waits for it. Timeout
and crash use the same cleanup and recovery boundary as a passive check. When a
fresh preflight or current Turn reports a changed version, a passive check
refreshes that instance and replaces the old catalog. A stale result cannot
overwrite a newer generation. If the check fails, the reason and a retry appear.
Provisionally, a failed refresh, checking state or version invalidation retains
the last-successful catalog for display as stale. A successful, current check
replaces it. The retained catalog never establishes current availability, account
access or model selection, and is never used to admit work. Existing follow-up
preflight rules remain unchanged. Keeping the catalog rather than clearing it
remains an owner choice (PC-08); it is not persisted and makes no claim about
identity across runs.

## Version compatibility

ByteBite Code uses the range behavior of T3 Code, compared at `bbdc7dc`
([D-54](../decisions.md#d-54-provider-versions-follow-t3-code)).
The app ships the ranges with the adapters. The owner chose ByteBite Code's tested
releases as the floors: Codex 0.167.0 and Claude Code 2.1.311.

| Version | Result |
| --- | --- |
| Stable release at or above the floor | Supported. Work proceeds with the provider's available capabilities. |
| Stable release below the floor | Work proceeds. Settings describes the older release and the minimum to install. A composer warning can be dismissed for this instance and version until the app restarts. |
| Development build or version outside the release format | Unknown. Work proceeds silently under the normal protocol checks. |
| Release in a known-broken range | Refuse before accepting a message and keep the composer draft or queued message. Explain which version to install. No production range is marked broken yet. |

There is no confirmation to send or resume. The adapters still verify the
provider protocol, account, selected settings and capabilities as applicable.
The version is checked before each Turn, by a probe unless the same unchanged
native program was [already read](#startup-and-results). When the last selected
executable has moved, an installed provider searches again using the same discovery policy.
A configured explicit executable continues to use its configured path.

On Windows, discovery continues past a broken npm shim to the next usable
installation. It also checks the Windows profile when HOME differs, WinGet
links, and the per-user Codex and Antigravity native directories. The first
launch error is retained if no candidate works.

## Provider PATH on macOS

The ordinary desktop host starts one background login-shell PATH lookup per app
process. This runs independently of the provider checks. Codex and Claude use
the result for both executable discovery and the PATH of provider processes
and their child tools. This also applies when a provider instance sets an
explicit executable. Provider profiles retain their own configuration home.

The login shell's absolute PATH entries lead, then inherited entries, then
standard user and system locations. Duplicates keep their first position. The
host reads only PATH and leaves its own environment unchanged. The probe tries
the preferred shell, the account shell and the system zsh in that order, and
may try the launchd PATH within the same five-second budget. An unsuccessful,
incompatible, overlong or timed-out probe leaves the inherited and standard
locations available. It does not report a provider error by itself.

The acceptance host uses the controlled test environment without starting the
login shell.

## Safety boundary and limitations

The Codex adapter's existing passive path checks the executable version, initializes
its app-server, and reads account status, policy and model catalog. It does not send
thread-start, turn-start, login, hook or MCP requests. Scripted process tests verify
the messages sent and cleanup; they do not prove what an installed CLI does
internally. There is no live provider call, installation, sign-in or global config
change in this slice. Claude uses owned `--version` and `auth status --json` probes, then safe-mode
`initialize` with no tools or session persistence. When the signed-in
organization's terminal model cache is missing or expired, the check allows
up to two seconds for Claude to refresh it. A fresh cache triggers one more
passive initialize request with a two-second limit. A failed retry preserves
the first result. Only CLI responses supply models and efforts.
Deterministic adapter checks
are distinct from installed-CLI evidence; live service sign-in is not proven by
a local auth report. The real provider Settings source maps both Codex and
Claude checks, and the host registers the `claude` instance beside `default`.

The ordinary desktop host supports named profiles. Committing an add or a
configuration edit triggers a check for that instance. A successful
[sign-in](provider-registry.md#signing-in-from-the-app) rechecks the instance
and refreshes the New Session draft if it still uses that instance. The check
validates the draft folder and keeps the selected model and effort as on Retry.
Until the sign-in finishes, including cleanup after Cancel, the same account
cannot start another sign-in or be edited or removed. Cancel gives the
provider two seconds to finish before stopping its sign-in task. The account
stays locked until its owned jobs have finished cleanup. An unexpected stop
allows retry after cleanup. If a job remains recorded after cleanup fails,
the app asks for a restart and keeps the profile protected for recovery.
Quit cancels sign-ins and waits for cleanup within the same two-second grace
as slash menu reads, then aborts and awaits any remaining jobs.

Removing a profile retires its binding, fences outstanding checks and clears
the old check row. A running
Turn keeps its adapter. An admission already checking an edited binding
revalidates its revision before it can start. Other instances keep their
checks. A profile edit that selects a different driver
or configuration directory starts with an empty catalog. See the
[registry](provider-registry.md) for the Session and restart rules.

## Settings presentation

The shared provider source supplies check results to Settings for both drivers
and their named profiles. The real connection applies provider-check updates
under its existing snapshot/event sequence and reconnect fences. Settings exposes actual checking,
ready, older, incompatible and failed results with retry. Errors show their
actual explanation.
On first run and in Settings, a successful OpenCode check says “Models listed”. The CLI can list
free models without a sign-in. Access to the chosen model is checked when
the user sends a message.
A result not yet checked is labelled Not checked. The [typed check failure](provider-registry.md)
distinguishes a missing executable, a signed-out account, rejected authentication,
an invalid workspace and other failures. The first two have their own labels.
Other errors show their reason under Check failed. A failed row can retry its own
check; the Providers header rechecks the checkable instances.

The result for the provider instance determines the version and its warning.
The last-successful catalog is labelled stale and cannot supply a usable selection.
In the model picker, previewing an unavailable account shows its reason
without changing the selected account. Choosing the selected account again,
or the previewed account recovering or disappearing, ends that preview.
A saved Session shows only its own provider mark. The picker still names
the account when several accounts use the same provider.
Capabilities come from the adapter; plan support comes from its work-mode catalog.
Named-profile creation, editing and removal use the same check projection.
The launch Check action validates an edited or unconfirmed workspace and
rechecks the chosen provider when the workspace is already confirmed. A saved
Session can configure its next model and options through the engine. Provider
success does not validate an invalid workspace.

The [GEN-16 result](https://linear.app/gencberke/issue/GEN-16) records the
scripted native profile lifecycle. The
[GEN-17 result](https://linear.app/gencberke/issue/GEN-17) records startup
checks for named profiles, a scripted named Claude sign-in failure and Retry,
and installed Codex and Claude passive and workspace-readiness checks without
model prompts. Those installed checks cover readiness. The installed daily
workflow has its own acceptance scope in
[GEN-29](https://linear.app/gencberke/issue/GEN-29).
The [earlier default Codex slice](../journeys.md#r5-j01-automatic-provider-state)
records the initial native flow and independent reviews.

## Desktop app updates

Settings → General → App updates selects Stable or Beta. The provider updates
popover offers an independent app release check above a divider. A distribution
build checks on launch and every six hours. Manual refresh and channel
changes check immediately. Automatic provider preferences, CLI scans and
Update all do not affect this path. Only Update & restart may fetch a package.
A private build without a release key reports that a release build is needed.

The host reads the public GitHub Releases catalog without credentials and
chooses the greatest newer SemVer release with both target assets. Stable
accepts only non-prerelease `X.Y.Z` versions. Beta accepts both `X.Y.Z-beta.N`
prereleases and full `X.Y.Z` releases, so Beta and Stable can progress
independently and a promoted Stable `X.Y.Z` cleanly upgrades both tracks. Save
the channel locally, including before restart, so a newer stable binary does not
opt a Beta user out. Switching back to Stable waits for a newer stable version.
An unreachable catalog is a failed check, never a claim that the app is current.

What's New in the popover opens the selected offer's notes or, without an
offer, the installed version. Settings → General → View changelog always
expands the installed version. Include bundled history offline. Treat remote
Markdown as read-only text without navigation or media. The upgrade notice
opens installed notes and can be dismissed. Distribution builds remember
the highest version seen locally. Skip first launch and downgrades. For the
first upgrade from older builds a saved update channel indicates a prior
installation. See [release notes](../workflows/release.md#whats-new).

Recheck the offer on install. Verify the signature and signed version before
closing admission. Refuse restart for active work, sign-in, worktree creation
or provider installation, including work started during download. Take the
[normal Quit path](window-close-and-quit.md), release history ownership and
install only after clean shutdown. On failure before shutdown allow another
check. After shutdown report a failed handoff and let the user reopen.
On Linux the recognized installation selects a Debian or Arch archive
and its matching updater signature. Respect package ownership and polkit.
Use the same idle shutdown and relaunch checks for both formats.
See [distribution](../workflows/release.md#signed-app-updates).

## Provider installation

Only an explicit **Install** on first run or in Settings starts installation.
The engine requires a missing CLI and automatic discovery. It refuses a
custom executable path and a second installation of the same provider.
The adapter selects a fixed vendor installer for Claude Code, Codex or
Antigravity. OpenCode uses the official npm package and needs npm.
No command text or URL is accepted from the UI. Installers run as owned
processes with closed input, a five-minute limit and the same lock as updates.
Cancel and Quit stop the job. A successful or cancelled installation rechecks
the provider and other missing instances of the same kind. A failed attempt
offers Try again and the official guide. A copied manual command remains up to
the user to run.

## Provider updates

In Settings → Providers, **Check all** runs readiness checks for eligible
instances. **Check again** retries just that row. Signed-out Claude Code and
Codex accounts offer sign-in. Antigravity uses its terminal sign-in flow. A stale catalog stays available behind its model count.

The ordinary check discovers the installed executable and its version. An
independent update check then resolves ownership from that executable and
checks its package manager or vendor release channel. If account inspection
or model listing fails after reading the CLI version, the update scan can
still check that installation. The provider remains unavailable for work.
Without a catalog the check provides no executable path, so the scan reads
the version of the executable the installer resolved before comparing releases.
Checks default to on and
can be disabled in Providers. Successful release lookups and unchanged
installer ownership, including manual-only installations, are reused for
15 minutes, expiring on both monotonic and wall-clock time so system sleep
does not extend stale results. A failed release lookup retries after one
minute, then doubles the delay up to 15 minutes while the executable stays
unchanged. Offline or malformed answers
produce no update availability. The engine has no network client for this
feature.

The status bar always offers Provider updates. Opening the popover does
no work. Its Refresh button sends `refreshProviderUpdates` once, bypassing
the lookup cache even with automatic checks off. Profiles sharing one CLI share
one lookup per scan, found or not. Refresh compares the release with the
version of the exact executable it resolved, read again, so a CLI switched or
replaced since the last readiness check is not paired with that check's
version. An unreadable version leaves no offer. The first automatic scan
after a readiness check may reuse its version for that same executable when
its file metadata is unchanged.
Later scheduled scans read it again, including after replacement at the
same path. Between scans, the 60-second poller and a throttled window-focus
check (10-second floor) inspect each checked executable's file metadata and
moving launcher symlink off the engine lock without spawning probes or
network lookups when unchanged. When a scan (automatic, focus or manual
Refresh) discovers a changed CLI version or moved executable—or when a file
change is observed with automatic release checks disabled, without contacting
release registries—the engine retires idle old-version attachments, clears
the adapter's cached executable and automatically refreshes that instance's
readiness check and model catalog (guarded against recheck loops, without
disturbing a completed Refresh state). Refresh changes no preference
and starts no installer. The ongoing scan is shared across repeated requests.
`ProviderUpdates.checkState` distinguishes checking, a completed scan and
unavailable results. A missing version for a required check or a failed
lookup leaves the scan incomplete, even if other installations are current.
A dot marks available releases. During a scan,
Update all waits for the whole list. A later readiness check invalidates
obsolete manual offers when an installation changes or disappears.

- Homebrew requires a matching keg or cask (including `claude-code@latest`,
  `anomalyco/tap/opencode` and `anomalyco/tap/opencode-v2`) and a brew
  executable which reports that prefix as its own. It reads `brew info
  --json=v2` with auto-update disabled to identify the owning formula or cask.
  For `homebrew/core`
  and `homebrew/cask`, each uncached lookup checks the exact package and tap
  against the [Homebrew JSON API](https://formulae.brew.sh/docs/api/).
  A failed lookup leaves the scan incomplete even if local metadata reports
  the installed version. For `anomalyco/tap/opencode` and
  `anomalyco/tap/opencode-v2`, read only the
  literal version in the tap’s published formula without executing its code.
  Other taps keep their own `brew info` result.
  For Antigravity, compare the CLI version without the cask’s numeric build ID.
  The action uses `brew upgrade`
  with the matching type and fresh metadata revalidation
  (`HOMEBREW_NO_AUTO_UPDATE=""`, `HOMEBREW_API_AUTO_UPDATE_SECS=1`,
  `HOMEBREW_AUTO_UPDATE_SECS=1`, `HOMEBREW_NO_ENV_HINTS=1`) so stale local
  caches cannot hide a newly detected release. Only the provider launcher in
  the prefix’s `bin`
  directory is eligible. Read-only installs, fixed paths and unverified
  aliases are manual-only.
- npm requires the provider's global package directory and a matching
  `npm root -g` for the prefix. It uses `npm view` for the latest version and
  `npm install -g` for that same prefix. An executable under mise's installs
  belongs to mise, which is asked which install owns it (`mise which`,
  `mise ls --json --installed`). Only an active install requested as
  `latest`, run through the `latest` link that `mise upgrade` moves, uses
  `mise latest` and `mise upgrade`; a pinned version, or a fixed version's
  path that the upgrade would leave running the old binary, is manual-only.
  A verifiable pnpm global root uses
  `pnpm view` and `pnpm add -g`; current releases support the package's
  build permission flag. Once ByteBite’s cache expires or Refresh bypasses
  it, npm and pnpm prefer online metadata and mise rechecks its remote
  version list; the same cache-bypass settings apply to `npm install -g`
  (`npm_config_prefer_online=true`, `npm_config_update_notifier=false`),
  `pnpm add -g` (`npm_config_prefer_online=true`) and `mise upgrade`
  (`MISE_FETCH_REMOTE_VERSIONS_CACHE=0s`) on those child processes only.
- For native installs the runtime reads bounded HTTPS release metadata
  with the system curl. HTTPS lookups request cache revalidation
  (`Cache-Control: no-cache`, `Pragma: no-cache`).
  The response supplies a version only. Standalone
  Codex uses the latest channel and `codex update` with the installation's
  own home and bin directory. Only the launcher linked through `current`
  is eligible. Native Claude Code uses its configured stable or latest
  channel (managed settings take precedence) and `claude update`. Both use
  the profile’s `CLAUDE_CONFIG_DIR`. Profiles on different channels cannot
  share an update even when they use the same binary.
  Antigravity uses the manifest for the current macOS or Linux architecture
  and `agy update`.
  OpenCode checks the CLI release and uses `opencode upgrade --method curl`
  for its native install. Each command uses the verified local executable.
- Identifiable Bun, Yarn and Volta locations keep a manual command.
  An unrecognized installation supplies neither a version claim nor a guessed
  command.

When an installer reports a newer release, the status bar and Providers
show it. Both offer **Update all** even for one eligible CLI. It includes
only the provider kinds whose instances share
one proven runnable install. Instances with manual or different install
targets show their respective commands. No update runs automatically. The
named action proceeds on one click. Before it runs, the app checks ownership
for every profile, verifies that the folders and targets still match, checks
the latest release again and refuses a known broken or unsupported
target. After waiting for the installer lock it verifies each profile again.
Installer arguments come from the host. The installer is an owned
noninteractive job with bounded progress and failure output.

An updating provider refuses new messages and retains the draft. That
includes queuing and steering new text. Previously queued messages wait
without pausing the queue, and the head starts once after the update.
Existing Turns continue with their launched processes, with Stop and request
responses available. The update closes quiet attachments as soon as it starts.
A busy attachment closes after its Turn settles. A profile change that alters
a launch target follows the same lifetime rules. While a provider is updating,
profiles cannot join that provider, switch installations or be removed. One installer runs at a time. Quit waits
for an installer that has started; an accepted update whose installer has
not started does not start after Quit and is reported as Failed because the
app was closing. The desktop closes admission when it handles Quit, before scheduling cleanup. The same ordering covers each new process used to discover
and verify the installation. The private launcher waits for the engine's grant
before executing a child. A storage fault or Quit prevents any later grant,
and a granted installer remains owned through its exit and cleanup. Quit
cancels the verification check after exit and releases its waiter immediately.
An update that stops unexpectedly is reported as Failed
and the provider accepts work again.
Afterwards all instances of that provider are rediscovered and checked again, including if
the executable moved. A successful installer exit is reported as Updated
only when the installed version is verified at or above the target; the
verified post-update executable is stamped fresh so later ticks do not
re-probe immediately, and if the verified version exceeds the advertised
target the notice reports that verified version. A
remaining old or unverified version is Outdated. When verification fails, the
notice carries a null current version. The status bar and Settings show
“version unverified” and retain any installer cleanup note. A later successful
manual check reports the installed version or clears the notice when it reaches the
target, including when automatic update checks are off or the installer cannot be identified. An installer failure shows
its bounded output. A failed cleanup of the installer's processes is added
to that result and never replaces it: a failure keeps its output, and a
successful installer is still verified as Updated or Outdated. Failed and
outdated notices can be retried or dismissed. If a later readiness check
loses the installer path, the notice keeps its installation identity for
comparison and hides the old fallback command until ownership is verified
again, including while an automatic release check is pending. Try again rediscovers the
installer for every profile even when automatic release checks are off.
If the identities no longer match, no installer runs and the notice directs
the user to Refresh provider updates. A new probe that identifies a replacement drops the earlier installation’s result even when both versions are equal.

One update covers every instance of the provider kind. A request to update
a provider that is already updating, whether another instance of the same
kind or a repeated click, is accepted as covered by the running update and
starts no second installer; so is Update all while an update runs and
nothing else is eligible. Starting an update cancels any running check of
those instances and clears its Checking state, so no result from before the
installer can appear; verification checks again afterwards.

An update result is shown only while it still describes the installation as
last checked. A newer release replaces any result with that release. A
Failed or Outdated result disappears, and does not return, once a later
check verifies a version at or above its target; this is how an Outdated
caused by a slow or briefly failing verification clears. Updated, Failed
and Outdated results can be dismissed; the app hides Updated on its own
after a short time, as T3 Code does. Updated passes after it has shown for
three seconds, counting only while the window is visible and focused and the
update popover is closed. Update and Try again buttons are disabled from the
click until the receipt, in the status bar and in Settings, and trying again
sends one request per provider kind. Dismissing removes only that result
and never hides an available release: if the installation is still below
the latest release, the Available entry shows and can be updated. A
dismissed result does not come back, including after a check that fails.

Sources: [GEN-80](https://linear.app/gencberke/issue/GEN-80),
[GEN-146](https://linear.app/gencberke/issue/GEN-146),
[GEN-149](https://linear.app/gencberke/issue/GEN-149),
[D-54](../decisions.md#d-54-provider-versions-follow-t3-code), and T3 Code
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`
(`packages/provider-core/src/server/{maintenanceResolver,ProviderLatestVersions}.ts`,
`apps/server/src/provider/{providerMaintenanceRunner,ProviderRegistry}.ts`,
`apps/server/src/provider/Drivers/{ClaudeMaintenance,CodexDriver}.ts`,
`apps/server/src/provider/providerMaintenanceCommandCoordinator.ts`,
`apps/web/src/components/ProviderUpdateLaunchNotification.logic.ts`,
`apps/web/src/components/settings/{ProviderInstanceCard,ProviderSettingsPanel}.tsx`).

## Acceptance

Start a passive check, then change the selected profile before the reply. Verify that a stale result cannot replace the new outcome or start a Turn.
