# Settings storage

Status: agreed

The settings mechanism and
the `sessionView` data contract are implemented. `appearance` and `sidePanels`
are connected end to end. The desktop settings source connects `sessionView`,
`general.autoContinue`, `titleModel` and `editor` to the same store.
[GEN-25](https://linear.app/gencberke/issue/GEN-25) records the native
Sessions and Transcript persistence and failure recovery cases.

## Purpose and boundary

The engine owns a durable collection of settings in the same SQLite store as
history. A setting has a non-blank string key and a JSON value. An absent key is
distinct from a stored JSON null. The generic store does not validate or apply
individual setting values. Settings definitions must not
put provider credentials or private CLI configuration in this store, consistent
with [durable history](durable-history.md); the generic E1 seam cannot identify
or enforce that restriction on arbitrary values.

## Read, write and recovery

- Reading returns public saved settings in key order with the engine sequence at
  the read. Clients subscribe and use the sequence fence to reconcile changes
  around a read, as for Session detail.
- Saving replaces one value; clearing removes one key. Clearing an absent key
  and saving an unchanged value succeed without publishing a settings change.
  A blank key is rejected. Accepted changes publish a sequenced update only
  after the value and command receipt commit together. Retries of a command id
  return its original receipt, including after restart, without another change.
- The window shows appearance and side panel choices immediately and sends each
  key's saves in the order the choices were made. A pending save on either key
  leaves the other settings free to save.
- Migration creates an empty settings table without changing existing Projects,
  history, receipts, owned runtimes or their sequence. All migration steps from
  an earlier schema share one transaction. A failed migration preserves the old
  store and reports an error.
- A failed write publishes no settings change, leaves the last committed values
  readable for the current engine, and follows the existing storage-error policy:
  reject further commands and release active runtimes best-effort. A store that
  cannot be opened, including malformed saved settings, reports an error rather
  than returning an apparently empty settings collection.

## Defined keys

- `appearance` ([GEN-47](https://linear.app/gencberke/issue/GEN-47)): the typed
  `AppearancePreferences` value in `bytebite-code-contracts` (mode, color theme, provider
  colors, contrast, translucency, motion, New session scene with its movement, strength, share behind text and use in sessions, font and text sizes). Missing or unreadable
  fields use their defaults (System, Neutral, provider colors on, Standard contrast,
  transparency off, Full motion, the ocean scene at Normal movement and Standard strength, clear of text and not in sessions, system font, 14 px UI and 12 px code), so a value from another
  version never blocks startup. A scene of the user's own is saved by its file name in the
  `scenes/` folder ([D-98](../decisions.md#d-98-new-session-offers-five-scenes)). The UI saves the choices with `saveSetting` and applies
  them to the page. The host reads the setting at
  startup, updates native light/dark when mode changes, and replaces the native
  material only when the transparency choice changes.
  On macOS, Off uses an opaque native window backing. Enabling a material makes
  the window non-opaque so the material can show through the selected surfaces;
  its backing is the window color at 1% alpha, not clear, because fully clear
  pixels in a shadowed non-opaque window make WindowServer redraw it continuously
  at rest ([GEN-228](https://linear.app/gencberke/issue/GEN-228)).
  A late result from an older save cannot replace a newer pending draft or its feedback.
  No secrets.
- `sidePanels`: each Session's side panel by Session id,
  `{ open, tabs, activeTabId }` (where tabs hold singleton `changes`, `files`,
  `subagents`, per-file `file` tabs and `new`; the native app adds
  `preview: true` to the one file that the next file replaces, which the Tauri
  app reads as an ordinary tab), so a restart reopens every
  Session on the panel tabs it left, as T3 Code keeps its right panel per
  thread. View state: an entry that does not decode is dropped, a legacy
  `{ open, tool? }` entry migrates `changes` to a Changes tab and any other
  tool to a New tab, a save leaves out Sessions that no longer exist, and a
  failed save changes nothing on screen. An archived Session keeps its entry
  for reading and restore. A deletion removes the entry when its event arrives;
  after connecting, saved ids missing from the active list are looked up in the
  archived list once, and those found in neither are removed. A failed or
  incomplete archived read removes nothing. No secrets.
- `sessionView` ([GEN-25](https://linear.app/gencberke/issue/GEN-25), engine
  [GEN-116](https://linear.app/gencberke/issue/GEN-116)): the typed
  `SessionViewPreferences` value in `bytebite-code-contracts`. `reasoning` accepts
  `hidden`, `folded` or `open`. `toolCalls` and `commandOutput` accept `folded`
  or `open`. Each field defaults to `folded` when absent or invalid, including
  when the whole value is absent or is not an object. Unknown fields do not
  affect the display. Only the three typed display choices are written by the
  Transcript settings. They apply to the timeline without changing history
  or starting provider work.
  - The desktop reads the saved value through `readSettings` and reconciles
    `settingChanged` and `settingRemoved` against the snapshot sequence.
    Changes autosave when chosen. Keep the last committed preferences in use
    while saving. A refused edit keeps its draft and error while other settings
    save. Editing or reverting that value clears its error. Retry resubmits
    refused edits with new command ids. Serialize saves. After an uncertain
    response, Retry replays the same command id to resolve its receipt before
    sending newer edits. Accepted writes, including no-ops, reconcile through a
    sequence-fenced settings read. On the first snapshot of each subscription,
    the client checks whether its latest settings read covers that sequence.
    An older or failed read is refreshed while the stream is already listening.
    This also covers an edit saved between first paint and subscription (GEN-175). A refusal shows in the
    open Settings screen when it arrives. A startup read failure remains
    visible and retryable, separate from a missing key.
    When SQLite rejects a write and the engine enters its storage-error state,
    writing can succeed again after storage recovers and the engine reopens.
  - Source: the existing
    [timeline detail controls](../../apps/desktop/src/components/session-timeline/timeline-detail.ts),
    [GEN-25](https://linear.app/gencberke/issue/GEN-25) for visible retry, and
    T3 Code `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`
    (`apps/web/src/components/settings/SettingsPanels.tsx`,
    `apps/web/src/components/settings/useScopedSettings.ts`,
    `apps/web/src/hooks/useSettings.ts`, `packages/contracts/src/settings.ts`)
    for saving on selection and hydrating from defaults. T3 Code's single
    tool-call visibility control has different display modes. Its local
    client write errors go to the log, and its server setting failures show
    feedback. GEN-25 requires visible feedback and Retry for this local save.

- `providers.hiddenModels.<provider instance>`: the models an account does not
  show, `{ models, sources }`. It holds what is hidden, so a model that the
  provider adds later shows by itself. An absent or unreadable value hides
  nothing. See [hidden models](model-choice.md#hidden-models). No secrets.

- `notifications` ([GEN-41](https://linear.app/gencberke/issue/GEN-41)): the
  [notification](notifications.md) switches, `{ enabled, workCompletes,
  inputNeeded }`. Absent or a field that is not a boolean keeps its default
  (off, on, on). Turning `enabled` on is saved only after macOS allows
  notifications; the window reads the value, and a refused save shows the saved
  switches again with the reason. No secrets.

- `editor` ([GEN-24](https://linear.app/gencberke/issue/GEN-24)): the
  [editor links preference](editor-links.md), stored as the string `system`,
  `vscode` or `cursor`. The host defaults to System when this key is absent and
  reports an unrecognized saved editor when a file link is opened.
- `titleModel` ([GEN-26](https://linear.app/gencberke/issue/GEN-26)): the
  `TitleModelSelection` value records a global provider instance, model, and
  reasoning effort. Null effort resolves to the model's catalog default.
  When no preference is saved, Sessions shows No title model and new Sessions
  keep the fallback from the first message. Choosing that option clears the
  key. Both selecting and clearing use the same autosave and Retry path. A
  changed selection must match a current catalog with an available title
  model. Offer only checked accounts with explicit title generation support
  and no isolation refusal. Show an unavailable saved model as a disabled
  selection without effort controls. Saving, clearing, and receipt recovery use the ordinary
  settings transaction. An older saved selection remains visible if its
  provider or model becomes unavailable. An adapter's reason appears in the
  save refusal and beside an unavailable saved choice. The app uses the
  fallback title until the selection becomes usable again.
  [Session titles](projects-and-sessions.md#session-titles) defines the
  generation and rename behavior.

- `bytebite-code.modelMemory` ([GEN-190](https://linear.app/gencberke/issue/GEN-190)):
  engine-owned. Per provider instance, the last model chosen and, per model,
  its last effort. Only an explicit choice writes it: a draft model or effort
  choice, or an accepted next-message model of a saved Session. A model that
  arrives with a new target (a Project default or its last used model) does
  not. A new draft,
  a changed target and a provider switch start from the instance's remembered
  model, and a model chosen without an effort gets its remembered effort. A
  remembered model or effort the current catalog does not offer falls back to
  the catalog default; an unreadable value counts as empty.

- `general.defaultRuntimeMode` ([GEN-222](https://linear.app/gencberke/issue/GEN-222)):
  a global choice of `read-only`, `approval-required` (Ask), `auto` or
  `full-access`. With no choice the provider default applies. An unavailable
  choice falls back to Ask where offered. The provider preview shows this
  before selection. Old `auto-accept-edits` settings and retired execution
  modes in saved Sessions and queues resolve to Ask without opting into a
  native reviewer. Earlier per-provider objects count as absent. The engine
  refuses unknown values on write. The interaction mode always
  starts as the default (D-60). The value applies when a draft is created: at
  startup and when a provider is selected. Saving or clearing it also moves the
  open draft if the draft still sits in the previous default, as T3 Code's
  draft follows the setting until a mode is picked in the composer; a mode
  chosen in the draft stays. Saved Sessions keep their own modes. Settings →
  Sessions → New sessions shows one Default permissions choice (Each provider's
  default, Read only, Ask, Auto, Full access); Each provider's default
  clears the key. Under it one line names the mode each provider kind starts in
  for the current choice, from its catalog ("Codex: Ask · Claude: Ask"), and Full access adds a short caution (GEN-245). It autosaves like the other session settings. No secrets.

- `general.followUpBehavior`: what Enter does while a Turn works, `"queue"` or
  `"steer"`; Mod+Enter does the other for one message
  ([steer an active Turn](session-continuation.md#steer-an-active-turn)).
  It follows T3 Code's `followUpBehavior`. A missing or unrecognized value
  reads as `"queue"`. The window reads it; the engine does not apply it.
  Settings → Sessions autosaves it like the other session settings. No secrets.

- `general.autoResumeLimited` ([GEN-72](https://linear.app/gencberke/issue/GEN-72)):
  whether each new eligible limit failure is armed to resume once at its
  reported reset ([limit recovery](limit-recovery.md)). Only a saved `true`
  turns it on. The engine reads it as each limited Turn settles; turning it
  off keeps existing arms. Settings → Sessions autosaves it as "Resume after
  usage limits" like the other session settings. No secrets.

- `general.idleCompaction` ([GEN-73](https://linear.app/gencberke/issue/GEN-73)):
  when the app compacts an idle Session over 200,000 tokens
  ([compaction](idle-compaction.md)): `"beforeCacheExpires"` (While you're
  away), `"onReturn"` (When you return) or `"off"` (Never). A missing or
  unrecognized value reads as `"beforeCacheExpires"`, the default. The engine
  reads it at each Send and as a Turn completes. Settings → Sessions autosaves it as "Compact idle sessions"
  like the other session settings. No secrets.

- `general.keepRunning` ([GEN-76](https://linear.app/gencberke/issue/GEN-76)):
  whether work keeps running when the last window closes
  ([window close and Quit](window-close-and-quit.md)). Only a saved `false`
  turns it off; absent, not a boolean or unreadable keeps work running
  (proposed, built as the default). The host reads it at each close, so a
  change applies to the next close; the engine does not apply it. Settings →
  Sessions autosaves it like the other session settings, except that a refused
  or failed save shows the saved value again, because the switch must say what
  the next close does; Retry sends the refused choice again. No secrets.

- `general.keepAwake` ([GEN-44](https://linear.app/gencberke/issue/GEN-44)):
  Keep awake's mode, `"on"`, `"agent"` or `"off"`
  ([resource usage and Keep awake](resource-usage-and-keep-awake.md)). No value,
  any other value or an unreadable store means `"off"`, so a fresh install
  changes nothing about sleep. The status bar's cup saves it; the host reads it
  at startup and applies each saved change it sees on the engine's update
  stream; the engine does not apply it. A refused save leaves the saved mode in
  use and says so. No secrets.

- `general.sidebar` ([GEN-77](https://linear.app/gencberke/issue/GEN-77)): the
  sidebar's `{ view, activityGrouping: { attention, lastActivity } }`. The view
  is `"projects"` (default) or `"activity"`. Both grouping flags default to true.
  An optional `projectSort` maps a Project to `"activity"` or `"name"`; another computer's
  Project is keyed `computer/project`. A Project left out sorts by creation.
  Read a legacy `activityOrder` of `"attention"` or `"last-activity"` as that
  choice alone. Write the new shape only on a change ([Activity view](activity-view.md)).
  The window applies it. The view icon, ⌘1/⌘2 and Settings → General choose the
  view. The icon's menu changes grouping. Filter selections stay on the viewing device in `bytebite.activityFilters`. Each change shows at once
  and saves the whole value in the order chosen. A refused or
  failed save returns the sidebar to the last saved value and says so where the
  user is. No secrets.

## Integration and open choices

Group pages by task (D-85). General holds sidebar view, file links, editor
and diagnostics. Sessions holds behavior, permissions and titles. Transcript
controls the detail shown by default. Archive holds [automatic archive and deletion](session-archive.md), plus the paged list.

The page index lists only available sections. A section shortcut focuses its group
and brings it into view. Changing pages starts at the top. Keep save status
and retry outside the scrolling content. While an action error is visible,
hide the saved confirmation and keep progress, errors and retry available.
Escape dismisses an open period menu before closing Settings.
A failed settings read offers Retry
on Archive even though the automatic interval cannot be shown yet.

The engine uses the generic key/value seam. Each setting's owning journey must
define its key, value validation, default, behavior, applicable secrets boundary
and UI before it is connected. A typed whole-settings contract was considered
as an alternative to this seam.

The global title model is defined with its consumer in
[GEN-26](https://linear.app/gencberke/issue/GEN-26). Automatic restart continuation
is M1 under [D-39](../decisions.md#d-39-m1-mock-coverage-and-owner-refinements).
The Sessions page autosaves the boolean `general.autoContinue` with the same
committed-value and Retry behavior as Transcript. An absent or invalid value
defaults to false. The engine applies it to
[eligible interrupted Turns](session-continuation.md) after recovery and keeps
held queues waiting for explicit Resume. The switch explains that turning it
on also starts a ten-second countdown for eligible interruptions already
waiting. The usage limit switch applies to new limits and explains that
existing retries remain scheduled until cancelled in the Session.
Window-close behavior uses
`general.keepRunning` (M2).

Real-store checks cover v4 migration and migration rollback, saved and cleared
values across restart, receipts, write rollback and the Session view value
with missing or older fields. Native interaction and owner
acceptance remain separate evidence.


The provider registry owns the reserved `bytebite-code.providerProfiles` and
`bytebite-code.removedProviders` rows.
Public settings reads omit it. Save and Clear reject that key. The typed
[provider registry](provider-registry.md) commands atomically change its
profile metadata and command receipt. Credentials and CLI settings stay in
the provider's native configuration.


Providers stores the update-check switch as the boolean
`providers.checkForUpdates`. A missing key enables checks. This setting
controls automatic discovery. A one-time refresh remains available and
does not initiate installation. See
[provider updates](provider-checks.md#provider-updates).

## Acceptance

Save a preference and reopen it after restart. Exercise a failed write and check the committed value, failure feedback and Retry.
