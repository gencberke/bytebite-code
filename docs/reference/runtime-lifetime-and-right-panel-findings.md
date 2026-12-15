# Runtime lifetime, background work and right panel findings

Research of 2026-11-24 for the consolidation of one-session work before M2
([GEN-245](https://linear.app/gencberke/issue/GEN-245),
[plan](../archive/pre-m2-chat-runtime-panel-2026-12-07.md)). These are observations, not
ByteBite Code behavior and not acceptance. Four read-only investigations by GPT-6.2
Sol subagents, led by Claude Fable 5.2.

Raw evidence (driver scripts, 28 JSONL transcripts, the generated Codex schema)
is local and ignored by Git under `artifacts/research/pre-m2-provider-spike/`;
its absence elsewhere is not a failed check, and the runs can be repeated under
[D-63](../decisions.md#d-63-live-runs-with-claude-haiku-55-and-gpt-6-luna-at-medium-need-no-further-permission).

## Installed providers

Observed on macOS with Claude Code 2.1.330 (`claude-haiku-5-5`, medium) and
Codex CLI 0.171.0 (`gpt-6-luna`, medium), over the protocols the adapters use:
Claude `-p` with stream-json on stdin and stdout, Codex `app-server --stdio`.
The vendored Codex schema is 0.167.0; the calls below marked experimental need
`experimentalApi: true` at `initialize`.

| Question | Claude | Codex |
| --- | --- | --- |
| Second message on the same process | Works; the process stays alive while stdin is open | Works; a new `turn/start` on the same app-server and thread |
| Send to first text, warm, median of 5 | 1.13 s | 1.41 s |
| Process start to first text, cold with resume, median of 5 | 1.63 s | 3.95 s |
| Idle memory 30 s after a Turn, process and children | 276 MiB | 149 MiB |
| The same with one background command | 363 MiB | 187 MiB |
| A background command survives the end of its Turn | Yes | Yes (unified exec) |
| Frames that describe it | `system/background_tasks_changed` (snapshot), `task_started`, `task_updated`, `task_notification`; the tool input carries `run_in_background` | `commandExecution` item with `processId` and `source: unifiedExecStartup`; `thread/backgroundTerminals/list` (experimental) |
| Output while it runs | `get_task_output` control request returns the bytes so far; an output file path is also given | Output deltas arrived only when the command exited, in a run where the model did not poll |
| Stop one task from the client | `stop_task` control request with the task id; the process stays usable | `thread/backgroundTerminals/terminate` with the process id (experimental); `clean` ends all of a thread's |
| The OS pid of a task | Not reported | Reported as null |
| The provider continues by itself when the task ends | Yes: a new assistant run with no user message, ending in a `result` whose origin is `task-notification` | No new turn within 13 s of the exit; the exit completes the original item |
| A permission request during that continuation | Arrived over stdio and was answered | Not applicable |
| Stop of a later Turn while an older task runs | The task survives and the process takes the next message | The same |
| Settings on a live process | `set_permission_mode`, `set_model` and `apply_flag_settings` (effort) are accepted between Turns and during one; `set_effort` is not a request | `turn/start` carries model, effort, sandbox, approval, working folder and collaboration mode |
| One process for several conversations | One process per conversation | One app-server ran two threads in two folders at once |
| stdin closes | The task finishes, the provider runs its continuation, then exits | The app-server and the task end within 2 s |
| SIGTERM to the provider | The task tree is gone within 2 s | The same |

A follow-up Codex probe ran `/bin/sleep 8` with a ten-second tool wait.
While the caller was waiting, the command had a unified-exec process ID and
appeared in the terminal roster. Its command Item completed before the next
model message. In the native L6 run the yielded command stayed live through
the model's next message and the end of the Turn. The foreground trace is
`x-foreground-task-classification.jsonl` under the evidence directory above.

Not verified: a change to a different model or effort on a live process (the
live runs were held to the two authorized models), the resume cost of a long
conversation (the samples resumed a short one), and how identical command lines
map to task ids by process inspection.

One unrelated observation: Claude's model catalog lists Haiku 5.5 under the
value `haiku` with the resolved id `claude-haiku-5-5`. A check that compares
the selected value with the full id would reject it on this catalog.

## T3 Code

Read at the pinned commit `bbdc7dca`, under `apps/server/src/orchestration-v2/`,
`packages/shared`, `packages/client-runtime` and `apps/web`.

| Topic | What T3 Code does |
| --- | --- |
| Runtime lifetime | A provider session outlives a turn. It is released after 30 minutes idle; pending work holds it for up to four hours without activity, and provider activity restarts that count. No cap on the number of sessions (`ProviderSessionManager.ts`). |
| Codex | One app-server per provider instance serves every thread; an idle thread can be unloaded while the process stays (`CodexAdapterV2.ts`). |
| Claude | One Agent SDK query per thread, reused by a compatible later turn and resumed when it is gone (`ClaudeAdapterV2.ts`). |
| Settings | Evaluated for the next turn. Codex sends them on `turn/start`. Claude applies model and effort to the live query; a permission change closes and resumes the query, and that replacement is blocked while the process has background work (`ProviderSessionTransitionPolicy.ts`). |
| Background work | Codex keeps settled turn contexts for late command events; Claude consumes the task frames and roster. After the turn settles, a strip above the composer still shows Running or Waiting with the task's label and elapsed time (`ThreadActivityBanners.tsx`, `orchestrationV2PendingBackgroundWork.ts`). |
| Stop | The adapters can stop one task (`thread/backgroundTerminals/terminate`, SDK `stopTask`). The interface offers only a thread-wide Stop for ordinary commands. |
| Continuation | Claude's own wake-up is drained from the same query. For Codex, T3 Code itself starts a new turn from the completion text. Both arrive as an agent-created message with a notification row in the timeline (`ProviderContinuationService.ts`). |
| Quit, crash, restart | Quit releases provider sessions. Startup recovery marks interrupted background work cancelled and may queue a continuation. Closing the last window keeps the app running on macOS. |
| Tool wording | Adapters send typed items; shared code words them ("Ran command", "Read file", "Searched … in …") and the timeline groups them ("Read N files", "Ran N commands") and folds finished work into "Worked for …". Reasoning with no text is hidden. |
| Changed files per turn | A checkpoint before and after each run, compared with Git; the card shows the file count with added and removed lines and opens the diff tab (`CheckpointCaptureService.ts`, `CheckpointService.ts`). |
| Files | A Files tree and file tabs in the right panel; a file link in chat opens the file at its line, with the external editor in the link's menu. Pierre Trees 1.0.0-beta.6 and Pierre Diffs' file renderer. Directories load one at a time and refresh after workspace changes; no watcher for the tree. |
| Right panel | A reorderable tab strip per thread (diff, Files, File, browser, device, terminal, pull request, side chat), with a separate thread details popover. No background task tab. |
| Long threads | Server-paged history (10 user turns, 75 items, 1 MiB per page) merged into a client projection and virtualized with LegendList; about 7,800 lines for timeline, follow, state and paging, without row renderers and tests. |

## Orca

`../orca` was absent on 2026-11-24. A sparse checkout at
`../sphyrna/work/references/orca`, commit `fced292c`, was read instead; the pin
in the [reference index](README.md) is `668089d6`. Orca has its own virtualized
file explorer on TanStack Virtual with lazy directories, Git-status and ignored
marks and leased file watches, a Monaco editor, and a live background task
strip in chat with Stop on each row where the provider can.

## The client history layer

An independent audit of `apps/desktop/src/app/session-history-state.ts`,
`history-*.ts` and the rendering beside them on `de95360`. `pnpm test:app`
passed 248 of 248 and `pnpm --dir apps/desktop test` 77 of 77.

- **Keep** bounded paging, the sequence and revision fences and the byte
  budget. Settled Turns already fold, off-window ranges are released and
  reloaded, and the measured streaming gains came from Markdown and layout.
  Nothing attributes the remaining memory overage to this layer.
- **Three seams worth removing.** A streaming row with a leased body is
  published by two paths (the row's frame schedule and the text hook), so a
  long body can render more than once per frame; the existing test covers only
  inline text. Independent raw-range retention has no caller outside tests.
  Tool runs are grouped from the rows that happen to be loaded, so two runs
  around an unread separator can look like one and then share a React key.
- **Three plausible defects**, read from the code and not reproduced: a
  non-final assistant message is remounted when its Turn settles; a reader
  inside a long receipt may not get that position back after a gap; and near
  the cache limit a refresh can fail admission repeatedly because the frozen
  display still holds its share.
- **What the phase needs from it.** Turn settlement, row liveness and viewport
  residency must be independent. The store can already update a loaded Item in
  an older Turn, but rendering ties liveness to the Turn: settled work folds
  and releases its page, a running child of a settled Turn shows as unknown,
  and paging switches from latest to first. A Turn without a user message
  needs a contract change: `TurnOverview.userMessage` is mandatory and the
  engine treats its absence as a corrupt record.
- **Not worth it now:** a normalized store, a virtualizer for the outer
  viewport, or one string per body. Each is a high-risk migration without
  evidence that what it replaces dominates cost.

## File tree and file viewer

Bundle figures are minified and gzipped, with React external; they estimate
dependency weight before app code. Native WebKit behavior is not yet tried, so
every row below is a candidate for a prototype, not an adoption.

| Need | Candidate | Size | Notes |
| --- | --- | --- | --- |
| Tree | Headless Tree 1.8.1 with TanStack Virtual 3.14.28 (MIT) | about 17 KiB | Flat ARIA rows, keyboard, type-ahead and controlled expansion, with our own markup. In 1.8.1 a rejected children load skips its loading cleanup, so the app owns fetch and retry state. Focus on a row outside the window must be coordinated. |
| Tree | Pierre Trees 1.0.0 (Apache-2.0) | about 69 KiB | What T3 Code uses. Windowing, search and status marks built in; styled through CSS variables inside a shadow root. The fallback. |
| Tree | React Arborist 4.0.1, React Complex Tree 2.6.4, hand-rolled | 30, 15, 0 to 11 KiB | Rejected: imperative expansion state, a superseded library, and tree semantics we would own. |
| Viewer | Pierre Diffs 1.6.4 `CodeView`, already installed | about 29 KiB more | Windowed lines, scroll to a line or range, selected lines, wrap. Reuses the shipped highlighter. Highlighting a whole large file is the cost: start with a cap of 1 MiB and 20,000 lines and show plain text around the requested line beyond it. |
| Viewer | CodeMirror 6, Shiki directly, Monaco 0.58.0 | about 130, 69 and 724 KiB | CodeMirror only if find across the whole file becomes central; Monaco rejected for weight. |

Host side: list one directory at a time with a bounded page; read a file
through a handle opened relative to the Session's workspace, without following
symlinks out of it (`rustix` `openat`); mark ignored entries with batched
`git check-ignore`; refresh the open file and expanded folders after a Turn, on
window focus and on request. File watching (`notify` 9.0.0) is deferred until
something needs live updates between those moments. Two new host commands are
enough, a directory listing and a file read; opening the editor exists.
