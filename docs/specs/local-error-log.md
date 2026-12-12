# Local error log

Status: agreed

## Purpose

Let the user inspect classified local failures in Settings without exporting diagnostics.

The assembled native
case verified empty, warning, error and Retry states and focus restoration.

Source: [GEN-27](https://linear.app/gencberke/issue/GEN-27),
[GEN-127](https://linear.app/gencberke/issue/GEN-127),
[X15](../reference/t3code-inventory.md), [Settings research](../reference/journey-j10-settings-findings.md),
and the historical [PC-12 choice](../archive/mock-first-m1-run.md#provisional-choices-awaiting-the-owner).
Upstream reference: T3 Code `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`,
`apps/web/src/components/settings/DiagnosticsSettings.tsx`, provides log
access and error feedback. PC-12 supplies the in-app reader for this slice.

## Entries

A record contains a UTC timestamp, a fixed application error category and,
where relevant, a fixed Codex, Claude or generic provider label. Descriptions
and recovery guidance come from the category. Recognized failures include
application start after local data has been located, storage open/read/write,
previous provider work recovery, passive provider checks, a check that found
the provider's CLI signed out (its own `provider.signed_out` category, GEN-298),
provider preflight, failed Turns and title jobs, unexpected desktop command
failure, editor launch, Workspace Changes reads, an agent endpoint that could
not listen, and a live agent credential refused because the request came from
a process the app could not trace to its runtime (`host.agent_credential`,
once per credential, so a client retrying with it cannot push other entries
out of the bounded log; [Session credential](session-delegation.md#session-credential)). An interrupted Turn, declined user request or ordinary input
validation uses its existing feedback.

The writer accepts only typed categories. Session IDs, custom instance names,
paths from failed operations, user prompts, file contents, command arguments,
process output, authentication data, raw provider errors and frames stay
outside the log. The reader displays recognized entries as fixed messages.
Unrecognized or malformed bytes never appear in the view. This facility is
local to the application and has no export or telemetry integration.
A provider process exit can add a bounded excerpt to the failed Turn's Details
in Session history. The matching log record contains the fixed provider and
Turn failure category under the same storage and privacy rules.

## Storage and failure behavior

The host puts the log under the application-local data directory at
`diagnostics/errors.jsonl`. On macOS the directory and ordinary files use
owner-only modes. The active file rotates to `errors.previous.jsonl` before an
append would cross 64 KiB. Only these two log generations are retained. The
reserved lock file coordinates writers and readers when another application
instance reaches the directory. Reading the files is independent of opening
or owning the history database.

The engine and host submit errors to a bounded queue without waiting for file
access. A separate worker appends records, rotates the files and serves the
read request. An unwritable log never prevents normal application work.
The viewer warns if the queue dropped records, a write failed in this run,
or some stored entries could not be read. Read errors return retryable
feedback. Reading or writing the log cannot emit a new log entry. Successful
ordinary exit gives accepted records a bounded chance to finish writing.
Startup failures before the directory is known and records still pending in
a process crash may be absent.

## Settings contract

Invoke `read_local_error_log` without a path or other arguments. The result
has the active file path, up to 64 KiB of rendered text from the most recent
retained entries, and an optional warning. A readable empty log returns
empty content. An unavailable or busy log returns an error for the viewer
to display with Retry. The action reads the host's own files and leaves them
unchanged. General → Diagnostics → Open log requests a fresh snapshot. Its
viewer distinguishes loading, an empty log, usable entries with any host
warning, and a read error with Retry. It can be opened independently of the
preferences read. Closing it discards its snapshot and returns focus to
Open log.

Headless integration checks force real storage open and persistence errors,
provider check and Turn failures, and a failed recovery of a saved runtime.
They reopen the log and check both files and rendered output for excluded
input. Focused file checks cover rotation, the view bound, a redirected
destination and retry after repair. The desktop case uses a real provider check
and disposable log files to exercise the assembled interaction. The
[GEN-27 result](https://linear.app/gencberke/issue/GEN-27) records the viewer
states exercised, Retry after repair and focus restoration.

## Acceptance

Compare an empty log, a recorded failure and a failed read. Check that Retry restores the viewer without fabricating an empty history.
