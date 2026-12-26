# Glossary

The words this project uses, in code, docs and conversation. Most are adopted from T3 Code so its documents stay readable next to ours; where we differ, the last column says so.

A term listed here does not mean its capability is in scope. Scope is decided in [t3code-inventory.md](reference/t3code-inventory.md).

## Conversation

| Term           | Meaning                                                                                                   | Note                                                                                  |
| -------------- | --------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| Project        | A workspace record rooted at a directory.                                                                 |                                                                                       |
| Workspace root | The project's base directory.                                                                             |                                                                                       |
| Workspace      | The directory a session works in: a project's workspace root, a worktree, or a folder without a project.  | Docs and contracts use this for the folder a provider runtime is started in.         |
| Managed workspace | A folder ByteBite Code creates for a Session started without a Project. | [D-39](decisions.md#d-39-m1-mock-coverage-and-owner-refinements). |
| Worktree       | A separate Git checkout a session can use instead of the project's main checkout.                          |                                                                                       |
| Workspace choice | Where a draft in a Git folder starts work: the current checkout, a new worktree from a base branch, or an existing linked worktree. | T3 Code: the branch toolbar's environment mode. [Session worktrees](specs/session-worktrees.md). |
| Worktree binding | A Session's record of the linked worktree it works in: the repository, the path, who made it (created or reused) and its state (provisioning, ready or not created). | T3 Code keeps `worktreePath` and `branch` on the thread. [Session worktrees](specs/session-worktrees.md). |
| Session        | The durable conversation and work history in a project or directly in a folder. It outlives any provider process. | T3 Code calls this a Thread (D-15). |
| Archive | Hide a quiet Session from the active Session and Project lists while keeping its history readable. Manual from the Session menu, or automatic after the inactivity period. Restore returns it. Archive never interrupts work. | T3 Code archives threads and separately "settles" inactive ones; ByteBite Code uses Archive for both, with a reason (manual or inactivity). [Session archive](specs/session-archive.md). |
| Inactivity period | The whole number of days (1 to 90) after which an unpinned, quiet Session is archived automatically; Off by default. | T3 Code: `sidebarAutoSettleAfterDays`. |
| Draft | The New session before its first message: the workspace or Project, provider instance, model, effort and work modes chosen for it, plus the composer text. The engine holds its settings (`DraftState`, with a work-mode revision a first message must match); the composer holds its text. | Not "setup", which means provider setup. [Session lifecycle](specs/session-lifecycle.md). |
| Turn           | One run of work in a Session, begun by a user message or a background task continuation.        | T3 Code's contracts call this a Run. ByteBite Code uses Turn (D-12). |
| Attempt        | One execution of a turn by a provider. A turn gets a new attempt when it is retried or restarted.         | T3 Code: RunAttempt.                                                                  |
| Item           | One entry in a session's timeline: user message, assistant message, reasoning, tool call, command, file change, approval request, checkpoint, notice, error. | T3 Code: TurnItem.                              |
| Session tab    | A tab on the main frame's top row showing an open Session, or the New session draft. It is view state of the window, not a stored record. | T3 Code has no tabs; ByteBite Code takes Capy's window tabs (one strip). |
| Side panel     | The panel on the right of the main frame beside a Session. Its tabs hold Changes, Files and each opened file; each Session remembers its own, across restarts. | T3 Code's right panel, per thread; ByteBite Code lists only the tools it has. |
| Notification | A platform notification (macOS notification / Windows toast) ByteBite Code shows while it is in the background, when a Session completes or fails or waits for an approval or an answer. At most one per Session; the Dock badge (macOS) or taskbar overlay (Windows) counts those shown, and clicking one opens its Session. | T3 Code's desktop notification, without its sound or in-app toasts. [Notifications](specs/notifications.md). |
| Work dock | The area above the composer for active work controls and feedback, including the queue, tasks and pending Requests. | See [surfaces](design/surfaces.md). |
| Queued message | A message sent while a Turn works, kept in the Session's durable queue with its captured model, effort and work modes, and started as the next Turn in order. It can be edited or deleted until it starts. The queue tray above the composer shows the queue. | [Queued messages](specs/queued-messages-draft.md). T3 Code: queued runs. |
| Paused queue | A queue holding its waiting messages after Stop, a failure or a restart until the user chooses Resume; the Session shows Queue paused. Also called a held queue. | [D-51](decisions.md#d-51-queued-work-pauses-on-stop-and-recovery). |
| Steer | Send guidance into the working Turn instead of waiting for it to settle, where the provider supports it. | [Steer an active Turn](specs/session-continuation.md#steer-an-active-turn). |
| Limited Session | A Session whose latest Turn the provider stopped because the account's usage allowance ran out (a limit failure). Its notice shows the reported reset and Resume. | [Limit recovery](specs/limit-recovery.md) (GEN-72). T3 Code: limited thread. |
| Resume at reset | Arm a Limited Session to continue once, by itself, at the reset the provider reported. Cancel clears it; the setting Resume after usage limits arms every new limit. | [Limit recovery](specs/limit-recovery.md). T3 Code: auto-resume. |
| Request        | Something the agent is waiting on from the user: an approval or a question. It is pending, resolved, expired or cancelled. | T3 Code: RuntimeRequest.                                             |

## Shell

| Term | Meaning | Note |
| --- | --- | --- |
| Chrome | The darker part of the window: the sidebar with the window's controls and the status bar. It recedes behind the work. | Capy's frame ([D-53](decisions.md#d-53-capys-frame-and-a-tone-based-design-system)). |
| Window bar | The bar across the top of the window: the traffic lights, the sidebar toggle, the Session tabs and the Session's actions. On macOS (and the approved frame) the window has no native title bar; Windows currently uses the system title bar. | Older docs say "titlebar". |
| Inset panel | The one edgeless panel with rounded corners that holds the work: the conversation, the side panel, the settings pages. | `surface-panel` in the [style guide](design/STYLEGUIDE.md#surfaces). |
| Status bar | The sidebar's foot: a row of icons, each naming its state in its tooltip. | Shows only what the app can back. |
| Keep awake | The status bar control that keeps the computer from idle sleep (macOS IOKit assertion, Windows power request): On, Agent (while a Session is working) or Off, the default. | [Resource usage and Keep awake](specs/resource-usage-and-keep-awake.md); R7. |
| Scene | What moves behind New session, and beside conversations when chosen, drawn in characters: Ocean, Orbit, Koi pond, Meadow and Migration from data files, Worm Road painted by the app, or a file of the user's own. | `components/brand/scene-backdrop.tsx`, `scenes/` ([D-98](decisions.md#d-98-new-session-offers-five-scenes)). |
| Ocean scene | New session's default scene: the ocean from above in characters, with ByteBite and the crew swimming, quiet around the greeting and composer. | `components/brand/scenes/ocean.json` ([D-68](decisions.md#d-68-the-ocean-scene-replaces-the-turn-sketch-behind-new-session)). |
| ByteBite | The app's hammerhead character: the mark, the icon and the nearest swimmer in the ocean scene. | Poses: Turn, Glide, Rest, Circle, Dive, Rise. |
| Crew | ByteBite's companions, each drawn once from its silhouette: Manta, Tide, Kali, Puff, Bala, Thres, Reef and Lumo. | Proposed cast for Bots; until then the scene and fixture sheets. |
| First run | The steps an empty store shows before the app opens: a welcome, the agents on this Mac and a few basics. Finishing it is saved; it shows once. | Code says onboarding (`components/onboarding/`); T3 Code's welcome page ([surfaces](design/surfaces.md#first-run)). |

## Providers

| Term              | Meaning                                                                                                                   | Note                                                                 |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| Provider          | An agent runtime the engine controls, such as Codex or Claude Code.                                                       | "Harness" means the same thing in conversation; code says provider.  |
| Driver            | The integration for one kind of provider.                                                                                 |                                                                      |
| Provider instance | One configured provider with its own settings. Several instances can use the same driver.                                 |                                                                      |
| Provider profile | A named record for managing a provider instance and its configuration directory. | [Provider registry](specs/provider-registry.md#named-provider-profiles). |
| Removed provider | A provider the app comes with that the user took out of the list. It keeps its instance, so adding it back continues its Sessions. | [Provider registry](specs/provider-registry.md#removing-a-provider). |
| Provider update | An upgrade of a provider's installed executable through the installer that owns it. | [D-54](decisions.md#d-54-provider-versions-follow-t3-code). |
| Compatibility floor | The minimum supported version of a provider. Older versions show a warning. | [Version policy](specs/provider-checks.md#version-compatibility). |
| Known-broken release | A provider version explicitly listed as unable to run compatible work. The draft stays available when a send is refused. | [Version policy](specs/provider-checks.md#version-compatibility). |
| Usage limits | A provider account's plan allowance windows, such as a 5-hour and a weekly window: the share used and when each resets, as the provider reports them. | Not Turn usage (tokens and context). [Usage limits](specs/usage-limits.md). |
| Usage history | Token use and estimated API-equivalent cost over a period, read from each provider's own session history on this machine. | An estimate, never a bill. [Usage history](specs/usage-history.md). |
| Adapter           | The boundary that translates a provider's native protocol into the engine's operations and events.                        |                                                                      |
| Capabilities      | What a provider instance can do (resume, fork, roll back, steer a running turn, and so on). The engine branches on these. | Never branch on a driver name.                                       |
| Provider runtime  | A live provider process or runtime attached to a session. It can stop and be resumed without affecting the session. | Not the durable conversation. T3 Code: ProviderSession (D-15). |
| Provider conversation reference | The provider's own handle for a conversation, kept so a provider runtime can resume it.                                            | A reference, never an identity. Identity is always ours. T3 Code: ProviderThread (D-15). |
| Background task | Work a provider keeps running after the tool call that started it has returned, such as a dev server. It belongs to its Session, not to the Turn that started it. | [Provider runtime lifetime](specs/provider-runtime-lifetime.md#entities). T3 Code: pending background work. |
| Turn origin | Whether a Turn began with user input or from a task ending on the provider. | A provider-origin Turn has no user message. [Provider runtime lifetime](specs/provider-runtime-lifetime.md#entities). |
| Model selection   | Provider instance, model and options chosen for a turn.                                                                   | Each turn records its own; a session stays with its provider in the currently planned releases.            |
| Runtime mode      | The session's permission policy: how much the agent may do without asking.                                                 |                                                                      |
| Interaction mode  | How the agent approaches the task, such as planning first. Separate from permission policy.                               |                                                                      |
| Work mode | The runtime permission mode and interaction mode selected for a message. | Both choices are captured when a Turn or queued message is accepted. |
| Skill             | A named, reusable instruction set a provider offers, chosen from the composer's `/` menu and sent with a message (P18).   | Not a provider command, and not one of ByteBite Code's: it adds none. |

## Engine

| Term            | Meaning                                                                                                    |
| --------------- | ---------------------------------------------------------------------------------------------------------- |
| Engine          | The Rust core that owns all state and drives providers. It has no UI dependency.                           |
| Contracts       | The types shared by engine and UI: ids, entities, commands, events, snapshots.                             |
| Command         | A request to change state. Accepting it does not mean its side effects have finished.                      |
| Event           | A sequenced live observation of an entity change or appended content. Events are not stored (D-27).                                              |
| Decider         | A pure command-to-change function in the reference architecture; not a separate component in the current engine.             |
| Projection      | The persisted current state of an entity. The engine stores entity rows and command receipts together (D-27).  |
| Outbox effect   | A recorded side effect in the reference architecture. ByteBite Code does not retain process-bound effect intents (D-27). |
| Command receipt | A durable record of a command's result, so a retried command is not applied twice.                         |
| Snapshot        | Current state of a session or of the session list, with the sequence number it is valid at.                  |
| Session summary | What the snapshot sends to the UI for each Session (`SessionSummary`). The stored Session record (`Session`) is what the engine keeps and must still read from older saves; history is read by page, through neither. |
| Session control state | Current latest-Turn, runtime and actionable-Request state, independent of the visible historical page. Bounded-history control contract; acceptance state is recorded separately. |
| History page | A bounded ordered read of Turn overviews or a Turn's Items/Requests, with explicit coverage and older/newer boundaries. |
| Turn overview | Bounded Turn metadata and authoritative message references/counts used without loading all of its work. |
| History cursor | An opaque engine-issued boundary for reading a history collection; it is not a provider reference or a loaded-array index. |
| History text | A versioned historical text field available in bounded UTF-8 chunks, including a message, command output or diff. |
| Reading anchor | A visible entity/content position plus its viewport offset, held by the UI to preserve the user's place. |
| Fake provider   | A scripted provider used in tests. It replays a fixed sequence of adapter events.                          |

## Agents

| Term | Meaning |
| ---- | ------- |
| Agent endpoint | The app's one local MCP server, `bytebite-code`, through which an agent in a Session calls the app's tools (`start_session`, `send_message`, `delegate` and the rest) on every provider. Each attachment gets its own Session credential, and the endpoint takes the calling Session from it alone. [Session delegation](specs/session-delegation.md#agent-endpoint) (D-72); T3 Code: orchestrator MCP server. |
| Bot | A proposed persistent agent with its own role and history, able to remember previous work, perform tasks such as research and review, use the computer, and be active or idle. Sessions can mention bots by name and communicate with them; bots can communicate with sessions and create sessions. Detailed lifecycle and design remain open; “Bot” is a provisional name. |

## Work history

| Term       | Meaning                                                                                       |
| ---------- | --------------------------------------------------------------------------------------------- |
| Checkpoint | A saved workspace state used for diffs and revert, stored as a hidden Git ref.                |
| Baseline   | The checkpoint taken before the work being compared.                                          |
| Changes    | The workspace's current uncommitted changes (D-43); not a claim that the provider authored them. |
| Turn diff  | Historical/future comparison of one Turn's workspace boundaries; not the initial Changes UI (D-43). |
| Revert     | Returning a session and its workspace to an earlier checkpoint. Later turns are rolled back.   |
| Switch     | Changing model or supported options inside a session.                                                   |
| Restart continuation | A new Turn offered after an unexpected restart to check and continue eligible interrupted work. |
| Handoff    | A context summary transferred between sessions. The owner deferred transferring a fork result back to its source. |
| Fork       | A new session that starts from a point in another session.                                      |
| Fork point | A completed Turn through which a fork inherits the source conversation. [Session fork](specs/session-fork.md). |
| Unsent fork | A fork without its own provider conversation. It shows history through the fork point. A refused opening attempt can also leave a failed Turn. |
| Bring back | Proposed. Stage a fork's work since its fork point as context for the source's next message. T3 Code: merge back. [Session fork](specs/session-fork.md). |
| Compaction | The provider replacing its context for a conversation with a summary of it; the saved history is unchanged. Started by `/compact`, or by the app: before an idle Session's prompt cache expires (While you're away), or before the next message to a stale Session (When you return). It runs as a compaction Turn whose notice shows its state. [Compaction](specs/idle-compaction.md). |
| Stale Session | One whose latest context is at least 200,000 tokens and whose latest Turn settled at least 70 minutes ago; unless the setting is Never, it compacts before the next message. [Compaction](specs/idle-compaction.md). |
| Subagent   | Work a turn delegates. Provider-native subagents live inside the provider; a delegated task is a child session the engine owns, on any provider. |
| Child      | A subagent as its parent Session records it: title, state, progress, result and its own activity, under the Turn that launched it, shown there as one compact line that opens its detail in the side panel's Subagents tab. Provider-native or delegated ([provider subagents](specs/provider-subagents.md); T3 Code: subagent node). |
| Delegated task | Work an agent hands to a child Session through the app's `delegate` tool: a brief, a child Session on a chosen provider and model, and an outcome owed once to the parent's agent, which follows and cancels it with `task_status` and `task_cancel`. Only a Session the user started delegates. [Session delegation](specs/session-delegation.md); T3 Code: app-owned subagent task. |
| Result delivery | The lifecycle of a settled delegated task's outcome for the parent agent. See [delivery and uncertain attempts](specs/session-delegation.md#result-delivery). |
| Agent message | A message one Session's agent sends to any Session, its own included, through `send_message`; the recipient's history or queue records which Session sent it. [Session delegation](specs/session-delegation.md#messages-between-sessions). T3 Code: thread send. |

## Journey development

| Term | Meaning |
| --- | --- |
| Journey | A connected product flow with states, transitions and cross-surface consequences; the unit of development and acceptance. |
| Mock mode | Retired by D-56 and removed under GEN-173. The former development entry that ran the shared product UI on the mock world. Appears only in historical records. |
| Real mode | Product operation backed by the engine, storage and actual providers; exposes only supported capabilities. |
| Source | Domain data/action boundary consumed by application controllers; `real-source` implements it, and app tests drive it over a scripted connection. |
| Mock world | Retired by D-56 and removed under GEN-173. The former in-memory set of simulated entities behind mock mode, a second implementation of product behavior. Appears only in historical records. |
| Scenario | A reproducible starting world, capability profile and scheduled external behavior. |
| Capability profile | The operations and availability represented by a scenario or source. |
| Dossier | A journey's evidence-qualified research, proportional to the choices and implementation ahead. |
| Accepted reference | Owner-accepted fixture or historical mock journey identified by commit, state/scenario, capability profile where applicable, and captures. |
