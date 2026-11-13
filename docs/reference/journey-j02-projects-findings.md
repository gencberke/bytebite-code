# J02 — Projects and Sessions research

Status: provisional research, not an approved design or implemented move. **Read** = source inspection; **observed** = executed observation; **inferred** = conclusion or proposal. No reference app was run. On 2026-11-14 T3 HEAD matched `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, Orca HEAD matched `668089d638c0b72ddf43384696438f61b3b72193`.

## Rows and scope

**Read:** [inventory](t3code-inventory.md) O2, O24, R3 Project view and X13, and [M1 plan](../plans/mock-first-app.md): managed projectless launch, Projects and Sessions, title generation/fallback, organize/delete/remove, and adoption into a new or existing Project. Tags are cut; Activity view is outside this journey. Existing-Project adoption merges into the root after preview and explicit conflict choices, preserving Session identity and continuation.

## Breadth — behavior and presentation

**Read:** [Projects and Sessions spec](../specs/projects-and-sessions.md) records current same-root behavior: pinned Sessions first, then pinned/unpinned Project groups in manual order, then Recents; Sessions in each group are newest first. Rename, pin, mark unread, delete and Project remove have distinct effects. Selecting clears unread; a background settlement or Request marks unread. Deletion refuses active work; removal leaves Sessions and files. A missing folder leaves history readable but refuses work. D-39 in the plan adds a managed per-Session workspace without a folder picker and a real workspace transition, so the old same-root promotion alone does not satisfy adoption.

**Inferred mock walk:** start projectless → first message creates a Session and generated-title pending/fallback → rename/pin and observe sidebar → choose move to new or existing Project → preview source and destination with conflicts → select explicit resolutions → confirm → show same Session under destination with same history and workspace → continue. Include missing folder and busy deletion as reachable unavailable states. Selection, title and unread status must stay consistent across header/sidebar.

**Read:** [Orca screens](orca-screens.md) identifies `sidebar/` project headers and `activity/activity-thread-row.tsx` as hover actions, selection wash and unread marker references; Orca's worktree and branch details are not requirements. [Surface designs](../design/surfaces.md) govern Sphyrna layout. **Inferred:** move preview and conflict resolution are pending designs; do not imply an approved fixture.

## Depth — failure and provider constraints

**Read:** [plan](../plans/mock-first-app.md#projectless-session-adoption) requires checking provider continuation at the new root before mutating files; missing support cannot silently become a new conversation. Existing-project conflicts must not be silently overwritten. Partial file moves, store membership and stored checkpoint/file references require recovery design. **Inferred:** preview must identify conflicting paths and require a decision per conflict, and a failed move must reveal whether anything changed and what recovery remains; do not promise atomicity before proven.

**Read:** [spec](../specs/projects-and-sessions.md) says ordinary organization is durable and leaves files/provider alone; that guarantee does not describe the new cross-root move. **Read, Codex:** [continuation findings](codex-continuation-findings.md) cover existing resume but do not establish cross-root continuation. **Read, Claude:** cross-root continuation is unverified. **Inferred:** disable destructive confirmation with an explanation until the selected provider's continuation is established.

## Sphyrna today

**Read:** `apps/desktop/src/components/session-list/`, `screens/session-sidebar.tsx` and `components/new-session/` support existing UI; the cited spec covers accepted same-root operations, and plan coverage identifies new managed workspaces, actual move, conflict/failure and title states as gaps. Acceptance of the old behavior is not evidence for today's assembled build.

## Proposed read model and actions

**Inferred:** ordered Projects with roots/pins, Sessions with stable identity, membership, workspace, pin/unread/work status and title origin/version; launch target and provider selection; move preview with source/destination, per-path conflict and availability, outcome and recovery. Actions: launch, select, rename, pin/unpin, reorder Project, mark read/unread, delete/remove with confirmation, preview and resolve move, confirm/cancel. Title generation is a separate one-shot operation; compare title version before applying its result.

## Open choices

- **Read:** D-39 favors a single global provider-instance/model for title generation, fallback to shortened first message, and no late overwrite of manual rename. **Inferred recommendation:** expose pending/fallback without blocking first work; per-provider title selection is only a contingency if a concrete constraint appears.
- **Inferred recommendation:** preview and explicitly resolve each conflict; defer exact option labels and partial-failure recovery to the draft move specification. Cross-root continuation remains an integration gate.
