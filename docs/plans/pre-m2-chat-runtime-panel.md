# One-session work consolidated before M2: runtime lifetime, timeline and right panel

Status: active

Tracked in [GEN-245](https://linear.app/gencberke/issue/GEN-245); each part
below is one of its sub-issues. The owner's choices are
[D-62](../decisions.md#d-62-daily-one-session-work-is-consolidated-before-m2).
The plan was drafted on 2026-11-24 and rewritten the same day from the
[research findings](../reference/runtime-lifetime-and-right-panel-findings.md),
which corrected parts of the draft's diagnosis.

## Goal and user outcome

Before several Sessions are built on top of it, work in one Session with Codex
or Claude Code is calm, predictable and pleasant:

- A dev server or long command the agent started keeps running after its Turn.
  Its conversation row shows its output, and it can be stopped from the Session popover.
- When that work finishes, the provider may act on it by itself, and the
  Session says what it is waiting for meanwhile.
- A follow-up message does not pay the provider's start-up again, and a model,
  effort or permission change reaches the runtime that is already alive.
- Tool activity reads in plain language, a Turn folds into a quiet "Worked
  for" line with its changed files, and reasoning opens only when it has text.
- A file link in chat opens the file at its line in the right panel, beside a
  Project file tree, with one action for the external editor.

## What exists and what the research found

Read the [findings](../reference/runtime-lifetime-and-right-panel-findings.md)
for the evidence; in short:

- **Both providers can do it over the protocols we already use.** A second
  message on a live process, a background command that outlives its Turn,
  stopping one task from the client, live settings, and a provider that
  continues after a task ends were all observed on the installed CLIs. T3 Code
  already builds its sessions this way, so the behavior to copy exists (D-50).
- **Keeping a runtime is worth it.** Per message it saves about 2.5 s for Codex
  and about 0.5 s for Claude. The cost is idle memory: about 150 MiB for one
  Codex app-server, which can serve every Session, and about 275 MiB for each
  Claude process, one per Session.
- **Today everything is tied to the Turn.** The engine starts one provider
  process per Turn and ends its whole process tree at settlement
  ([D-31](../decisions.md#d-31-one-provider-runtime-per-turn)); nothing reads a
  runtime between Turns; the provider interface is one call per Turn; model,
  effort and permission are launch arguments for Claude; start-up recovery ends
  every owned process.
- **The timeline is closer than the draft said.** Adapters already send a
  structured action and the interface already words it and groups adjacent
  tools. What is missing: a Codex command that is not a read, list or search
  shows its raw shell line, a Codex file change is titled "Provider-reported
  file changes", Codex reasoning without text becomes an empty disclosure, and
  no changed-files rollup exists per Turn (the card is drawn, with no data).
- **The history layer stays.** It already keeps settled Turns folded and
  unchanging. It needs three targeted changes and one new ability: a row that
  stays live after its Turn settled.

## Scope

### Parts

1. **A provider runtime that outlives its Turn.** A new provider interface
   (open, send a Turn, events while idle, close) replaces one call per Turn in
   the engine and both adapters. The runtime is read while idle. Model, effort
   and permission changes are applied to the live runtime where the provider
   allows it and by replacing the runtime where it does not. Quit and start-up
   recovery keep ending every owned process, and the Session says truthfully
   what ended with the app.
2. **Background tasks and continuation**
   ([GEN-71](https://linear.app/gencberke/issue/GEN-71)). A background task is
   an entity of its Session with its own identity and lifetime: what started
   it, its state, a bounded output tail and Stop. A provider run with no user
   message becomes a legitimate Turn. The Session shows that it waits for a
   command or a subagent.
3. **A readable timeline.** Plain titles for every Codex command and file
   change, no empty reasoning disclosure, the left-aligned "Worked for" line,
   tables on the canvas, and inline image previews. Fixtures first.
4. **Changed files per Turn.** A checkpoint before and after each Turn feeds
   the "Edited N files" line, which opens Changes. Omit a Turn's file and line
   totals when overlapping Turns make the workspace diff ambiguous.
5. **History layer repairs.** One publication per streaming row and frame,
   removal of the raw-range mode that only tests call, no page for an empty
   collection, tool runs with a stable identity, and a failing test first for
   each of the three plausible defects in the findings.
6. **A tabbed right panel with Files**
   ([GEN-85](https://linear.app/gencberke/issue/GEN-85)). Tabs for Changes,
   Files and each open file, per Session. Files is a lazy tree and a
   read-only viewer over two new host commands. A file link opens there by
   default; a setting opens the editor directly.
7. **Background tasks in the interface**, on the entities of part 2. The owner
   decided on 2026-11-24 against a strip above the composer: the Session
   popover and the sidebar show running tasks, and the conversation carries a
   line about them. The tab D-62 first named is not drawn, and the owner
   accepted the set without it for now.
8. **A Session inspector popover**: environment and branch, context use, the
   changes summary and the background tasks with their Stop. What else it
   shows depends on what the engine can report truthfully.

9. **Parallel Sessions in one Project folder**
   ([GEN-257](https://linear.app/gencberke/issue/GEN-257)). Separate Sessions
   can start, follow up and drain their own queues in the same working tree.
   Requests, Stop and history belong to each Session. Changes shows the
   shared workspace. The owner added this scope on 2026-11-24.

### Exclusions

- A user-operated terminal and a simulator panel stay non-goals
  ([product](../product.md#non-goals)). Browser, side chat, computer use,
  delegation, worktrees and the app's MCP server stay later.
- Composer file mentions stay in M3 (D-45). Search across the workspace, file
  editing and file watching are not in this phase.
- "Outputs" as a list of files a Session produced
  ([GEN-86](https://linear.app/gencberke/issue/GEN-86)) stays in M3 until it is
  defined; the inspector does not depend on it.
- No replacement of the history store, no virtualizer for the outer viewport.

## Design questions the runtime spec settles

The spec for parts 1 and 2 answers these, following T3 Code where it has an
answer and returning to the owner where the proposal departs from it.

| Question | Proposal to test in the spec |
| --- | --- |
| How long is a quiet runtime kept? | Decided by the owner on 2026-11-24: 30 minutes, and at most 5 quiet Claude Code runtimes, the least recently used closing first. T3 Code keeps 30 minutes without a cap. A runtime with a live background task or a pending request is never closed for idleness. |
| One Codex app-server for every Session, or one per Session? | T3 Code shares one per provider instance. Sharing saves memory and start-up; it also means one crash or one cleanup reaches every Codex Session, and the owned-process record covers several Sessions. |
| What does a permission change do on Claude while a task runs? | T3 Code replaces the query for a permission change and blocks that while background work exists. `set_permission_mode` was observed to work on a live process, so the replacement may be avoidable. |
| Who continues after a Codex task ends? | Codex did not start a turn by itself. T3 Code starts one from the completion text. |
| What does Stop during a Turn do to tasks already running? | Observed on both: the Turn stops, the tasks survive. Decided: Stop ends the Turn only. Each background task has its own Stop. |
| Can Sessions use the same Project folder concurrently (D-30)? | Yes. A Session's runtime and active Turn do not reserve the folder. |
| What does an approval during a continuation look like? | It arrived over stdio on Claude with no user Turn open. It docks on the composer like any request. |
| How is task output shown for Codex? | Output arrived only at exit unless the model polled. The tail may be empty while a Codex task runs, and must say so. |
| What changes when the provider is updated or a profile changes? | A runtime started from the old executable or settings is closed first, as a quiet runtime is. |

## Edge cases every part must cover

| Scenario | Required behavior |
| --- | --- |
| The agent starts a dev server and ends its Turn | The Turn settles; the task stays alive, shows in Background tasks with its state and Stop, and the Session shows it is running. |
| A background task ends by itself | Its row shows the exit. Where the provider continues, a Turn without a user message appears and the Session shows it is working. |
| The user stops one task | Only that task ends; the runtime stays usable and other tasks continue. |
| The user sends a message while a task runs | The message goes to the live runtime; the task continues. |
| Stop during a Turn while an older task runs | The Turn is interrupted truthfully; the older task survives. |
| A quiet runtime passes its idle time | It closes without a notice; the next message resumes the provider conversation. |
| The model, effort or permission changes | The next Turn uses it, on the live runtime or a replaced one, and never silently on the old values. |
| A request arrives with no user Turn open | It is shown and answered like any request; nothing is answered on the user's behalf. |
| Quit with runtimes or tasks alive | Quit ends them all within its time limit. After relaunch the tasks show as ended with the app. |
| The app or a provider crashes | Start-up recovery ends what is left before any send; the Session says what was lost. |
| The provider is updated while a runtime is alive | The runtime is closed before the update; tasks are not silently carried into a different version. |
| A row of a settled Turn is still live | It keeps updating whether its Turn is folded, off-window or reloaded. |
| Reasoning arrives with no readable text | No disclosure opens to an empty body. |
| An unknown tool or event arrives | It becomes a readable generic row or a notice (D-29); the Turn continues. |
| A streaming Item becomes a saved Item | No jump, no duplicated or lost text; a failed send keeps the draft. |
| The reader scrolls up while a Turn streams | The position holds; following pauses and the jump-to-latest control appears. |
| A file link is clicked | The file opens in Files at its line. A deleted, binary, oversized or out-of-workspace file shows an honest notice. |
| A folder with thousands of entries is opened | The tree stays responsive; the listing is bounded and continues on demand. |
| Two Sessions work in the same folder | Both can send and follow up. Stop and approvals act on their own Session. Changes reflects both Sessions’ files, and overlapping workspace diffs supply no per-Turn totals. |
| A long conversation with several Sessions open | Settled Turns stay folded; idle runtimes are bounded; streaming stays within the [GEN-62](https://linear.app/gencberke/issue/GEN-62) budgets. |

## Order and dependencies

Nothing visible is built before its fixture is approved, and nothing in the
engine before its spec is agreed (D-50 decides when a spec is agreed).

1. **Now, in parallel:**
   - the spec for parts 1 and 2, with a new decision that replaces D-31;
   - the fixtures for part 3, the changed-files line, the task rows and waiting
     state, the tabbed panel with Files, and the
     inspector;
   - part 5 and the small adapter fixes of part 3, which depend on nothing.
2. **Part 1**, in slices that each leave `main` working: the interface and the
   idle reader with today's lifetime, then the second message on a live
   runtime, then live settings, then the idle rule.
3. **Part 2** on top of part 1, then **part 4**.
4. **Part 6** can start once its fixtures are approved; it does not wait for
   the engine. **Part 7** follows part 2. **Part 8** comes last.
5. **Measure and accept.** The release measurement is repeated, both providers
   are tried in the installed app, and M1 acceptance
   ([GEN-29](https://linear.app/gencberke/issue/GEN-29)) follows.

## Ownership, acceptance and checks

- **Lead and completion owner:** the session the owner talks to, named in the
  current summary of GEN-245. It reviews each part on the assembled app before
  the part goes to the owner.
- **Assignment by the owner (2026-11-24):** exploration and engine work go to
  GPT-6.2 Sol as subagents; design work goes to Claude Opus 5.5, with the lead
  taking the critical design points itself. Both started at medium effort;
  later the same day the owner raised both to high, after the first fixtures
  read as coarse. This assigns work; it grants no scope beyond D-62.
- **Path owners:** engine, runtime and adapters in `crates/sphyrna-runtime/`,
  `crates/sphyrna-engine/`, `crates/sphyrna-codex/`, `crates/sphyrna-claude/`,
  `crates/sphyrna-contracts/` and `apps/desktop/src-tauri/`; interface state,
  timeline and panel in `apps/desktop/src/`; specs, design and decisions in
  `docs/`. One writer at a time in `session-source.ts`,
  `session-controller.ts`, `session-screen.tsx` and `engine-connection.ts`.
- **Acceptance:** every row of the edge-case table is observed in the real app
  on both providers, with scripted providers for the repeatable cases and
  installed providers for daily use, and each visible surface matches its
  approved fixture.
- **Checks by impact:**
  - documents: `pnpm docs:check` and `git diff --check`;
  - engine and adapters: `pnpm check --quick`, `pnpm check:rust-boundaries`,
    `pnpm contracts:check` and the affected `pnpm test:engine --suite`;
  - interface: `pnpm check --quick`, `pnpm check:ui`, `pnpm test:app`,
    `pnpm --dir apps/desktop test`, the parity pairs, and only the native cases
    of the changed flow, announced first (D-48);
  - live runs with the two models of
    [D-63](../decisions.md#d-63-live-runs-with-claude-haiku-55-and-gpt-6-luna-at-medium-need-no-further-permission)
    where provider behavior is the question;
  - the release measurement ([GEN-62](https://linear.app/gencberke/issue/GEN-62))
    opens windows and needs the owner's word.

## Known decisions and open choices

- **Decided:** [D-62](../decisions.md#d-62-daily-one-session-work-is-consolidated-before-m2)
  (scope and choices) and
  [D-63](../decisions.md#d-63-live-runs-with-claude-haiku-55-and-gpt-6-luna-at-medium-need-no-further-permission)
  (live runs).
- **Answered by research:** one task can be stopped on its own on both
  providers; the history layer is repaired, not replaced; keeping a runtime
  saves real time.
- **Decided on 2026-11-24:** Stop leaves background tasks running. An
  already-started Claude continuation may run alongside another Session in
  the same workspace and is shown as working. Separate user-started Sessions
  may also work in that folder ([runtime spec](../specs/provider-runtime-lifetime.md#continuation)).
- **For the owner, now:** whether "Keep sessions running when the window
  closes" ([GEN-76](https://linear.app/gencberke/issue/GEN-76), M2) joins this
  phase, and the remaining fullness proposals
  ([GEN-246](https://linear.app/gencberke/issue/GEN-246)).

## Implementation review

- **Review required for Files, conversation links and reply images.** The
  renderer opens Files and Changes paths in the viewer and routes conversation
  file links to a tab or the committed General editor destination. A failed
  first folder read has an inline Retry, and an initially missing file can
  be retried in its tab. Reply images share the confined read boundary and
  render only verified raster data. Scripted desktop tests cover routing,
  save failure and Retry, range and column delivery, and image preview.
  Native WebKit interaction, comparison and performance evidence are
  outstanding. See [workspace files](../specs/workspace-files.md#implementation-slices-and-checks).

- **State:** `no blocking findings` for engine slices 1–7 (`d76d8b7..5461b15`);
  parts 4, 7, 8 and the remaining timeline parity check are not yet built or
  reviewed. On `main`: the history repairs (`46b75be`, `8702b51`), engine slices
  1 to 7 (`d76d8b7`..`7794d3e`), the `GEN-251` spec (`407ac80`), the `GEN-249`
  timeline Turn line, canvas tables and live/settled tool wording (`c7ce104`,
  `1f226b2`), and the independent review fixes (`5461b15`): a follow-up uses the
  Session's live runtime (30 minutes quiet, at most 5 quiet Claude runtimes),
  Codex shares one app-server per instance, two Sessions can work concurrently
  in the same folder (`c049b14`, `55e3f5a`), and background tasks plus
  provider-origin continuations are verified on scripted and installed Codex
  and Claude.
- **Last review:**
  - Design drawings: independent review on 2026-11-24; broken and inconsistent
    states fixed in `7c427ac`.
  - Engine slices 1–7 (`679a9a28..94784de8`): independent read-only review on
    2026-11-24 by GPT-6.2 Sol (`medium`, Codex), coordinated by Gemini 4 Neon
    (Antigravity, thread `f70a01fe-162b-4c28-b3eb-e422cc0b74d7`). Found three
    issues: P0 Claude missing write-time prompt guard on stale attachments, P1
    shared Codex Stop-all fallback reporting `stopped` without confirming
    `thread/backgroundTerminals/clean`, and P2 queue mutations leaving
    `waitingForBackgroundTasks` stale in `sessionControlChanged`. All three were
    fixed with failing-first regression tests in `5461b158` and verified with
    15/15 quick checks on assembled `main`
    (`artifacts/check/2026-11-24T19-14-49.002Z`).
- **Open findings:**
  - From the design review, left for the UI builds: the wide table now has a
    focusable scrolling region and an edge cue in source (native check pending);
    the popover's static rows need selectable text (Phase 2); the held queued
    message needs to preserve attachments and captions from the approved tray
    (Phase 2); and hover, focus and motion were not seen in pictures.
  - Known installed-provider limits recorded on `GEN-248`: switching to a
    different installed Claude model or effort has scripted coverage only, and
    shared Codex post-crash startup reaping relies on the shared durable
    ownership record tests rather than a separate crash-relaunch artifact.

## Phase progress · 2026-11-24

- **Phase 1 complete on `main` (`5461b158`, 15/15 quick checks at
  `artifacts/check/2026-11-24T19-14-49.002Z`).** Landed `docs/specs/turn-changes.md`
  (`407ac80d`, `GEN-251`), finished approved live/settled tool run summary
  wording (`1f226b2b`, `GEN-249`), completed the independent engine review of
  slices 1–7 and fixed all three findings (`5461b158`), and closed `GEN-248`.
- **Phase 2 active (`GEN-71` UI + `GEN-255` Session inspector).** Package 2A
  wires the engine-to-client background tasks seam (`Turn.backgroundTaskId`,
  `SessionControlState` checkout/task flags, `BackgroundTasksSource` and
  scripted app tests); Package 2B follows on top to connect `BackgroundTaskRow`,
  `BackgroundTaskEndLine`, sidebar `background` state, held `QueuedMessages`
  and `SessionInspector`.
- **Conversation and Files.** Phase 3 connects `GEN-251` per-Turn changed
  files. Phase 4 connects the tabbed side panel, Files, conversation links and
  the inline image previews (`GEN-253` / `GEN-85`). Phase 5 covers final review,
  `GEN-62` measurement and `GEN-29` M1 acceptance. Native visual parity comparisons
  wait for owner window permission (D-48).
