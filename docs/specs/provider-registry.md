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
draft stays the one truth and reuses that instance's cached check. A primary
that is ready or still checking keeps the draft, a primary that was ready once
keeps it for the window's life, and a failure caused by the chosen folder never
moves it (GEN-245). A renderer reload starts this rule again.

Descriptors expose the operations the application adapter implements. Codex
declares continuation, interrupt, approvals, questions, steering and attachments.
Steering additionally needs a live Turn in a supported mode. An operation
requires an adapter declaration and the relevant admission checks.

Claude declares continuation, interrupt, approvals, questions and attachments.
Rollback and fork remain unavailable with both adapters. The scripted fake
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
The previous draft needs a new provider choice. A running Turn keeps its
adapter. Startup can still use a retired binding to reap previously owned work.
The host never needs the old directory or an authenticated CLI to reap a job.

The active profiles are available in the snapshot and through the sequenced
`providerProfilesChanged` update. A retired check is removed with
`providerCheckRemoved`. The UI sends `addProviderProfile`, `editProviderProfile`
or `removeProviderProfile` and reads the returned profile ID. The dedicated
commands own the private settings-store row and commit it together with the
command receipt. Ordinary settings calls cannot read or change that row.

Settings displays named and built-in instances with their own check results.
Only named profiles have management actions. Edit and Remove use the revision
from the moment their dialog opened. A rejected edit keeps its values and
shows the engine's reason. While a saved Session references the binding, the
editor keeps the driver and configuration directory fixed and allows editing
its name and executable. Create another profile to use another directory or
driver. The executable field is optional and a provided value is an absolute
path. A retired check disappears from the pickers and Settings while history
keeps the original runtime binding.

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

Settings → Providers names the action Add account when named profiles are
available: Name, provider, and for Claude an optional email, with the
executable and directory under Advanced. Continue saves the profile and opens a
sign-in step that starts the sign-in once, follows it, and ends at "Signed in"
when the check succeeds. When the sign-in finishes but the check fails, the
step shows the check's reason with Check again. Finish later leaves a running
sign-in going. A
signed-out instance, or one whose sign-in failed, offers Sign in on its row; a
running one shows its progress with Cancel sign-in. The signed-out check
reasons point to Settings → Providers. The paste-a-code fallback for a browser
that cannot return to the CLI is not offered.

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
