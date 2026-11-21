# Provider registry foundation

Status: implemented for built-in and named Codex and Claude instances in the engine.
The desktop connects named-profile management. Installed-account acceptance is tracked in GEN-16.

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
| Notification naming another conversation, such as a Codex subagent thread                   | Ignored; the Turn continues.                                        | Does not occur: one stream per Turn, and subagent messages (`parent_tool_use_id`) belong to the Turn. |
| Blocking request naming another conversation                                                | Answered with a JSON-RPC error; the Turn continues.                 | Does not occur.                                                                                       |
| Elicitation the card cannot answer completely (URL, extra required input, missing metadata) | `action: decline` and a notice with the reason; the Turn continues. | `action: decline` and a notice with the reason; the Turn continues.                                   |
| Any other unsupported blocking request                                                      | The Turn fails explicitly with bounded cleanup.                     | The Turn fails with "Unsupported blocking Claude request: <subtype>"; no answer is sent.              |

The details are in [Codex](codex.md) and [Claude Code](claude-code.md).

## Owned-runtime recovery

Schema v6 adds the owning provider-instance id to each durable owned-runtime
record. Earlier records migrate to `default`, the only instance previously
supported. Migration is transactional with earlier schema steps; a failure
preserves the old store. A live runtime stores and removes its own record under
its instance. An existing runtime id cannot be overwritten or removed by a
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
display name, existing configuration directory and an optional absolute executable
path. The engine resolves the directory at creation. A profile has a stable
management ID and a separate runtime binding ID. Editing and removing require
the revision from the snapshot. A failed store write leaves the previous registry,
receipts and check results intact.

Editing the name or executable in the same driver and directory preserves the
runtime binding. A different driver or directory gets a fresh binding. Removal
and rebinding keep the old Session history readable and hold queued messages.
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
