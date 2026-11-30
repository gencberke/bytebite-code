# OpenCode protocol findings

Investigation started 2026-11-30 for [GEN-288](https://linear.app/gencberke/issue/GEN-288), the OpenCode provider package. It
records what the installed OpenCode offers the engine and what was observed
through its Agent Client Protocol server. It is evidence, not an
implementation, and it is **not finished**: only the steps that send no model
request have run. No adapter spec exists yet.

Every finding carries one of three labels:

- **Read:** stated in a document or source file named next to it.
- **Observed:** run locally in this investigation, as described.
- **Assumed:** a conclusion not yet backed by a run.

## Baselines

- Installed OpenCode: `~/.opencode/bin/opencode`, version `2.4.2` (observed
  with `opencode --version`).
- Probes ran from a throwaway Python client against `opencode acp` in an empty
  workspace under `/private/tmp`. They sent `initialize` and `session/new`
  only. The two sessions they opened were deleted with `opencode session
  delete`. The probe script is not kept.
- T3 Code drives OpenCode over the HTTP API of `opencode serve` with OpenCode's
  TypeScript clients (inventory row P12; read, not re-read for this file). It
  does not use ACP for OpenCode.

## Interfaces the CLI offers

| Interface | What it is | Verdict |
| --- | --- | --- |
| `opencode acp` | ACP stdio server. Its only own flag is `--login`. | Candidate: the shared ACP client built for Antigravity completed the handshake unchanged (observed). |
| `opencode serve` | "The v2 API and web server", the interface T3 Code uses over HTTP. | Not probed. It would need an HTTP client the app does not have. |
| `opencode run` | Runs OpenCode with one message. | Not probed. |
| `opencode models` | Prints one `provider/model` id per line; eleven `opencode/…` ids on this machine. | Candidate for the model check. Whether it proves a sign-in is not known. |
| `opencode auth` | Manages integrations and credentials. | The app starts no login (D-10). |
| `opencode session` | Lists, deletes and exports sessions. | Used here only to delete the probe sessions. |

## Background service (Observed)

OpenCode 2.x keeps a background server. The first `opencode` command of this
investigation started `opencode serve --service` as a detached process (parent
process 1) listening on a local port, and `opencode service status` printed
its address. It was not running before, and it kept running after the command
that started it had ended. The investigation stopped it with `opencode service
stop`.

- The root command has `--standalone` ("run with a private server instead of
  the background service") and `--server <url>`. `opencode acp` accepts
  neither: `opencode acp --standalone` printed the usage text and exited.
- `opencode acp` had one child process while a session was open, and exited
  with code 0 when its input closed.
- **Not known:** whether a Turn's commands run under the `acp` process or under
  the background service. This decides whether the app owns the processes it
  must end on Stop and on Quit, as it does for the other providers. It needs a
  live Turn to observe.

## Handshake (Observed)

- `initialize` with protocol version 1 returns protocol version 1,
  `agentInfo {name: "OpenCode", version: "2.4.2"}` and:
  - `loadSession: true`; `sessionCapabilities` with `additionalDirectories`,
    `close`, `delete`, `fork`, `list` and `resume`;
  - `promptCapabilities {embeddedContext: true, image: true}`;
  - `mcpCapabilities {http: true, sse: false}`;
  - `_meta {steering: {supported: true}}` on the result and
    `_meta {"opencode/child-session-updates": true}` on the capabilities;
  - one `authMethods` entry, `opencode-login`: "Run `opencode auth login` in
    the terminal".
- `session/new {cwd, mcpServers: []}` succeeded without an `authenticate`
  call. Its result holds `sessionId` (`ses_…`) and `configOptions`, and no
  `models` or `modes` fields:
  - `model`: a select of `provider/model` values, here the eleven
    `opencode/…` models, with `opencode/big-pickle` current;
  - `mode`: `build` ("the default agent; executes tools based on configured
    permissions") and `plan` ("read-only agent for exploring the codebase").
- No thinking-level option was offered for the current model. Whether one
  appears for models that have reasoning variants is not known.

## Compared with Antigravity

| Point | Antigravity 1.5.20 | OpenCode 2.4.2 |
| --- | --- | --- |
| ACP handshake, `session/new`, `configOptions` | observed | observed, same client code |
| Model catalog without a session | `agy models`, grouped by thinking level | `opencode models`, plain `provider/model` ids |
| Thinking level | its own setting | none seen yet |
| Permission modes | `default`, `accept-edits`, `auto`, `plan` | `build` and `plan` only; permissions come from OpenCode's own configuration |
| Steering a running Turn | no | advertised in `_meta.steering` (not tried) |
| Fork | no | advertised (not tried) |
| Where work runs | the `agy acp` process tree | not known; a shared background service exists |

## Still to observe

Each of these sends a model request and waits for the owner's word on a model
(D-63 covers only Claude Haiku 5.5 and GPT-6 Luna; this OpenCode offers
neither):

- the updates and the prompt result of a Turn, including usage;
- how the app's Manual, Accept edits and Full access can map onto `build` and
  OpenCode's permission configuration, and what a permission request offers;
- whether questions arrive as form elicitations, as Antigravity's do;
- Stop during a pending approval and during a command, and where the command's
  process lives;
- `session/load` in a fresh process, and whether it replays history;
- what steering and `opencode/child-session-updates` do;
- what a missing sign-in looks like.
