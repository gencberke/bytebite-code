# Provider registry foundation

Status: agreed

Named Codex and Claude profiles are covered by [GEN-16](https://linear.app/gencberke/issue/GEN-16).

## Purpose and boundary

An engine run receives a registry keyed by non-blank provider-instance ids. The
registry has one primary instance for initial new-Session setup and rejects
duplicate ids. Built-in entries keep their original ids. Existing single-provider
constructors register the current provider under `default`, preserving the
existing host path. The ordinary host registers `default` as Codex and `claude`
as Claude. `SelectProvider` changes the new-Session draft, preserves its target
and clears model/effort before a fresh check; the check then restores that
instance's remembered model and effort ([model memory](settings-storage.md#defined-keys)). Setup carries the selected instance
explicitly; late checks cannot overwrite another selection. A new Session
records the selected instance; a follow-up uses
the instance recorded with that Session and never silently substitutes another.
If that instance is absent, history remains readable and the send is refused.

The draft starts on the primary instance. As in T3 Code, until the user picks a
provider, a draft whose primary check settles unusable (signed out, missing,
failed or a blocked version) moves to the first ready instance in instance
order: the desktop's provider source sends `SelectProvider` once, so the engine's
draft stays the one truth and reuses that instance's cached check. If no
current release is ready once checks settle, an older working release with
an update warning is eligible. This also applies when the selected account
is removed. A primary
that is ready or still checking keeps the draft, a primary that was ready once
keeps it for the window's life, and a failure caused by the chosen folder never
moves it (GEN-245). A renderer reload starts this rule again.

Descriptors expose the operations the application adapter implements. Codex and
Claude both declare continuation, interrupt, approvals, questions, steering,
attachments and title generation. Codex, Claude Code, Antigravity and OpenCode advertise image steering.
Steering additionally needs a live Turn in a
supported mode. An operation requires an adapter declaration and the relevant
admission checks.

Rollback remains unavailable. [Fork](session-fork.md) depends on the adapter and the reply. The scripted fake
question scenario declares questions for its simulated flow. Queued continuation
uses the recorded instance and its own version checks. An absent instance holds
the retained queue.

A late version report from work owned by another instance cannot overwrite the
selected draft. The adapter classifies the actual executable version under the
[provider version policy](provider-checks.md#version-compatibility).

## Requests a Turn does not own

Both adapters follow one rule: a provider message that does not belong to the
Turn never changes it, and a request waiting for an answer the app cannot give
is refused, never granted and never left waiting. Each adapter applies the rule
in its own protocol code; they differ where their protocols do.

| Message                                                                                     | Codex                                                               | Claude Code                                                                                           |
| ------------------------------------------------------------------------------------------- | ------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| Notification naming an unowned conversation, such as a Codex subagent thread                | Ignored; the Turn continues.                                        | Does not occur: one stream per Turn, and subagent messages (`parent_tool_use_id`) belong to the Turn. |
| Blocking request without a matching live Turn                                               | A JSON-RPC error or an MCP decline. No history entry.                | Does not occur.                                                                                       |
| Elicitation the card cannot answer completely (URL, extra required input, missing metadata) | `action: decline` and a notice with the reason; the Turn continues. | `action: decline` and a notice with the reason; the Turn continues.                                   |
| Any other unsupported blocking request                                                      | The Turn fails explicitly with bounded cleanup.                     | The Turn fails with "Unsupported blocking Claude request: <subtype>"; no answer is sent.              |

The details are in [Codex](codex.md) and [Claude Code](claude-code.md).

## Owned-runtime recovery

Schema v6 adds the owning provider-instance id to each durable owned-runtime
record. Earlier records migrate to `default`, the only instance previously
supported. Migration is transactional with earlier schema steps; a failure
preserves the old store. A live process stores and removes its own record under
its instance. A shared Codex process uses that record across all of its Session
attachments. An existing runtime id cannot be overwritten or removed by a
different instance.

On startup, each record is handed only to the provider registered for its
stored instance. If the instance is unavailable or reaping fails, retain the
record, expose the recovery failure and refuse new provider work. History remains
readable. A successful reap removes that record before new work is allowed.
Explicit shutdown waits for the startup recovery worker as well as provider
tasks that have left the active-runtime map but have not finished releasing
their resources.

## Named provider profiles

The desktop host supplies the adapter factory. Adding a profile takes the driver,
display name, an optional existing configuration directory and an optional
absolute executable path. Without an executable the adapter finds the CLI with
the same search as the built-in instance. Without a directory the engine creates
an app-owned one beside the store, `providers/<profile id>`, private to the user
(mode 0700); naming it by the profile ID keeps it through renames, and removing
the profile keeps it because saved Sessions may still name it
([GEN-223](https://linear.app/gencberke/issue/GEN-223)). The engine resolves the
directory to its canonical path at creation. A profile has a stable
management ID and a separate runtime binding ID. Editing and removing require
the revision from the snapshot. A failed store write leaves the previous registry,
receipts and check results intact.

Editing the name or executable in the same driver and directory preserves the
runtime binding. A different driver or directory gets a fresh binding. Removal
and rebinding keep the old Session history readable and hold queued messages.
A Session's saved workspace and profile folders are checked by its admission,
off the engine lock, so a stalled mount never holds other work: a message
queued or resumed while those folders no longer match is kept, and the queue
pauses with the reason. The draft's and a first message's folders, a Project
or profile folder being chosen and a sign-in's profile folder are read before
the command takes the engine lock; a provider check, title, usage read or
update probe reads its folders in its own job (GEN-157).
A New session draft on the removed instance moves as described under
[Removing a provider](#removing-a-provider). A running Turn keeps its
adapter. Startup can still use a retired binding to reap previously owned work.
The host never needs the old directory or an authenticated CLI to reap a job.

The active profiles are available in the snapshot and through the sequenced
`providerProfilesChanged` update. A retired check is removed with
`providerCheckRemoved`. The UI sends `addProviderProfile`, `editProviderProfile`
or `removeProviderProfile` and reads the returned profile ID. The dedicated
commands own the private settings-store row and commit it together with the
command receipt. Ordinary settings calls cannot read or change that row.

Settings displays named and built-in instances with their own check results.
Every instance can be removed; only named profiles can be edited. A profile's
Edit and Remove use the revision from the moment their dialog opened. A rejected edit keeps its values and
shows the engine's reason. While a saved Session references the binding, the
editor keeps the driver and configuration directory fixed and allows editing
its name and executable. Create another profile to use another directory or
driver. The executable field is optional and a provided value is an absolute
path. A retired check disappears from the pickers and Settings while history
keeps the original runtime binding.

### Check failures

A failed check publishes a typed cause alongside its display message. A missing
executable, a signed-out account, rejected prompt authentication and an invalid
workspace have distinct recovery actions. Other failures remain unclassified
for the user. The last successful catalog never authorizes a new request.
Codex and Claude Code can sign in from the app. Antigravity's explicit
signed-out diagnostic directs the user to a terminal. An empty or failed
listing alone cannot establish account state. OpenCode lists models without
claiming a signed-in account.

### Signing in from the app

T3 Code's managed Codex account runs its own OAuth client, registered to T3
Code, with a downloaded Codex; that registration is not ours to reuse, and T3
has no Claude sign-in. ByteBite Code instead runs the provider's own sign-in
in the instance's configuration directory (GEN-223, a departure the owner
asked for): `codex login` with `CODEX_HOME`, or `claude auth login` with
`CLAUDE_CONFIG_DIR` and `--email` when one was given. `signInProvider` starts it
for any instance, built-in or named; `cancelProviderSignIn` stops it. One
sign-in runs per instance; a second, a missing directory, a provider update in
progress or runtime recovery refuses it.

The CLI runs as an owned runtime job with stderr joined to stdout, no input and
a ten-minute limit, and opens the browser itself. The instance's check carries
`signIn` while it runs: Codex's printed address becomes "Open sign-in page";
Claude Code's printed address is its paste-a-code fallback, which needs a
terminal, so none is shown. A finished sign-in clears `signIn` and rechecks the
instance, which confirms the account. A failed one keeps its reason with
`running: false` until the next attempt; a cancelled one clears it.

Another account asks for a name, and for Claude an optional email, with the
executable and directory under Advanced. Continue saves the profile and opens
the [setup step](#adding-a-provider), which starts the sign-in once and follows
it. When the sign-in finishes but the check fails, the step shows the check's
reason with Check again. Finish later leaves a running sign-in going. A
signed-out instance, or one whose sign-in failed, offers Sign in on its row; a
running one shows its progress with Cancel sign-in. The signed-out check
reasons point to Settings → Providers. The paste-a-code fallback for a browser
that cannot return to the CLI is not offered.

### Removing a provider

The user can remove any provider from the list, including the ones the app
comes with ([GEN-352](https://linear.app/gencberke/issue/GEN-352)). T3 Code
offers an enable switch for its built-in providers instead; the owner asked for
removal on 2026-12-22.

`removeProvider` takes a built-in instance out of the checks, pickers, updates,
usage and Settings, and saves that in the reserved
`bytebite-code.removedProviders` row together with the command receipt. The
snapshot's `removedProviders` and the sequenced `removedProvidersChanged` update
list what can be added back. The instance stays registered but hidden: its id is
kept, a running Turn finishes, and startup can still reap work it owned. Its
Sessions stay readable, refuse new messages with the reason, and pause their
queues. The CLI, its sign-in and its files are never touched. Removal is refused
while that provider signs in or updates.

`restoreProvider` brings back the same instance id and checks it, so its
Sessions can continue. A paused queue stays paused until the user resumes it.
Only the reason that removal set is cleared; a Session held for another reason
stays held. A conversation whose id is confirmed after its provider was removed
is held in the same way.

A named profile is different: removing it is permanent, and adding the same
account again creates a new binding, so its old Sessions stay read-only. The
dialog says which of the two applies and how many listed Sessions use the
provider; for a profile it also names archived ones, which stop as well.

A New session draft on a removed instance moves once to a ready provider, or to
the first one left when none is ready after every check settles. With no provider
left, New session says so and offers Settings.

### Adding a provider

Settings → Providers has one action, Add provider. It lists the four providers,
removed ones first. A removed one is added back; a listed Codex or Claude Code
offers another account; a listed Antigravity or OpenCode runs with one account
and cannot be added twice. Both paths end at one setup step with two lines, the
command-line tool and the account. It follows the instance's own checks and
shows the next action: the install command and guide, Sign in (also when the
provider rejects the saved account), the update for a version that cannot work,
or the check's reason with Check again, until the provider is ready. Closing it early loses
nothing, because the row offers the same next action.

The first run uses the same commands on its agents step: sign in, remove, and add
back without leaving the first run.

### Named provider directories

[D-52](../decisions.md#d-52-a-provider-login-belongs-to-its-configuration-directory)
defines continuation identity as the driver and resolved configuration directory.
A CLI login can change within that directory. Named Codex instances use
`CODEX_HOME`, and named Claude instances use `CLAUDE_CONFIG_DIR`. The host
keeps its own environment. A directory identifies the CLI configuration for a
process and does not certify which person is currently authenticated. A passive
check, Turn preflight and Turn must use the same binding for that instance.

Built-in Codex and Claude Sessions also record their effective configuration
directory with the first message. At the first upgrade the store adopts the
directory currently resolved by the registered driver for each older Session
without a recorded directory. The previous release cannot identify an earlier
directory. A later change of directory keeps history readable and refuses
continuation and queue dispatch. Restoring the original directory permits
continuation again. A new Session can use the newly configured directory.

Source: T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`,
`apps/server/src/provider/Drivers/{ClaudeHome,CodexDriver}.ts` and
`apps/server/src/orchestration-v2/ProviderSessionTransitionPolicy.ts`.

## Acceptance

Select a named profile, send a message and reopen the Session. Check that removing or changing the binding cannot silently switch the conversation to a different instance.

Remove a built-in provider that a saved Session uses and relaunch. Its row stays
away and the Session says how to continue. Add the provider back and send in the
same Session; it continues on the same instance.
