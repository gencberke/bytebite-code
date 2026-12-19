# Finding a saved conversation

Read on December 19, 2026 for [O19](t3code-inventory.md) in
[GEN-49](https://linear.app/gencberke/issue/GEN-49). O23 imports external
history separately. These are source observations, not runtime evidence.

## T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`

Paths are relative to the [pinned checkout](README.md).

| Read | Finding |
| --- | --- |
| `apps/web/src/components/CommandPalette.tsx`, `CommandPalette.logic.ts` and `CommandPaletteThreadItems.tsx` | The empty palette excludes the open conversation and takes the 12 most recently used. Typing produces up to 20 conversation rows and 10 message rows. A title hit takes precedence over a second row for the same conversation. |
| `packages/contracts/src/threadSearch.ts`, `packages/shared/src/paletteSearch.ts` and `packages/client-runtime/src/state/threadSearch.ts` | Message lookup waits for a word of at least three characters or two with CJK text. Shorter words narrow the result. A query selection can promote a past choice within its match group. Opening frequency and recency help break ties. The upstream palette also supports fields beyond ByteBite Code's title and message scope. |
| `apps/server/src/orchestration-v2/ThreadSearch.ts`, `messageSearchIndex.ts` and `ThreadSearch.test.ts` | The index follows completed message edits and deletions. The reader considers up to 10,000 recent index candidates and grades up to 2,000 hits. Without usable trigrams it scans a bounded recent range of 20,000 rows, with weaker Unicode matching. A global result count cannot stand in for the number of occurrences. |
| `apps/web/src/components/chat/threadFindStore.ts`, `ThreadFindBar.tsx` and `useThreadFind.ts` | A message choice carries its identity into Find. The text comes from the displayed phrase or longest searchable word in the snippet. Find follows the active conversation through overlays and closes on a conversation switch. |
| `packages/contracts/src/orchestrationV2.ts`, `packages/shared/src/threadFindText.ts`, `threadSearch.ts` and `keybindings.ts` | Find compares rendered text segments. Each non-overlapping occurrence counts. A result identifies the entry and occurrence. The shortcut is Mod+F outside focused terminal and preview controls. |
| `apps/server/src/orchestration-v2/ThreadFind.ts` and `ThreadFind.test.ts` | Find visits the full ordered history of one conversation. Counts and selection belong to one snapshot. Navigation returns counts around the selected entry for at most 17 matching entries, even for thousands of hits. A later read sees streamed changes. |

## ByteBite Code at `e87d33a4`

Read in `apps/desktop/src`. The [existing palette](../design/engine-needs.md#session-search)
uses the centered dialog from the [Orca study](orca-screens.md). Under
`components/session-search/`, the panel disables client filtering, the view
accepts title and snippet ranges, and the samples supply fixture results.
`screens/session-sidebar.tsx` supplies no open action. A failed read needs
a distinct presentation from the current empty result. The [surface
rules](../design/surfaces.md) leave Find's appearance open.

Read in `crates/bytebite-code-engine/src/history_read.rs` and the
[paging contract](../specs/paged-history-contract.md). History already
supports windows around a Turn, Item or byte offset. A result can point
to content outside the current page.

**Proposed connection.** Return a bounded list of rows with stable Session,
Turn and Item identities. Resolve the selected occurrence against the current
text revision before revealing it. Keep display ranges separate from storage
offsets. Local history supplies the text for Codex, Claude Code, Antigravity
and OpenCode. No provider capability or live call is needed to search it.
