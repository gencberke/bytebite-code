# Usage history

Status: agreed

D-50, [GEN-209](https://linear.app/gencberke/issue/GEN-209) and [GEN-210](https://linear.app/gencberke/issue/GEN-210).

Upstream reference (read-only): T3 Code at
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `docs/user/usage.md`,
`apps/server/src/usage/` (`UsageService.ts`, `usageTranscriptReader.ts`,
`usageAggregation.ts`, `usagePricing.ts`, `usageScanCache.ts`) and
`apps/server/src/provider/Drivers/{codexUsage,claudeUsage}.ts`, studied from
source. For GEN-360 the local T3 Code checkout has advanced to
`ef11ba5684ef87731553eea621c8381b56141d07`. See
`apps/server/src/provider/Drivers/antigravityUsageReader.ts`,
`packages/provider-opencode/src/server/usage.ts` and
`apps/server/src/usage/usagePricing.ts`. The project pin is unchanged.

## Purpose

Show tokens over a chosen period and estimated cost where per-request
prices are available. All four providers include local history from other
apps. Cost combines standard API estimates and separately identified
provider amounts. It is **never a bill**. Subscriptions, plan limits and
discounts are not modelled. Plan allowance windows are
[usage limits](usage-limits.md); one Turn's tokens and context are
[Turn progress](turn-progress.md). For unintended model work, [trace provider attempts](../testing.md#subscription-usage) rather than attributing all local usage to ByteBite.

## Query

`readUsageHistory({ period })` is a read-only query, like the bounded history
reads: the host runs it off the UI thread and returns a `UsageHistory` or an
error string. It saves nothing, publishes no engine update and starts no
provider process. The TypeScript call is `readUsageHistory` in
`apps/desktop/src/real-source/engine-connection.ts`.

| `period` | Window | Buckets |
| --- | --- | --- |
| `past24Hours` | The 24 hours before the current minute | 24 hours, from the window start |
| `past7Days` | Local midnight six days ago until the next local midnight | 7 local days |
| `past30Days` | The same, 30 local days | 30 local days |
| `past90Days` | The same, 90 local days | 90 local days |

Days are calendar days in the machine's local time zone, computed by date so a
daylight-saving change never moves a boundary; a day whose clock skips midnight
starts at its first valid time. A record counts when `sinceMs ≤ timestamp <
untilMs`. This is T3 Code's `makeWindow`: its 24-hour view is hourly and ends at
the current minute.

## Sources

Every provider instance in the registry whose adapter reports a history source
is read: the built-in instances and every active named profile, whether or not
its check passed. Sources use transcript or database readers. Adapters own
the file format, the engine owns listing, caching, deduplication, bucketing and
pricing. Both providers' transcript times and Claude's ISO limit resets
use the same RFC 3339 parser. Impossible dates and offsets are invalid
and cannot move usage into another day.

- **Codex**: `.jsonl` rollouts anywhere under `<home>/sessions`, where the home
  is the instance's configuration directory: a named profile's `CODEX_HOME`,
  else `CODEX_HOME` from the app's environment, else `~/.codex`.
- **Claude Code**: `.jsonl` transcripts anywhere under `<home>/projects`, where
  the home is a named profile's `CLAUDE_CONFIG_DIR`, else `CLAUDE_CONFIG_DIR`
  from the app's environment, else `~/.claude`.
- A relative home resolves against the user's home directory. Instances whose
  directories resolve to the same real path count once and are listed together.

### Antigravity and OpenCode request history

Use read-only SQLite on the existing history query. No provider process,
prompt text, credential lookup, scheduled scan or download is needed.
The Session line still uses its own Turn report. Context fill and the
Limits tab are independent of these totals.

- Antigravity reads `~/.gemini/antigravity-cli/conversations/*.db` or the
  conversations folder under an absolute `ANTIGRAVITY_DATA_DIR`. Read
  generation and step metadata, including retries. Merge repeated request
  IDs, keeping the model from the matching generation and the step time
  when present. Use the greater of reported output and the sum of visible
  output and thoughts. Skip records without a request ID or usable time.
- OpenCode 2 reads `opencode.db` in an absolute `OPENCODE_DATA_DIR` or
  `$XDG_DATA_HOME/opencode` (default `~/.local/share/opencode`). Read
  assistant and compaction messages by creation time. Count message IDs
  once, excluding a copied fork prefix when its original and boundary
  survive. Keep input, cache reads and writes separate. Add reasoning to
  visible output once. Never add the cumulative Session counters.
  Skip a failed or running request that reported no counts. A finished one
  without counts is malformed.
- Prefer a positive OpenCode message cost to list prices. Accept a reported
  zero as free only for `-free` models on the opencode and opencode-go
  gateways. Other zeroes and absent costs use known rates or stay unpriced.
  Show reported amounts separately and include them once in total cost,
  outside the estimate by token type.
- Leave no file beside a provider database. Opening one read-only through its
  log creates `-wal` and `-shm` files that macOS keeps, so read a database
  with no log or journal as immutable. If it changed meanwhile, read it again
  through the log.
- Reuse unchanged database reads in memory by path, size and modification
  time of both database and WAL. OpenCode also keys by query window.
  Skip old files, forget removed files and show partial reads. This covers
  the observed agy and OpenCode 2 database formats. Older OpenCode JSON
  transcripts and the legacy message table are outside this reader.

### Antigravity and OpenCode prompt results

For a provider conversation with native requests in the period, exclude
its ByteBite Turn summaries as a group. There are no request IDs in these
summaries to safely join individual steps. Otherwise use the saved reports
below, including when the provider database is missing. Incomplete native
history may therefore undercount a conversation.

Read bounded pages of Turn headers on the store connection. Release the
engine lock after each page and before parsing. A separate reader must not
hold off durable writes during a scan. The initial last row bounds the scan.
Count each complete main agent prompt result once at settlement,
including in archived Sessions. Prefer the resolved model and otherwise the
selected model. Exclude missing, partial, invalid or mismatched reports and
context sizes. Show how many settled local Turns were excluded, even when
none of their reports could be counted. Subtract cache reads and writes from inclusive input, and keep
reasoning inside output. Antigravity includes thoughts in reported output.
When reading an older Antigravity header that added them again, remove the
extra copy if the remaining output can contain the thoughts. Mark the
inclusive output on newly saved progress to prevent repeated corrections.
OpenCode reports visible output separately and still adds reasoning once.
Turn totals combine requests whose individual prices
are unknown, even for a familiar model name. They count as unpriced and have
no transcript directory. Cost shows the excluded token count, marks providers
with no priced tokens Unpriced, and omits the cost chart when all are unpriced.

### Codex rollouts

`token_count` events carry no model, so the model comes from the latest
`turn_context`. The first `session_meta` names the session; later copied metas
are ignored. Each event's `last_token_usage` is one request:

- `input_tokens` includes cached input and cache writes, so input is
  `input − cached − cache write`; cache read is `cached_input_tokens`, cache
  write `cache_write_input_tokens`, output `output_tokens` and reasoning
  `reasoning_output_tokens` (part of output).
- Counters must be non-negative integers with cached + cache write ≤ input,
  reasoning ≤ output and total ≥ input + output.
- `total_token_usage` validates the request: an event whose cumulative counters
  did not change is a re-emission and bills nothing; a cumulative equal to
  `last` restarts the sequence (a resumed process) and the same restart event
  read again is a replay; otherwise `cumulative − previous` must equal `last`.
  When it does not, the `token_usage_record` lines since the previous snapshot
  may explain the gap (an interrupted Turn); then those requests are billed,
  else the event is malformed.
- Zero-request counters report context size and bill nothing. Events without
  cumulative counters (older rollouts) bill unless identical to the previous
  request.
- A forked rollout (`forked_from_id` or a sub-agent `parent_thread_id`) begins
  with a burst of copied parent events less than one second apart; they set the
  baseline but bill nothing, since the parent already counts them.

### Claude Code transcripts

An `assistant` line with `message.usage`, a timestamp and a model is one
record. Input is `input_tokens`, cache read `cache_read_input_tokens`, cache
write `cache_creation_input_tokens`, output `output_tokens`; reasoning is not
reported separately. When `usage.cache_creation` splits the write into
`ephemeral_5m_input_tokens` and `ephemeral_1h_input_tokens`, the 1-hour part
is kept for pricing; the cache-write token count stays the whole write. A line
with only the total prices all of it as 5-minute writes. The `<synthetic>` model is a local placeholder and is
skipped. Advisor calls in `usage.iterations` (`advisor_message`) are separate
records under the advisor's model.

On Tokens, Totals includes a note when a deduplicated Claude reply has
`isSidechain: true` and nonempty session and agent IDs. `claudeSubagents`
counts those replies and their cache writes within the selected period.
It also counts the first reply after each gap of at least five minutes for
the same session and agent, its writes and the largest such write. Only
the preceding reply found in the scanned records can establish a gap,
even if that reply precedes the period. Advisor records are excluded.
These figures are subsets of the existing totals. The percentage uses
the identified child writes as its denominator. A gap does not establish
a cache miss, an app-initiated restart or a subscription charge. The
report carries only aggregate numbers.

## Deduplication

Applied across the whole read, first copy wins, before the period filter:

- Claude Code writes one line per content block, each repeating the message's
  whole usage, and copies records into resumed or forked transcripts. Records
  with the same `message.id:requestId` count once (advisor records add
  `:advisor:<index>`).
- A Codex rollout can exist twice after it moved. For a session whose records
  appear in more than one file, records are compared by session, timestamp,
  model and token counts, numbered by occurrence within their file, so equal
  requests inside one file still count.
- Files are read in path order, so the first copy is stable.

## Totals

`UsageHistory` holds `period`, `sinceMs`, `untilMs`, `bucketSize`,
`scannedAtMs` and:

- `totals`: tokens by type (`inputTokens`, `cacheReadTokens`,
  `cacheWriteTokens`, `outputTokens`, `reasoningTokens`, `totalTokens` = input
  + cache read + cache write + output), `costUsd`, `costByType` (input, cache
  read, cache write, output, optional unsplit `reportedUsd`), `cacheSavingsUsd` and `unpricedTokens`.
- `providers`: per provider name, distinct provider
  `sessions` with usage in the period, the same totals and its `sources`.
- `buckets`: every bucket of the period, empty or not, with `startMs`, local
  `day`, tokens, cost and a per-provider split.
- `models`: per provider and recorded model id, sessions, tokens, cost and cost
  by type (both absent when the model is unpriced) and cache savings; ordered by
  cost, then tokens.

Cache savings are what cache reads would have cost at the model's input rate
minus their cache-read cost. Reasoning tokens are part of output and are never
charged twice.

## Pricing

A built-in table of public per-million-token USD list prices (standard tier)
for current OpenAI GPT, Anthropic Claude, Gemini and selected OpenCode Go models, in
`crates/bytebite-code-engine/src/usage_pricing.rs`, updated 2026-12-23:

- Gemini 4 Neon, Hydrogen, Carbon and Argon use [Google Cloud standard global rates](https://cloud.google.com/model-garden/pricing).
  Requests with cache writes on these models or Hy4 Flash stay unpriced without a current write rate. Only the OpenCode Go gateway uses
  [Hy4 Flash rates](https://models.opencode.ai/providers/opencode-go/) and
  [its cached input rate](https://providers.dev/entries/opencode-go/hy4-flash).
- OpenAI rates from [API pricing](https://developers.openai.com/api/docs/pricing/), including GPT-6.3 Astra. Cache write is the 30-minute
  write; a request whose input including cached tokens exceeds 272K uses the
  long-context rates. A model without a cache-write price bills writes at the
  input rate.
- Anthropic rates from [model pricing](https://platform.claude.com/docs/en/about-claude/pricing), including Opus and Sonnet 5.6. Cache write is the 5-minute
  write; the 1-hour part of a write is billed at twice the input rate, as
  Anthropic prices 1-hour writes for every model, and adds to the cache-write
  cost. Claude Haiku 5.5 above 100K input tokens uses its long-prompt rates.
- Lookup lowercases the id and drops a provider prefix (`openai/`), a context
  variant (`[1m]`) and a dated snapshot suffix (`-20261101`, `-2026-11-01`).
  Bare family names (`opus`, `sonnet`, `haiku`, `fable`) and unknown models are
  **unpriced**: their tokens count everywhere and in `unpricedTokens`, and they
  add no cost.

Updating a price is a code change to that table. Apply this snapshot to the
whole window. When usage is skipped or lacks a price, label the API estimate
as partial. Show pricing coverage among counted tokens, the unpriced count
by provider and the cache-write count separately. Only priced tokens contribute
to estimated cache savings. Positive costs that round to zero display as `<$0.01`.

## Bounded reading

Settings reads history when Cost or Tokens is first shown on a visit. Opening Limits alone only refreshes plan limits. The figures include the local date and time of the last successful read. A failed refresh keeps that time.

- Only transcripts whose modification time is no earlier than one hour before
  the window start are opened; a file not written since cannot hold a later
  record.
- Parsed files are kept in memory for the application run, keyed by path and
  reused while size and modification time are unchanged. A file that only grew
  continues after its last complete line with the parser's state there, as long
  as the 4 KiB before that point are unchanged. A rewritten or shorter file, or
  one that ended in the middle of a line, is parsed again from the start.
  Deleted files are forgotten; a file that fails to read is not cached.
- Lines are prefiltered by marker text before JSON parsing. One read runs at a
  time and reads share the cache. Reuse the last in-memory report only
  after rechecking the window, local buckets, sources, instance lists,
  source errors and ordered set of unchanged transcripts. Refresh the
  scan timestamp even when reusing the totals.

## Failure and partial states

Cost and Tokens list each configured provider once, even when it has no
complete reports for the period. Such rows say no usage was reported and
add no series, sessions or amounts. Historical usage remains visible after
removal. A complete report without a reliable price still shows its tokens.
Empty periods show a dash in both Usage and Dashboard. Explicit zero-token
reports keep their session count. Dashboard names unpriced providers with
their token count even when their share of estimated cost is absent.

Each source reports `state`:

- `complete`: everything listed was read.
- `missing`: the directory does not exist. Totals for it are zero.
- `partial { unreadableFiles, malformedRecords }`: some subdirectories or files
  could not be read, or usage lines did not parse or add up. Totals may be low.
- `unreadable { message }`: listing the history root failed for a reason
  other than a missing path, including a permissions error or a non-directory.

A transcript source's problem never fails the query. A failure to open or
read the engine's own store fails the query so earlier totals stay visible.

## Invariants

- Only local files are read; nothing is written, sent or saved.
- A request copied into several transcripts counts once.
- Every bucket of the period is present, and bucket totals add up to `totals`.
- An unpriced model contributes tokens and no cost. Each provider's bucket
  reports a null cost if none of its usage was priced in that hour or day.
  The time table shows a dash for such cells, even if other days had a price.
- An unchanged transcript is not parsed twice in one application run.

## Out of scope

- Custom model prices and mapping one model to another, T3 Code's model
  include/exclude filter.
- Fast, priority and ultrafast tiers (T3 Code prices Codex service tiers and
  Claude `speed: "fast"`); everything is priced at standard rates. Batch,
  flex and regional uplift.
- Claude Code provider-reported cost (`costUSD` in older transcripts).
- Other providers, connected remote environments and CLIProxyAPI hubs.
- Text generation runs that save no session history (titles) are absent, as in
  T3 Code.

## Differences from the reference

- T3 Code downloads LiteLLM's price list and caches it for a day; ByteBite Code uses
  the built-in table above and never fetches prices (owner brief for GEN-209).
- T3 Code persists its scan cache with resume offsets and keeps the usage of
  deleted transcripts for 92 days. ByteBite Code's cache and resume points live in
  memory for the run, and deleted files are forgotten. T3 Code also compares the
  file's device and inode; ByteBite Code compares only the bytes before the point.
- T3 Code's file filter allows 36 hours of slack around a UTC day start because
  its window is given in days; ByteBite Code computes the exact local start and
  allows one hour.
- T3 Code also reads `.jsonl.zst` snapshots; ByteBite Code reads `.jsonl` only.
- T3 Code prices every Claude cache write at LiteLLM's 5-minute rate; ByteBite Code
  prices the 1-hour part at the 1-hour rate (GEN-230).

## Open questions

None.

## Acceptance

Compare totals with a known history containing duplicates. Exercise partial and unreadable sources, keeping estimated cost distinct from subscription charges.
