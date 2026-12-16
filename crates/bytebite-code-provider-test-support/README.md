# Scripted provider test support

`Provider` is the engine-facing asynchronous boundary. It accepts a workspace and
first-message text/model selection, receives Interrupt/Shutdown/Answer controls,
and emits normalized work/approval/terminal events. Inspection and a small
descriptor allow setup without branching on provider names in the engine. The production boundary has
no dependency on the engine or Tauri. `for_turn` freezes verified configuration
synchronously at acceptance so later draft inspections cannot alter a scheduled
runtime. The real Codex implementation lives in
`../bytebite-code-codex/`; the fake JSONL protocol below includes explicit message completion for durable history.
`ProcessProvider` owns the fake child, its pipes, termination and reaping. This is
not a proposed Codex/Claude wire protocol.

The `bytebite-code-fake-provider` binary uses UTF-8 JSON Lines over stdin/stdout:

```json
{"kind":"start","text":"A user message"}
{"kind":"interrupt"}
```

```json
{"kind":"text","text":"The fake provider is streaming."}
{"kind":"textCompleted","text":"The fake provider is streaming. Completed through the real engine."}
{"kind":"terminal","outcome":{"kind":"completed"}}
{"kind":"terminal","outcome":{"kind":"interrupted"}}
{"kind":"terminal","outcome":{"kind":"failed","message":"A useful error"}}
```

`text` is a live delta; `textCompleted` supplies the full authoritative message
and marks the Item complete for persistence. `itemDelta` carries one text fragment
with its native Item reference; `outputDelta` carries one command-output fragment.
Neither delta contains accumulated content. `itemUpdated` carries authoritative
metadata or completion content. References are scoped by Session and Turn; controls
route to the runtime of the Session named by the command. A terminal outcome alone does not
complete unfinished Items (`../../docs/specs/durable-history.md`).

Only one terminal outcome belongs to a run. The adapter stops accepting frames at
that terminal; the engine also rejects all updates after settlement. An interrupt
command or acknowledgement is not a terminal outcome. A completed outcome racing
with Stop remains completed.

Output frames are capped at 64 KiB including newline. Partial frame bytes survive
cancellation by a control event. Invalid JSON, unterminated/oversized frames,
spawn/start/output failures, EOF without a terminal and timeout become engine failures.
An interrupt write failure (including BrokenPipe) is retained as context while
stdout is still read within the Stop deadline. Buffered final text and a terminal
frame remain authoritative; without a terminal, EOF/protocol/deadline failure
includes the interrupt error. Closing stdin is not terminal evidence.
The defaults are 30s without output, 5s to settle after Stop, 1s for a pipe write,
and 1s for a terminal peer to exit. The Stop deadline starts before its write,
which is also capped by that deadline. The deadline has priority over ready output;
controls retain priority over output so streams cannot starve Stop/shutdown.
Errors/shutdown kill and reap the child;
terminal peers are killed/reaped if they exceed the exit deadline. Tests use shorter
watchdogs and observe partial output before exercising stalled-response paths.

## Scenarios and gates

The fake defaults to `success` without gates. It emits a
partial reply, then the rest and completion after a 350ms demo interval.
The ordinary development host now uses installed Codex. Acceptance selects this
fake with `BYTEBITE_CODE_TEST_DRIVER=fake` and reads `BYTEBITE_CODE_SCENARIO`,
`BYTEBITE_CODE_WORKSPACE`, and `BYTEBITE_CODE_CONTROL_DIR`. These do not exist in the normal
host configuration. Headless integration configures the same adapter directly.

The peer accepts `--scenario NAME` and optional `--control-dir DIRECTORY`:

| Scenario | After the initial partial output |
| --- | --- |
| `success` | Wait for `continue`, then final text + completed (or interrupted if Stop arrives first). |
| `delayed-interrupt` | Wait for Interrupt, then `terminal`, then interrupted + deliberately late text. |
| `complete-on-stop` | Wait for Interrupt, then `terminal`, then completed + deliberately late text. |
| `queue-complete-on-stop` | Confirm the conversation, then complete on `continue-<text>` even if Interrupt arrives first. |
| `reported-failure` | Wait for `continue`, then a reported failure. |
| `unexpected-exit` | Wait for `continue`, then exit 23 without a terminal frame. |
| `malformed` | Wait for `continue`, then malformed JSON. |
| `silent` | Wait for `continue`, then consume controls without output, exercising watchdogs. |
| `closed-input-completion` (Unix) | Wait for `continue`, flush the rest and Completed, close stdin, journal `input-closed`, then hold stdout open until `exit` or termination. |
| `closed-input-exit` / `closed-input-stall` (Unix) | Same final text and closed input without a terminal; `exit` allows EOF, withholding it exercises the Stop watchdog or shutdown. |
| `closed-input-malformed` (Unix) | Flush final text and malformed JSON before closing stdin; exercises protocol failure after an interrupt write fails. |

A gate is a file the runner creates only after observing the required UI/engine
condition. The peer checks file existence at 10ms intervals while still reading
controls. It appends PID/stage diagnostics to `peer.jsonl` in that directory.
These controls operate the external peer; they cannot mutate engine state.

The closed-input scenarios take sole ownership of fd 0 before constructing any
Tokio stdin wrapper, then close that owned file after stdout is flushed. This
avoids a pending blocking stdin read retaining the pipe. The regression holds the
single engine runtime thread until the peer journals `input-closed`, confirms the
engine still has only partial text, queues Stop, then resumes the adapter. It uses
real process/pipe I/O and checks reaping; no engine scheduling hook is introduced.
