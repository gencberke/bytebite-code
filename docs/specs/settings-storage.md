# Settings storage

Status: draft. The settings mechanism and the `sessionView` data contract are
implemented. `appearance` and `sidePanels` are connected end to end. The desktop settings
source connects `sessionView`, `general.autoContinue`, `titleModel` and `editor` to the same
store. The [mock-first plan](../archive/mock-first-m1-run.md)
authorizes the storage foundation; individual settings and their meaning remain
to be specified by the relevant journeys. This is not owner acceptance of the
UI-facing contract.

D-42 update, 2026-11-14: the [recovery plan](../archive/architecture-recovery-2026-11-15.md)
owns current sequencing. Links to the former mock-first assignment below retain
historical scope/evidence only, not current execution or acceptance authority.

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
  `AppearancePreferences` value in `sphyrna-contracts` (mode, color theme, sidebar,
  conversation and composer transparency, amount, window material, motion). A missing key
  or a field that does not decode uses its default (System, Neutral, all three off, Medium,
  Frosted, Full motion), so a value from another version never blocks startup. The UI saves it
  with `saveSetting` and applies mode, theme and motion to the page; the host reads it at
  startup and on every change to set the window's light/dark and the native material.
  A late result from an older save cannot replace a newer pending draft or its feedback.
  No secrets.
- `sidePanels`: each Session's side panel by Session id, `{ open, tool? }` (tool
  `changes` today), so a restart reopens every Session on the panel it left, as T3 Code
  keeps its right panel per thread. View state: an entry that does not decode is
  dropped, a tool the app no longer offers opens the tool list, a save leaves out
  Sessions that no longer exist, and a failed save changes nothing on screen. No
  secrets.
- `sessionView` ([GEN-25](https://linear.app/gencberke/issue/GEN-25), engine
  [GEN-116](https://linear.app/gencberke/issue/GEN-116)): the typed
  `SessionViewPreferences` value in `sphyrna-contracts`. `reasoning` accepts
  `hidden`, `folded` or `open`. `toolCalls` and `commandOutput` accept `folded`
  or `open`. Each field defaults to `folded` when absent or invalid, including
  when the whole value is absent or is not an object. Unknown fields do not
  affect the display. Only the three typed display choices are written by the
  Session view settings. They apply to the timeline without changing history
  or starting provider work.
  - The desktop reads the saved value through `readSettings` and reconciles
    `settingChanged` and `settingRemoved` against the snapshot sequence.
    Changes autosave when chosen. Keep the last committed preferences in use
    while saving. A refused edit keeps its draft and error while other settings
    save. Editing or reverting that value clears its error. Retry resubmits
    refused edits with new command ids. Serialize saves. After an uncertain
    response, Retry replays the same command id to resolve its receipt before
    sending newer edits. Accepted writes, including no-ops, reconcile through a
    sequence-fenced settings read. A startup read failure remains visible and
    retryable, separate from a missing key.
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

- `editor` ([GEN-24](https://linear.app/gencberke/issue/GEN-24)): the
  [editor links preference](editor-links.md), stored as the string `system`,
  `vscode` or `cursor`. The host defaults to System when this key is absent and
  reports an unrecognized saved editor when a file link is opened.
- `titleModel` ([GEN-26](https://linear.app/gencberke/issue/GEN-26)): the
  `TitleModelSelection` value records a global provider instance, model, and
  reasoning effort. Null effort resolves to the model's catalog default.
  When no preference is saved, General shows No title model and new Sessions
  keep the fallback from the first message. Choosing that option clears the
  key. Both selecting and clearing use the same autosave and Retry path. A
  changed selection must match a current catalog with an available title
  model. Saving, clearing, and receipt recovery use the ordinary
  settings transaction. An older saved selection remains visible if its
  provider or model becomes unavailable. An adapter's reason appears in the
  save refusal and beside an unavailable saved choice. The app uses the
  fallback title until the selection becomes usable again.
  [Session titles](projects-and-sessions.md#session-titles) defines the
  generation and rename behavior.

## Integration and open choices

The generic key/value seam is provisional. Each setting's owning journey must
define its key, value validation, default, behavior, applicable secrets boundary
and UI before it is connected. A typed whole-settings contract is an alternative;
the seam can be replaced or constrained during integration without changing the
stored values.

The global title model is defined with its consumer in
[GEN-26](https://linear.app/gencberke/issue/GEN-26). Automatic restart continuation
is M1 under [D-39](../decisions.md#d-39-m1-mock-coverage-and-owner-refinements).
The General page autosaves the boolean `general.autoContinue` with the same
committed-value and Retry behavior as Session view. An absent or invalid value
defaults to false. The engine applies it to
[eligible interrupted Turns](session-continuation.md) after recovery and keeps
held queues waiting for explicit Resume. Window-close behavior and
Activity view belong to M2.

Real-store checks cover v4 migration and migration rollback, saved and cleared
values across restart, receipts, write rollback and the Session view value
with missing or older fields. Native interaction and owner
acceptance remain separate evidence.


The provider registry owns the reserved `sphyrna.providerProfiles` row.
Public settings reads omit it. Save and Clear reject that key. The typed
[provider registry](provider-registry.md) commands atomically change its
profile metadata and command receipt. Credentials and CLI settings stay in
the provider's native configuration.


Providers stores the update-check switch as the boolean
`providers.checkForUpdates`. A missing key enables checks. This setting
controls version discovery and does not initiate installation. See
[provider updates](provider-checks.md#provider-updates).
