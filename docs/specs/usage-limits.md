# Provider usage limits

Status: agreed

D-50, [GEN-202](https://linear.app/gencberke/issue/GEN-202) and [GEN-113](https://linear.app/gencberke/issue/GEN-113).

The bottom-left popover uses the lowest remaining window per provider
(GEN-299). Expand a provider to see all windows with bars. Expanding only
changes presentation and never requests another read.

Sources: the owner's request for the Usage popover
([GEN-30](https://linear.app/gencberke/issue/GEN-30), 2026-11-20), inventory
row P15. Upstream reference: T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`
(`codexUsageLimits.ts`, `claudeUsageLimits.ts`, `provider-core/server/usageLimits.ts`,
`managedProvider.ts`, `contracts/providerUsageLimits.ts`), studied from source.
Protocol fields were confirmed against Codex 0.167.0's generated app-server
schema and Claude Code 2.1.311's control-request schema.

## Purpose

Show how much of each signed-in account's plan allowance is used and when
it resets, for example a 5-hour window and a weekly window, from what the
provider itself reports. These are plan limits. Per-Turn token usage and
context fill are a different thing and live in [Turn progress](turn-progress.md).
Detecting that a Turn hit its limit and resuming it later is
[GEN-72](https://linear.app/gencberke/issue/GEN-72); reset credits are later
(P15).

## Entities

`ProviderUsageLimits`, one per provider instance, in the snapshot's
`usageLimits` list:

| Field | Meaning |
| --- | --- |
| `providerInstance`, `provider` | The instance and its provider name, as in its check. |
| `reading` | A read is in flight. Earlier windows stay visible meanwhile. |
| `checkedAtMs` | When the windows were last confirmed, epoch milliseconds. Absent before the first successful read. |
| `plan` | The provider's raw plan identifier (`plus`, `pro`, `max`, …). The UI words it. |
| `windows` | The usage windows, ordered session, weekly, monthly, other, then by id. |
| `unavailable` | `unsupported`: the account has no plan limits (API key, Bedrock, Vertex). `readFailed` with a message: the read failed and no earlier windows exist. |

A `UsageWindow` has a stable `id`, a `kind` (session, weekly, monthly, other),
an optional `scope` (the provider's name for a narrower bucket, such as a
model family), `usedPercent` from 0 to 100 (the share used, clamped), an
optional `resetsAtMs` and an optional `windowDurationMins`. The UI derives
"left" as 100 minus used, as T3 Code does.

Nothing is saved. A new application run reads the limits again; T3 Code also
does not restore them from its provider cache.

## Sources

**Codex.** A read starts the app-server in an owned runtime, as a provider
check does, and sends no model request. `account/read` first: no account is a
failure, an `apiKey` account is `unsupported`. Then `account/rateLimits/read`
with `excludeResetCreditDetails`, given three seconds as in T3 Code.
The opt-in Codex trace keeps the methods and outcomes of both probes,
omitting account and limit payloads and provider error text from their replies.

- The `codex` bucket is used: `rateLimitsByLimitId.codex` when present, else
  `rateLimits` unless its `limitId` names another metered limit.
- `primary` becomes window `primary` and `secondary` becomes `secondary`.
  `usedPercent` is already 0–100, `resetsAt` is epoch seconds. A missing
  `windowDurationMins` falls back to 300 for `primary` (30 days on the
  `free` and `go` plans) and 10080 for `secondary`. The kind follows the
  duration: at least 30 days is monthly, at least 7 days weekly, else session.
- `individualLimit` becomes a monthly window `individual` with used share
  100 minus `remainingPercent`.
- The plan is the bucket's `planType`, else `account/read`'s, never `unknown`.
- Credits balance, `rateLimitReachedType` and reset credits are not shown, as
  in T3 Code.
- During a Turn the account-wide `account/rateLimits/updated` notification is
  a sparse update of the same snapshot shape. It carries no thread, so it is
  not correlated with the Turn.

**Claude Code.** A read starts the same model-free stream-JSON runtime as
setup, initializes it and sends the control request
`{"subtype":"get_usage","skip_behaviors":true}` (the SDK's experimental
`usage` call; skipping behaviors avoids scanning local transcripts), with a
15-second budget.

- `rate_limits_available: false` is `unsupported`. A missing `rate_limits`
  object is a failed read.
- `five_hour` becomes a session window `five_hour` (300 minutes) and
  `seven_day` a weekly window `seven_day` (10080 minutes). `utilization` is
  already 0–100 and `resets_at` is an ISO time. A window with no utilization
  is left out.
- Each `model_scoped` entry becomes a weekly window `seven_day_<slug>` with
  its `display_name` as scope.
- Enabled `extra_usage` with a monthly limit becomes a monthly window
  `monthly_spend`: used credits over the limit, without a reset time.
- The plan is `subscription_type`.
- During a Turn the streamed `rate_limit_event` updates windows. Its
  utilization is a fraction (times 100) and its reset epoch seconds. Every
  tracked window comes in `rate_limit_info.unifiedWindows`; when that is
  absent, the top-level `rateLimitType` names the one window reported.
  `five_hour` and `seven_day` are mapped; T3 Code maps the same two plus a
  model-scoped window it can name only after a read.

## When limits are read

- After each successful provider check of an instance whose adapter reads
  limits (T3 Code reads them inside its provider probe). This read happens
  even for an account known to be `unsupported`, since the account may have
  changed.
- On `RefreshUsageLimits` for one instance or all of them. The UI sends it
  when the usage view opens, as T3 Code's usage page does: the status bar's
  popover on open (at most once a minute; its Refresh button always asks) and
  Settings → Usage on each visit.
- Every five minutes while something shows the limits. T3 Code refreshes
  providers on that interval only while a foreground client holds a
  provider-status lease. Here the UI sends `WatchUsageLimits { watching: true }`
  when the first view showing limits opens (the status bar popover, or the
  Limits tab of Settings → Usage) and `watching: false` when the last one
  closes; the engine stops the interval then. A refresh reads once and starts
  no interval.
- Refreshes skip `unsupported` accounts. A read already in flight for the
  instance is not started twice.
- No read runs while the instance's check is running or failed, while its
  provider updates, during runtime recovery failure, after a storage failure
  or while the app closes.

A read runs in a disposable directory, registers its runtime durably and is
cancelled and awaited at shutdown, like a provider check. A newer read or
removing the instance makes an older read's result stale; it is discarded.

## Merging and failure

- A successful read replaces plan, windows and `unavailable`, and stamps
  `checkedAtMs`.
- A failed read keeps earlier windows and their `checkedAtMs` unchanged. With
  no earlier windows it records `readFailed` with the adapter's message.
- A Turn's update merges by window id: a window that omits its reset time or
  duration keeps the known one, unless the known reset time has already
  passed (the update then describes a new window); a new id is added; a present plan replaces the
  plan. It clears `unavailable` and stamps `checkedAtMs`. An update for an
  `unsupported` account is ignored. An update that changes nothing publishes
  nothing.
- Removing or editing a provider profile forgets that instance's limits and
  publishes `usageLimitsRemoved`; the following check reads them again.
- A failed or signed-out check does not erase earlier limits; the UI shows
  limits beside the instance's check state.

## Commands and events

- `RefreshUsageLimits { commandId, providerInstance? }` is accepted for a
  known instance or for all; an unknown instance is refused. Acceptance
  means reads were considered, not that they succeeded.
- `WatchUsageLimits { commandId, watching }` is always accepted. It starts
  the five-minute interval while watched and stops it otherwise; it reads
  nothing by itself.
- `usageLimitsChanged { limits }` carries the instance's whole entry after
  each change, including `reading`.
- `usageLimitsRemoved { providerInstance }` follows a profile removal or edit.
- Both are sequenced engine updates. They are not saved and have no receipt
  beyond the command's.

## Display

A window whose reset time has passed has refilled; the next read brings its
new numbers. Until then the UI shows it full, without a refill time or
elapsed marker, and it never makes the status bar icon read as nearly spent.
Both visible limits views update at the reset, even between minute ticks.
This local update does not read the provider or advance the last read time.
The closed icon waits for resets. Hidden Settings tabs run no limits clock.
T3 Code instead keeps the old figure and words the reset "resets now"; the
old figure is known to be stale, so Sphyrna does not show it.

## Invariants

- Numbers come only from the provider. The engine never estimates a share,
  a reset time or a plan.
- A usage read never sends a model request and never changes provider
  configuration.
- A read's process is owned and reaped like a provider check's.

## Differences from the reference

- T3 Code puts the plan on its provider auth label and words it on the
  server; Sphyrna carries the raw plan and window kind and the UI words them.
- T3 Code keeps a 5-minute capability cache for Claude probes; Sphyrna has no
  cache beyond its last observed entry, and reads only on the triggers above.
- T3 Code's client suppresses automatic usage-page refreshes for five minutes;
  that throttle belongs to the UI here when it is built.
- Reset credits and the `/usage-limits` composer command are later.

## Open questions

None.

## Acceptance

Read a limit successfully and then fail a refresh. Check the retained windows and original timestamp. Remove the profile and verify late results are ignored.
