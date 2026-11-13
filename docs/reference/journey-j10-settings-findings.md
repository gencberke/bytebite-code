# J10 — Settings and shell research

Status: breadth research ready; depth preliminary. Proposals are not approved
behavior. **Read** means source inspection, **observed** means executed behavior,
**inferred** means a conclusion or proposal. No reference app was run.
Sources on 2026-11-14: Sphyrna `0b2c1e7`, T3 Code
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, Orca
`668089d638c0b72ddf43384696438f61b3b72193` (both matched their pins).

## Rows and scope

**Read:** [inventory](t3code-inventory.md) CL2, X15, X20 detail, X13 and P2/P4,
and [plan](../plans/mock-first-app.md): detail preferences, global title-model
and editor preferences, local error-log access, save/error states, keyboard/focus
and narrow shell. M1 status bar contains settings access and working-Session
count. Resource reporting, keep-awake, Activity and notifications are M2;
appearance is M3. External telemetry is cut. J01 owns provider checks.

## Breadth — behavior and presentation

**Read:** [surface designs](../design/surfaces.md) describes full-page Settings,
a breadcrumb/header close and Escape; reasoning detail Hidden/Folded/Open and
tools/output Folded/Open. Broader fixtures contain future Appearance and
Notifications sections: their anatomy does not bring future contents into M1.
Light/dark checks are development/harness controls. [Orca screens](orca-screens.md)
identifies `app-shell/AppWorkspaceShell.tsx`, `settings/` and
`status-bar/StatusBarSurface.tsx` as presentation references. Current Sphyrna
surfaces and tokens take precedence.

**Inferred mock walk:** open Settings from status bar or shortcut; change Session
detail and see the same timeline reflect it; choose a global title provider/model
and editor; leave/reopen to see saved values; open local log action; close via
header or Escape with focus returned. Reach saving and save failure, preserve the
last confirmed value and offer retry. Provider status and active-work count derive
from the same world, including while Settings is open. Narrow navigation, controls
and close remain reachable; responsive gaps are pending design.

## Depth — failure, recovery and provider constraints

**Read:** [D-39 title model](../plans/mock-first-app.md#one-global-title-model)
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

## Sphyrna today

**Read:** `apps/desktop/src/components/settings/` and `components/status-bar/`
provide composites/fixtures. [Plan coverage](../plans/mock-first-app.md#journey-board)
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
