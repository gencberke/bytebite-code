# J10 — Settings and shell research

Status: breadth research ready; depth preliminary. Proposals are not approved
behavior. **Read** means source inspection, **observed** means executed behavior,
**inferred** means a conclusion or proposal. No reference app was run.
Sources on 2026-11-14: ByteBite Code `0b2c1e7`, T3 Code
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, Orca
`668089d638c0b72ddf43384696438f61b3b72193` (both matched their pins).

## Rows and scope

**Read:** [inventory](t3code-inventory.md) CL2, X15, X20 detail, X13 and P2/P4,
and [plan](../archive/mock-first-m1-run.md): detail preferences, global title-model
and editor preferences, local error-log access, save/error states, keyboard/focus
and narrow shell. M1 status bar contains settings access and working-Session
count. Resource reporting, keep-awake, Activity and notifications are M2;
window-close policy is M2 and appearance is M3. External telemetry is cut. J01
owns provider checks.

## Breadth — behavior and presentation

**Read:** [surface designs](../design/surfaces.md) describes full-page Settings,
a breadcrumb/header close and Escape; reasoning detail Hidden/Folded/Open and
tools/output Folded/Open. Broader fixtures contain future Appearance and
Notifications sections: their anatomy does not bring future contents into M1.
Light/dark checks are development/harness controls. [Orca screens](orca-screens.md)
identifies `app-shell/AppWorkspaceShell.tsx`, `settings/` and
`status-bar/StatusBarSurface.tsx` as presentation references. Current ByteBite Code
surfaces and tokens take precedence.

**Inferred mock walk:** open Settings from status bar or shortcut; change Session
detail and see the same timeline reflect it; choose a global title provider/model
and editor; leave/reopen to see saved values; open local log action; close via
header or Escape with focus returned. Reach saving and save failure, preserve the
last confirmed value and offer retry. Provider status and active-work count derive
from the same world, including while Settings is open. Narrow navigation, controls
and close remain reachable; responsive gaps are pending design.

## Depth — failure, recovery and provider constraints

### Persistence and concurrent edits

**Read, T3 implementation at pinned `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`:** `apps/server/src/serverSettings.ts` reads settings from the host state directory, serializes changes under a write semaphore, reloads the current file before applying a patch, validates/normalizes, writes a temporary file then renames it, and publishes the new cached value only after the write. A malformed file is reported and updates refuse to overwrite it. `packages/shared/src/atomicWrite.ts` uses a same-directory temporary path and bounded rename retries on Windows; its rename alone is not evidence of power-loss durability. `serverSettings.test.ts` includes concurrent-edit and malformed-file cases. These are reads of code/tests, not execution or a requirement to copy T3's storage layout.

**Read:** Orca `src/renderer/src/store/slices/settings/create-settings-slice.ts` awaits host writes and uses a publication fence for owner hydration; `settings-owner-hydration-write-fence.test.ts` covers an older hydration racing a newer write. Its ordinary update path catches and logs failures, while a separate variant propagates them. **Inferred:** ByteBite Code's save contract should expose load, saved, saving and failed/uncertain states; keep the last confirmed value and the unsaved edit separately, so a failed save remains visible and retryable. Serialize or version overlapping patches so out-of-order replies, stale initial loads, navigation or renderer reload cannot revert a newer confirmed value. If a write's outcome is uncertain, reconcile before replaying; never present an optimistic value as persisted.

**Read, ByteBite Code at `0c71d6e` plus the concurrent source worktree:** `crates/bytebite-code-engine/src/history_store.rs` owns a SQLite history store and command receipts; its schema has no settings table in the inspected tree. `apps/desktop/src/components/settings/settings-demo.tsx` holds fixture values in React state, not durable settings. `apps/desktop/src/components/session-timeline/timeline-detail.ts` defines reasoning `hidden`/`folded`/`open`, tool calls and command output `folded`/`open`, with folded defaults. Its per-row toggle overrides the setting until that setting changes. **Inferred:** these UI defaults do not themselves establish an approved persistence schema or connected behavior. The engine foundation and eventual settings spec must choose storage/migration without silently replacing an unreadable or newer-version store; keep real settings isolated from the mock world.

### Consumers and unavailable values

**Read:** `apps/server/src/serverSettings.ts` contains T3's fallback to a different text-generation provider when its configured selection is unavailable. `apps/web/src/editorPreferences.ts` stores a last editor locally and automatically selects another available editor if the stored one is missing. These are implemented reference policies, not ByteBite Code decisions. **Read:** the [M1 plan](../archive/mock-first-m1-run.md#one-global-title-model) instead requires the selected global provider-instance/model for one-shot titles, shortened-message fallback when unavailable, and no automatic provider substitution. **Inferred recommendation:** persist the user's selected editor and title model even while unavailable; show the reason and preserve the selection. A missing editor should yield a useful error rather than silently opening a different program. Provider removal, catalog refresh and later restoration must not erase a saved selection or let an older availability response replace a newer one.

**Inferred:** apply a committed detail preference to the same shared timeline in mock and real mode, including an already-open Session; changing a display preference must not alter stored Items or provider work. Keep an individual row's temporary open/closed choice in interaction state and specify how a changed global preference resets it, consistent with the current `useFold` behavior. A settings write and the resulting provider recheck are separate outcomes: a successful save can coexist with checking, signed-out or unavailable status; a failed check must not roll back a valid saved selection. The J01 provider investigation owns exact readiness and capability behavior.

### Local logs and shell behavior

**Read:** T3 `apps/web/src/components/settings/DiagnosticsSettings.tsx` opens the host-provided logs directory and reports a launch failure. ByteBite Code `crates/bytebite-code-codex/src/runtime.rs` has optional protocol tracing, and `apps/desktop/src-tauri/src/main.rs` exposes its trace path only in acceptance configuration; this is not an implemented product error log. Inventory X15 keeps local error logs and cuts external telemetry. **Inferred recommendation:** provide one bounded, local error-log destination with an explicit open/reveal action and observable unavailable/open failure. Define content, redaction, retention and platform location in the draft spec; do not treat an acceptance trace as an automatically safe product log or imply logs were opened merely because a spawn was admitted.

**Read:** the [M1 plan](../archive/mock-first-m1-run.md#m1-journey-coverage) leaves window-close policy to M2. The current settings and status-bar fixtures include future features, so their presence does not bring them into M1. **Inferred implementation checks:** change all three detail settings, navigate away/back and restart the real app; force a save failure and delayed/overlapping saves; corrupt or present a newer settings version and verify existing data is preserved. Test unavailable/restored editor and title model, provider check failure after a successful save, log open failure, focus return from Settings and narrow-window keyboard access while a Turn continues. Native storage and launcher evidence is separate from mock and fixture behavior.

**Read:** [D-39 title model](../archive/mock-first-m1-run.md#one-global-title-model)
requires a separate one-shot title operation, shortened-message fallback if
unavailable, and protection against overwriting a newer manual rename. Checks run
automatically on startup/relevant settings changes, with explanation and retry.
**Inferred:** separate committed settings from in-flight edits, preserve failed
input, and restore committed values on a real restart. Log failures need an
observable reason. Draft spec and persistence/native evidence remain required.

**Read:** inventory P2/P4 establishes intended instance configuration and passive
checks; [Codex spec](../specs/codex.md) defines current passive checking. Claude
catalog/readiness/settings remain unverified here. **Inferred:** real title options
must come from actual available instances/models; unavailable selection uses the
agreed fallback, never a silent provider switch. No equivalence between provider
settings is assumed.

## ByteBite Code today

**Read:** `apps/desktop/src/components/settings/` and `components/status-bar/`
provide composites/fixtures. [Plan coverage](../archive/mock-first-m1-run.md#journey-board)
records shell only at the source checkpoint; fixture contents do not establish
saved behavior. E1 storage is separate unintegrated work, not J10 completion.

## Proposed read model and actions

**Inferred:** committed settings, editable values, saving/error, available
instances/models/readiness, editor choices, log availability, panel/focus and
working count. Actions update/retry, navigate/close, open log and retry provider
check. Readiness-affecting edits trigger checking; timeline and title operation
consume the same saved settings. Ephemeral focus/panel and form drafts remain
interaction state distinct from authoritative saved values.

## Open choices

- **Inferred recommendation:** automatic save with explicit pending/error and
  recoverable draft; alternative explicit Save needs owner review. Meaning of
  settings keys and failure copy remains draft/provisional.
- **Read:** D-39 prefers one global title model. **Inferred recommendation:**
  present instance/model together; preserve unavailable selection with fallback.
  Exact catalog error presentation remains provisional.
