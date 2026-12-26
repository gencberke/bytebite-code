# Provider communication logs

Status: agreed

Source: [GEN-81](https://linear.app/gencberke/issue/GEN-81),
[P16 and X15](../reference/t3code-inventory.md) and
[D-50](../decisions.md#d-50-t3-code-is-the-default-for-unspecified-behavior).
T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41` describes native
diagnostics in `docs/internals/providers.md`. Its implementation is in
`apps/server/src/provider/EventNdjsonLogger.ts`, `apps/server/src/server.ts`,
`apps/server/src/config.ts`, `apps/server/src/orchestration-v2/Adapters/{CodexAdapterV2,ClaudeAdapterV2}.ts`
and `apps/web/src/components/settings/DiagnosticsSettings.tsx`.

## Purpose

Diagnose a provider connection locally. For example, a prompt attempt followed
by an output closure and a transport failure can explain a failed Turn even
when the provider sent no terminal result. In Settings, Diagnostics opens the
dedicated provider logs folder. The host determines its location. A busy or
unavailable log reports a retryable failure. The separate
[local error log](local-error-log.md) still shows classified app errors.
[Failed Turn details](session-lifecycle.md) remain in Session history.

## Records

The desktop enables diagnostics for its managed store. Each line carries
UTC epoch milliseconds, a fixed provider label, a process-local connection
number, a sequence for that connection and one classified event. Read records
in file order. Sequence restarts at one for each new connection. A shared
Codex process has one stream across Sessions. These records establish
transport observations, never a Session's status or whether a provider
charged for a request.

- Record process launch success or failure, observed requests, notifications,
  responses, refusals, terminal outcomes and protocol or transport errors.
  Codex records a completed pipe write. Claude Code and the ACP transports
  (Antigravity and OpenCode) record admission to the pending write buffer
  after any prompt guard. Neither means the provider accepted the request.
  A read failure, invalid frame, oversized line, write timeout or closed
  output has its own category. Clean shutdown can also close output.
  A terminal classification follows the explicit provider outcome, including
  failures in Claude success envelopes. A Codex retry notice is distinct
  from a fatal error and a new prompt. ACP token and turn-request limits
  end the turn as in the adapter. Unknown outcomes never certify completion.
- Inspect fixed fields of already decoded frames before routing, including
  idle drains. Omit streaming chunks, token and output deltas and recurring
  progress frames. Ignore unrelated process output and probes without these
  protocol connections. No work is launched to populate the log.
- Use only closed event classes. Unknown method names, prompts, paths,
  tool data, account details, stderr, request IDs, provider and Session IDs,
  agent credentials and error strings never enter the writer. A malformed
  frame contributes only its category. Nothing is exported, replayed or
  used for recovery.

### Auxiliary activity

`event.activity` has a fixed operation and phase. Its connection number
groups one operation separately from transport traffic. Exclude these
streams when counting processes or idle connections.

- `title` covers isolated Session title generation. `limitsCheck`,
  `limitsOpen`, `limitsManual` and `limitsInterval` distinguish limit reads
  by trigger. A job starts with `started`, marks `attempted` at the title
  command or limits adapter boundary after preparation, and ends with
  `succeeded`, `failed` or `cancelled`. A discarded result can be cancelled
  after an attempt. A title succeeds on valid output even if a manual rename
  wins. `joined` and `reused` are standalone events without a new read.
- `dashboardRecap`, `dashboardAsk` and `dashboardDraft` cover isolated
  Dashboard generation requests. Each starts with `started`, marks
  `attempted` at the provider boundary and ends with `succeeded`, `failed`
  or `cancelled`. A timeout counts as a failure and Stop as cancellation.
- `limitResume`, `restartResume` and `delegatedTurn` mark admission
  (`admitted`), with automatic recovery taking precedence for a child.
  `nativeChild` and `nativeChildReopened` mark a new child observation
  and a transition from terminal back to active (`observed`).

For quota audits, `event.limitReading` records up to 16 content-free window
readings per limit read or Turn stream update. Each carries `source`, `kind`,
a boolean `scoped`, `usedPercentTenths` and an optional reset time in Unix
seconds (`resetsAtS`). The reading contains no account, model or provider
identifiers.

Count attempts by operation and phase, never by line count. These events
cannot establish model acceptance, token use, quota charges or whether a
provider opened a new process. The same bounded writer can drop events.

## Storage and failure behavior

One worker writes JSON Lines under application-local
`diagnostics/provider/events.jsonl`. Rotate before a batch would exceed
10 MiB or when the last line was cut short. A partial line stays at the
end of its generation, separate from subsequent records. Keep up to nine older generations, `events.1.jsonl` through
`events.9.jsonl`, newest first. Check the ten reserved names at startup,
on each write batch and on explicit access. Remove files last modified
over 14 days ago. These are file ages, not individual event ages.
Refuse redirected folders and linked log files. On Unix use owner-only
directories and files. A separate file lock protects rotation.

The producer never waits for disk. The queue and a batch each hold at most
512 records. Flush a batch within one second of its first record under
normal storage conditions. A full queue, unavailable worker or failed write
may lose entries. A later successful write reports a dropped count where
possible. No provider call, message resend or automatic retry follows.
Folder access and graceful exit allow up to 500 ms for a queued flush.
Crashes can lose buffered records. Never delay Turn progress for a flush.

P16 retains diagnosis, privacy and size bounds. T3 can store native
payloads up to 64 KiB and up to 512 MiB across per-thread logs. Fixed
structural records keep even unexpected provider data out of this app's
logs. The single ten-file set also bounds the total to 100 MiB without
persisting thread identifiers.

## Acceptance

Use scripted providers and disposable app data. Confirm an attempted prompt
and subsequent failure are distinguishable from successful work. Check
private sentinels are absent, the original Turn outcome and message count
survive a refused destination, and only reserved files age out or rotate.
Verify the Settings action and failure recovery in the assembled desktop.
