# J02 — Projects and Sessions research

Status: provisional research, not an approved design or implemented move. **Read** = source inspection; **observed** = executed observation; **inferred** = conclusion or proposal. No reference app was run. On 2026-11-14 T3 HEAD matched `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, Orca HEAD matched `668089d638c0b72ddf43384696438f61b3b72193`.

## Rows and scope

**Read:** [inventory](t3code-inventory.md) O2, O24, R3 Project view and X13, and [M1 plan](../archive/mock-first-m1-run.md): managed projectless launch, Projects and Sessions, title generation/fallback, organize/delete/remove, and adoption into a new or existing Project. Tags are cut; Activity view is outside this journey. Existing-Project adoption merges into the root after preview and explicit conflict choices, preserving Session identity and continuation.

## Breadth — behavior and presentation

**Read:** [Projects and Sessions spec](../specs/projects-and-sessions.md) records current same-root behavior: pinned Sessions first, then pinned/unpinned Project groups in manual order, then Recents; Sessions in each group are newest first. Rename, pin, mark unread, delete and Project remove have distinct effects. Selecting clears unread; a background settlement or Request marks unread. Deletion refuses active work; removal leaves Sessions and files. A missing folder leaves history readable but refuses work. D-39 in the plan adds a managed per-Session workspace without a folder picker and a real workspace transition, so the old same-root promotion alone does not satisfy adoption.

**Inferred mock walk:** start projectless → first message creates a Session and generated-title pending/fallback → rename/pin and observe sidebar → choose move to new or existing Project → preview source and destination with conflicts → select explicit resolutions → confirm → show same Session under destination with same history and workspace → continue. Include missing folder and busy deletion as reachable unavailable states. Selection, title and unread status must stay consistent across header/sidebar.

**Read:** [Orca screens](orca-screens.md) identifies `sidebar/` project headers and `activity/activity-thread-row.tsx` as hover actions, selection wash and unread marker references; Orca's worktree and branch details are not requirements. [Surface designs](../design/surfaces.md) govern ByteBite Code layout. **Inferred:** move preview and conflict resolution are pending designs; do not imply an approved fixture.

## Managed projectless launch and delete

**Read, T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`:**
`apps/server/src/os-jank.ts` resolves the default data directory to `~/.t3`;
`apps/server/src/project/ManagedProjectFolders.ts` gives projectless work a
`scratch` root outside Git. A first launch atomically claims a plain directory
named from the UTC date, a shortened and sanitized message prefix and an ID
suffix. Conflicts advance to the full ID and then a randomized suffix.
`apps/server/src/orchestration-v2/ThreadLaunchService.ts` saves that directory
with the Session and looks up launch receipts before allocating on retry.

**Read, delete:** the effects in
`apps/server/src/orchestration-v2/ThreadDeletion.ts` include cleaning up
application resources. They do not remove the Scratch folder.
`apps/web/src/hooks/useThreadActions.ts` excludes Scratch from the linked-worktree
delete prompt, and `apps/server/src/storageCleanup.ts` limits automatic
worktree cleanup to eligible linked worktrees. The
[Projects and Sessions spec](../specs/projects-and-sessions.md#managed-workspaces)
applies the same file retention and uses ByteBite Code's app-local data directory.
No reference process was run.

## Depth — failure and provider constraints

### Cross-root continuation and move boundary

**Read, current ByteBite Code:** `crates/bytebite-code-engine/src/lib.rs` canonicalizes the Session workspace, refuses a missing/non-directory or busy workspace before creating work, and checks a Project Session still matches its Project root. `crates/bytebite-code-codex/src/lib.rs` resumes the stored native ID with the requested cwd/model/policy and checks the returned ID, cwd and effective policy before `turn/start`; a missing conversation is an error and no replacement is created. The [continuation spec](../specs/session-continuation.md) promises same-root continuation, not changing a stored workspace. [Codex continuation findings](codex-continuation-findings.md) observed 0.167.0 resume with the original cwd and separately observed that a missing cwd can be echoed as if accepted; no follow-up was run in a different root. Resume can start MCP servers, so it is not a passive filesystem check.

**Read, T3:** `apps/server/src/project/ScratchThreadPromotion.ts` makes the scratch folder itself a Project in place, refuses unfinished work, then adopts Sessions sharing that folder; its retry can finish partial membership updates. It does not merge files into a different Project root. `ProviderSessionTransitionPolicy.ts` selects restart/resume when the workspace changes, and `Adapters/CodexAdapterV2.ts` sends `thread/resume` with runtime parameters; `Adapters/ClaudeAdapterV2.ts` checks the stored transcript and maintains native session identity for resume. These code paths are not evidence that either provider can continue this specific conversation in a different root with its history and policy intact. The T3 target lifecycle permits reconstructing a replacement conversation in some cases; ByteBite Code's owner expressly forbids that silent substitution.

**Inferred integration gate, both providers:** cross-root continuation is **unknown** for Codex 0.167.0 and Claude, not supported or unsupported. Before any file mutation, establish by versioned provider evidence and an appropriate check for this Session that the original conversation can continue at the intended destination under the selected policy. A successful RPC echo alone is insufficient; prove identity, retained history, effective cwd/policy and a follow-up in an isolated, explicitly authorized integration test. Because actual resume may start hooks/MCP, define and verify a safe preflight mechanism; if it cannot be established for the actual Session, leave the move unavailable with a reason rather than copying first or starting a new conversation. No new provider operation was run during this research.

**Inferred draft move protocol:** validate canonical source/destination and idle state; take a preview of relative paths and conflicts; obtain the user's explicit conflict choices; revalidate the preview and continuation gate immediately before writes. Journal the intended operations, original destination state and completed steps before changing files or durable membership. On success, publish the new workspace/Project membership with the same Session/provider identity, and explicitly resolve old absolute file links and checkpoint references according to the move spec. On interruption or write failure, report the known partial result and provide a safe recovery path using the journal; never silently overwrite an unrelated changed destination or call the move atomic without evidence. Reject or refresh stale previews when files change, and serialize move against sends, delete, and other moves. Exact conflict options, backup/rollback behavior, symlinks and cross-volume behavior remain spec choices; prefer reversible staging and explicit recovery over an unjournaled recursive move.

### Title generation and races

**Read:** ByteBite Code currently creates a new Session title from the first 64 characters of the submitted text in `crates/bytebite-code-engine/src/lib.rs`; the agreed plan adds a separate global one-shot provider/model operation with a shortened-first-message fallback. In T3 `Orchestrator.ts`, an initial title request has a request ID. Manual rename clears the pending marker, and `thread.title.regeneration.complete` applies a result only if its ID still matches the marker. `ThreadTitleRegenerationService.ts` independently generates from the initial message and does not require the Turn to finish; failures complete without replacing the existing title. `ThreadTitleRegenerationService.test.ts` checks manual rename and superseded requests; this is source/test evidence, not a run.

**Inferred:** commit the fallback at Session creation, capture the title-generation request ID and title version, and compare them atomically when the result arrives. A manual rename, deleted Session or newer title request wins over a late result. Generation failure or unavailable configured global model keeps the fallback and must not delay the first Turn, alter its provider conversation or silently select another provider. Define the fallback for an attachment-only first message and the title result's timeout/length/empty-text handling in the draft spec; neither is established by this reference.

**Inferred implementation checks:** race a generated result against rename, delete and a later generation; test unavailable title model and attachment-only input. For moving, force destination conflicts and changes after preview, unavailable cross-root continuation, active work, write failure and process loss between file and membership steps. Assert the original Session identity/history/provider survives, conflicts are never silently overwritten, recovery is truthful, and a subsequent actual continuation uses the same provider conversation. Scripted peers exercise state races; only the separately authorized provider gate can establish native cross-root continuation.

**Read:** [plan](../archive/mock-first-m1-run.md#projectless-session-adoption) requires checking provider continuation at the new root before mutating files; missing support cannot silently become a new conversation. Existing-project conflicts must not be silently overwritten. Partial file moves, store membership and stored checkpoint/file references require recovery design. **Inferred:** preview must identify conflicting paths and require a decision per conflict, and a failed move must reveal whether anything changed and what recovery remains; do not promise atomicity before proven.

**Read:** [spec](../specs/projects-and-sessions.md) says ordinary organization is durable and leaves files/provider alone; that guarantee does not describe the new cross-root move. **Read, Codex:** [continuation findings](codex-continuation-findings.md) cover existing resume but do not establish cross-root continuation. **Read, Claude:** cross-root continuation is unverified. **Inferred:** disable destructive confirmation with an explanation until the selected provider's continuation is established.

## ByteBite Code today

**Read:** `apps/desktop/src/components/session-list/`, `screens/session-sidebar.tsx` and `components/new-session/` support existing UI; the cited spec covers accepted same-root operations, and plan coverage identifies new managed workspaces, actual move, conflict/failure and title states as gaps. Acceptance of the old behavior is not evidence for today's assembled build.

## Proposed read model and actions

**Inferred:** ordered Projects with roots/pins, Sessions with stable identity, membership, workspace, pin/unread/work status and title origin/version; launch target and provider selection; move preview with source/destination, per-path conflict and availability, outcome and recovery. Actions: launch, select, rename, pin/unpin, reorder Project, mark read/unread, delete/remove with confirmation, preview and resolve move, confirm/cancel. Title generation is a separate one-shot operation; compare title version before applying its result.

## Open choices

- **Read:** D-39 favors a single global provider-instance/model for title generation, fallback to shortened first message, and no late overwrite of manual rename. **Inferred recommendation:** expose pending/fallback without blocking first work; per-provider title selection is only a contingency if a concrete constraint appears.
- **Inferred recommendation:** preview and explicitly resolve each conflict; defer exact option labels and partial-failure recovery to the draft move specification. Cross-root continuation remains an integration gate.
