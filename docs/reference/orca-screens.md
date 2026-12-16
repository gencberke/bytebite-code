# Orca screen reference

This is external observation, not ByteBite Code's product specification. Current ByteBite Code surface choices and fixture entry points live in [surfaces](../design/surfaces.md), and general rules in the [style guide](../design/STYLEGUIDE.md). The full original mapping and owner answers are preserved in [the archive](../archive/ui-design-answers-2026-11-13.md). Take Orca's look, not its worktree/terminal/tab structure (D-5).

The code observations used `../orca` at `668089d638c0b72ddf43384696438f61b3b72193`; paths below are relative to `src/renderer/src/components/`, and `NC/` means `native-chat/`. Installed Orca 1.4.256 screenshots in `~/Documents/github/sphyrna-orca-shots/` are a different build and can differ from the pinned code. Their index records missing captures. Further findings and source pins are in [reference README](README.md); the archived mapping includes detailed component paths and measurements.

| Surface | Observed Orca carrier and useful anatomy |
| --- | --- |
| Shell | `app-shell/AppWorkspaceShell.tsx` and titlebar controls: 36 px drag region, traffic-light inset, resizable sidebar and optional right panel. Settings is a full page. |
| Sidebar | `sidebar/` project headers and `activity/activity-thread-row.tsx`: hover actions, current-row wash and faint border, unread marker. Orca's worktree/branch/PR/host pills and terminal structures are not ByteBite Code requirements. |
| Conversation | `NC/NativeChatStructuredSession.tsx`, `NativeChatMessageList.tsx`: centered bounded column, shared composer width, folded settled work, jump-to-latest and unread marker. User messages are bubbles; assistant messages are unboxed; reasoning and tool runs disclose detail. |
| Requests | `NC/` approval and question components use a prominent docked card. ByteBite Code uses one shared approval design, independent of provider. |
| Composer | `NC/composer/`: bordered composer, toolbars and model picker; usage and queue controls appear only with data/capability. |
| New Session | Orca launch picker and setup panel carry the visual language; ByteBite Code's launch flow differs. |
| Changes | `NC/tools/diffs/` and diff view provide file rows, inline hunks and a Turn summary. |
| Settings and status | `settings/` and `status-bar/StatusBarSurface.tsx` provide layout references. Their content and scope are ByteBite Code choices. |
| Search | Orca's jump palette informs a centered search palette; ByteBite Code search behavior follows its own spec. |

Orca primitives contain arbitrary values and raw colors; use ByteBite Code tokens and primitives instead. [Detailed findings](README.md) and [upstream styleguide copies](../design/orca-reference/README.md) are reference material, not current product rules.
