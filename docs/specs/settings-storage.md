# Settings storage

Status: draft; the E1 mechanism is implemented provisionally; the `appearance`
and `sidePanels` keys below are connected end to end. The [mock-first plan](../archive/mock-first-m1-run.md)
authorizes the storage foundation; individual settings and their meaning remain
to be specified by the relevant journeys. This is not owner acceptance of the
UI-facing contract.

D-42 update, 2026-11-14: the [recovery plan](../archive/architecture-recovery-2026-11-15.md)
owns current sequencing. Links to the former mock-first assignment below retain
historical scope/evidence only, not current execution or acceptance authority.

## Purpose and boundary

The engine owns a durable collection of settings in the same SQLite store as
history. A setting has a non-blank string key and a JSON value. An absent key is
distinct from a stored JSON null. No keys, defaults, validation of individual
values, or provider side effects are defined here. Settings definitions must not
put provider credentials or private CLI configuration in this store, consistent
with [durable history](durable-history.md); the generic E1 seam cannot identify
or enforce that restriction on arbitrary values.

## Read, write and recovery

- Reading returns all saved settings in key order with the engine sequence at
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
  Frosted, System motion), so a value from another version never blocks startup. The UI saves it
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

## Integration and open choices

The generic key/value seam is provisional. Each setting's owning journey must
define its key, value validation, default, behavior, applicable secrets boundary
and UI before it is connected. A typed whole-settings contract is an alternative;
the seam can be replaced or constrained during integration without changing the
stored values. No settings screen or automatic provider-check behavior is claimed
by this foundation.

Real-store checks cover v4 migration and migration rollback, saved and cleared
values across restart, receipts and write rollback. Native interaction and owner
acceptance remain separate evidence.
